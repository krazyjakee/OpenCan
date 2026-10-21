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
    tethers: Vec<Tether>,
    pub appearance_cut: bool,
}

impl Transforms {
    pub fn new(core: &MatchCore) -> Self {
        let mut result = Self::default();
        result.observe(core, true);
        result
    }

    pub fn committed(&mut self, core: &MatchCore, receipt: &MatchTickReceipt) {
        // A blast/turn changes the scene discontinuously. New and removed
        // appearances are handled independently by identity below.
        let cut = !receipt.blasts.is_empty()
            || matches!(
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
                ));
            }
        }
        for (slot, entry) in core.projectiles().iter().enumerate() {
            if let Some(entry) = entry {
                // These are discrete effects, with no physical transform owner.
                if entry.flame.is_some()
                    || entry.fire_spark.is_some()
                    || entry.common_debris.is_some()
                {
                    continue;
                }
                let position = if let Some(task) = entry.dragon_ball {
                    GroundPosition::new(task.position[0], task.position[1])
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
                    GroundPosition::new(words[1] as i32, words[2] as i32)
                } else {
                    entry.body.position
                };
                next.push((
                    RegistryEntity::Projectile {
                        slot: slot as u16,
                        order: entry.order,
                    },
                    position,
                    cut,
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
                ));
            }
        }
        self.appearance_cut = cut
            || next.len() != self.poses.len()
            || next.iter().any(|(identity, _, cut)| {
                *cut || !self.poses.iter().any(|pose| pose.identity == *identity)
            });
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
            .map(|(identity, position, cut)| {
                let mut history = previous
                    .iter()
                    .find(|pose| pose.identity == identity)
                    .map_or_else(|| PositionHistory::new(position), |pose| pose.history);
                history.commit(position, cut);
                Pose {
                    identity,
                    position,
                    history,
                }
            })
            .collect();
    }

    pub fn snap(&mut self) {
        for pose in &mut self.poses {
            pose.history.snap();
        }
        for tether in &mut self.tethers {
            tether.previous.clone_from(&tether.current);
        }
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

    /// The painter's sample: both committed poses on the sprite placement
    /// grid, so a walking worm never steps back between redraws.
    pub fn painted(
        &self,
        identity: RegistryEntity,
        fraction: f64,
    ) -> Option<(GroundPosition, WorldPosition)> {
        self.poses
            .iter()
            .find(|pose| pose.identity == identity)
            .map(|pose| (pose.position, pose.history.sample_placed(fraction)))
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
