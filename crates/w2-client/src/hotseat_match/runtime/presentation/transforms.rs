//! Two committed normal-world poses, sampled only by the painter.
//! Appearance identity includes projectile construction order, never drawing rank.
use super::super::super::engine::{MatchCore, MatchTickReceipt, common_registry::RegistryEntity};
use crate::interpolation::{PositionHistory, WorldPosition};
use w2_sim::{ground_step::GroundPosition, hotseat_match::TurnEffect};

#[derive(Clone, Debug)]
struct Pose {
    identity: RegistryEntity,
    position: GroundPosition,
    history: PositionHistory,
    subpixel: bool,
}

#[derive(Clone, Debug)]
struct Tether {
    slot: usize,
    attached: bool,
    flying: bool,
    previous: Vec<Vec<GroundPosition>>,
    current: Vec<Vec<GroundPosition>>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Transforms {
    poses: Vec<Pose>,
    base_particles: Vec<Pose>,
    tethers: Vec<Tether>,
}

impl Transforms {
    pub fn new(core: &MatchCore) -> Self {
        let mut result = Self::default();
        result.observe(core, true);
        result
    }

    pub fn committed(&mut self, core: &MatchCore, receipt: &MatchTickReceipt) {
        // Turn start/completion resets the scene framing cleanly. Blasts apply
        // velocity impulses (continuous positions), so flying entities stay
        // interpolated across chain explosions; newly spawned entities start
        // snapped by identity lookup below.
        let cut = matches!(
            receipt.turn,
            TurnEffect::Started { .. } | TurnEffect::Completed(_)
        );
        self.observe(core, cut);
        // A new real rope use is an appearance boundary even if the slot,
        // anchor and point count happen to equal the preceding attachment.
        for (slot, _) in &receipt.rope_uses {
            if let Some(tether) = self.tethers.iter_mut().find(|tether| tether.slot == *slot) {
                tether.previous.clone_from(&tether.current);
            }
        }
    }

    /// Snapshot 3ed-driven particle positions immediately before `core.environment_base_event`.
    pub fn snapshot_base_particles(core: &MatchCore) -> Vec<(RegistryEntity, GroundPosition)> {
        core.projectiles()
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| {
                let entry = entry.as_ref()?;
                let position = entry
                    .fire_spark
                    .map(|spark| spark.position)
                    .or_else(|| entry.common_debris.map(|debris| debris.position))?;
                Some((
                    RegistryEntity::Projectile {
                        slot: slot as u16,
                        order: entry.order,
                    },
                    position,
                ))
            })
            .collect()
    }

    /// Commit 3ed-driven particle motion immediately after `core.environment_base_event`.
    pub fn commit_base_particles(
        &mut self,
        core: &MatchCore,
        previous: &[(RegistryEntity, GroundPosition)],
    ) {
        self.base_particles.clear();
        for (slot, entry) in core.projectiles().iter().enumerate() {
            let Some(entry) = entry else {
                continue;
            };
            let position = if let Some(spark) = entry.fire_spark {
                spark.position
            } else if let Some(debris) = entry.common_debris {
                debris.position
            } else {
                continue;
            };
            let identity = RegistryEntity::Projectile {
                slot: slot as u16,
                order: entry.order,
            };
            let prev = previous
                .iter()
                .find(|(id, _)| *id == identity)
                .map_or(position, |(_, pos)| *pos);
            let mut history = PositionHistory::new(prev);
            history.commit(position, false);
            self.base_particles.push(Pose {
                identity,
                position,
                history,
                subpixel: true,
            });
        }
    }

    fn observe(&mut self, core: &MatchCore, cut: bool) {
        let mut next = Vec::with_capacity(
            core.movement().actors().len() + core.projectiles().len() + core.graves().len(),
        );
        for (slot, actor) in core.movement().actors().iter().enumerate() {
            if let Some(actor) = actor {
                let landing = actor.words().body.contact.landing;
                next.push((
                    RegistryEntity::Actor { slot: slot as u8 },
                    landing.position,
                    cut || landing.entry.word_8c == 0x6f,
                    false,
                ));
            }
        }
        for (slot, entry) in core.projectiles().iter().enumerate() {
            if let Some(entry) = entry {
                // Fire sparks and common debris advance on 3ed base visits and
                // are tracked separately in `base_particles`.
                if entry.fire_spark.is_some() || entry.common_debris.is_some() {
                    continue;
                }
                let (position, subpixel) = if let Some(flame) = entry.flame {
                    (flame.position, true)
                } else if let Some(task) = entry.dragon_ball {
                    (
                        GroundPosition::new(task.position[0], task.position[1]),
                        true,
                    )
                } else if let Some(carrier) = entry.strike_carrier {
                    let Some(settings) = core
                        .configuration
                        .weapons
                        .get(entry.weapon)
                        .and_then(|weapon| weapon.strike)
                    else {
                        continue;
                    };
                    let words = carrier.draw_words(settings.carrier);
                    (GroundPosition::new(words[1] as i32, words[2] as i32), true)
                } else {
                    let airborne = entry.strike_payload
                        || (entry.mine.is_none()
                            && entry.world.is_none()
                            && entry.animal.is_none()
                            && entry.body.sleeping == 0);
                    (entry.body.position, airborne)
                };
                next.push((
                    RegistryEntity::Projectile {
                        slot: slot as u16,
                        order: entry.order,
                    },
                    position,
                    cut,
                    subpixel,
                ));
            }
        }
        for (slot, grave) in core.graves().iter().enumerate() {
            if let Some(grave) = grave {
                next.push((
                    RegistryEntity::Grave {
                        slot: slot as u16,
                        order: 0,
                    },
                    grave.body.position,
                    cut,
                    false,
                ));
            }
        }
        let previous = std::mem::take(&mut self.poses);
        let previous_tethers = std::mem::take(&mut self.tethers);
        for (slot, actor) in core.movement().actors().iter().enumerate() {
            let Some(actor) = actor else {
                continue;
            };
            let entry = actor.words().body.contact.landing.entry;
            let attached = entry.word_104 != 0;
            let flying = core.controls.rope[slot].snapshot(actor).word_22c != 0;
            if !attached && !flying {
                continue;
            }
            // An invalid current queue retains its existing draw diagnostic;
            // it must never acquire an invented historical tether instead.
            let Ok(current) = super::world_queue::actor_lines(core, slot) else {
                continue;
            };
            let previous = previous_tethers
                .iter()
                .find(|tether| {
                    tether.slot == slot
                        && tether.attached == attached
                        && tether.flying == flying
                        && tether.current.len() == current.len()
                        && tether
                            .current
                            .iter()
                            .zip(&current)
                            .all(|(a, b)| a.len() == b.len())
                        && (!attached
                            || tether
                                .current
                                .iter()
                                .zip(&current)
                                .all(|(a, b)| a.first() == b.first()))
                })
                .filter(|_| !cut && entry.word_8c != 0x6f)
                .map_or_else(|| current.clone(), |tether| tether.current.clone());
            self.tethers.push(Tether {
                slot,
                attached,
                flying,
                previous,
                current,
            });
        }
        self.poses = next
            .into_iter()
            .map(|(identity, position, cut, subpixel)| {
                let mut history = previous
                    .iter()
                    .find(|pose| pose.identity == identity)
                    .map_or_else(|| PositionHistory::new(position), |pose| pose.history);
                history.commit(position, cut);
                Pose {
                    identity,
                    position,
                    history,
                    subpixel,
                }
            })
            .collect();
    }

    pub fn snap(&mut self) {
        for pose in &mut self.poses {
            pose.history.snap();
        }
        for pose in &mut self.base_particles {
            pose.history.snap();
        }
        for tether in &mut self.tethers {
            tether.previous.clone_from(&tether.current);
        }
    }

    pub fn snap_base_particles(&mut self) {
        self.base_particles.clear();
    }

    pub fn line(
        &self,
        slot: usize,
        points: &[GroundPosition],
        fraction: f64,
    ) -> Vec<GroundPosition> {
        let previous = self
            .tethers
            .iter()
            .find(|tether| tether.slot == slot)
            .and_then(|tether| {
                tether
                    .current
                    .iter()
                    .position(|line| line == points)
                    .map(|index| &tether.previous[index])
            });
        points
            .iter()
            .enumerate()
            .map(|(index, &current)| {
                let mut history =
                    PositionHistory::new(previous.map_or(current, |line| line[index]));
                history.commit(current, false);
                let sample = history.sample(fraction);
                GroundPosition::new(
                    (sample.x * 65536.0).round() as i32,
                    (sample.y * 65536.0).round() as i32,
                )
            })
            .collect()
    }

    pub fn tip(
        &self,
        slot: usize,
        current: GroundPosition,
        fraction: f64,
    ) -> Option<(GroundPosition, WorldPosition)> {
        let tether = self
            .tethers
            .iter()
            .find(|tether| tether.slot == slot && tether.flying)?;
        let current_line = tether.current.first()?;
        if current_line.last() != Some(&current) {
            return None;
        }
        let previous = *tether.previous.first()?.last()?;
        let mut history = PositionHistory::new(previous);
        history.commit(current, false);
        // The tip sprite is placed like any other: sample on that grid.
        Some((current, history.sample_placed(fraction)))
    }

    /// The painter's sample: grounded bodies interpolate on the sprite
    /// placement grid (`>> 16`) so resting pixel art stays aligned with
    /// terrain, while airborne projectiles and decorative particles use full
    /// 16.16 sub-pixel precision. When `smooth_motion` is disabled, returns
    /// `None` for bit-exact classic placement.
    pub fn painted(
        &self,
        identity: RegistryEntity,
        fraction: f64,
        smooth_motion: bool,
    ) -> Option<(GroundPosition, WorldPosition)> {
        if !smooth_motion {
            return None;
        }
        self.poses
            .iter()
            .chain(&self.base_particles)
            .find(|pose| pose.identity == identity)
            .map(|pose| {
                let sample = if pose.subpixel {
                    pose.history.sample(fraction)
                } else {
                    pose.history.sample_placed(fraction)
                };
                (pose.position, sample)
            })
    }
}

/// Named presentation caps; none changes the 20 ms simulation step.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum RedrawRate {
    Hz60,
    Hz120,
    Hz144,
    #[default]
    Hz240,
}
impl RedrawRate {
    pub const ALL: [Self; 4] = [Self::Hz60, Self::Hz120, Self::Hz144, Self::Hz240];
    pub const fn hz(self) -> u32 {
        match self {
            Self::Hz60 => 60,
            Self::Hz120 => 120,
            Self::Hz144 => 144,
            Self::Hz240 => 240,
        }
    }
    pub fn interval(self) -> std::time::Duration {
        std::time::Duration::from_secs_f64(1.0 / f64::from(self.hz()))
    }
}

/// Actual host timestamps to the first constructed frame after committed work.
/// This deliberately does not report GPU presentation or monitor latency.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct FrameTiming {
    received: Option<std::time::Duration>,
    committed: Option<(std::time::Duration, std::time::Duration)>,
    pub last: Option<(std::time::Duration, std::time::Duration)>,
}
impl FrameTiming {
    pub fn input(&mut self, at: std::time::Duration) {
        self.received.get_or_insert(at);
    }
    pub fn commit(&mut self, at: std::time::Duration) {
        if let Some(received) = self.received.take() {
            self.committed = Some((received, at));
        }
    }
    pub fn frame(&mut self, at: std::time::Duration) {
        if let Some((received, committed)) = self.committed.take() {
            self.last = committed
                .checked_sub(received)
                .zip(at.checked_sub(committed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painted_uses_subpixel_for_airborne_particles_and_placed_for_grounded_bodies() {
        let mut transforms = Transforms::default();
        let actor = RegistryEntity::Actor { slot: 0 };
        let spark = RegistryEntity::Projectile { slot: 1, order: 7 };

        let mut actor_history =
            PositionHistory::new(GroundPosition::new((10 << 16) + 0x2000, 20 << 16));
        let actor_curr = GroundPosition::new((10 << 16) + 0xa000, 20 << 16);
        actor_history.commit(actor_curr, false);
        transforms.poses.push(Pose {
            identity: actor,
            position: actor_curr,
            history: actor_history,
            subpixel: false,
        });

        let mut spark_history =
            PositionHistory::new(GroundPosition::new((10 << 16) + 0x2000, 20 << 16));
        let spark_curr = GroundPosition::new((10 << 16) + 0xa000, 20 << 16);
        spark_history.commit(spark_curr, false);
        transforms.base_particles.push(Pose {
            identity: spark,
            position: spark_curr,
            history: spark_history,
            subpixel: true,
        });

        // Classic mode returns None for both (bit-exact pixel placement).
        assert!(transforms.painted(actor, 0.5, false).is_none());
        assert!(transforms.painted(spark, 0.5, false).is_none());

        // Grounded actor uses sample_placed: both endpoints floor to 10.0.
        let (_, actor_mid) = transforms.painted(actor, 0.5, true).unwrap();
        assert!((actor_mid.x - 10.0).abs() < 1e-6);

        // Airborne/particle pose uses full 16.16 sub-pixel precision: midpoint of 10.125 and 10.625 is 10.375.
        let (_, spark_mid) = transforms.painted(spark, 0.5, true).unwrap();
        assert!((spark_mid.x - 10.375).abs() < 1e-6);

        // Clearing base particles removes spark history cleanly.
        transforms.snap_base_particles();
        assert!(transforms.painted(spark, 0.5, true).is_none());
    }
}
