//! Mine451cb0/452480 rules after the unchanged common physical-body visit.
use crate::fire_hazards::FireParticle;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

/// Eight words copied from descriptor+70 by the actual mine constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineProfile {
    pub trigger_radius: i32,
    pub arming_ms: i32,
    pub proximity_mask: u32,
    pub fuse_ms: i32,
    /// Retained source fields.452480's blast uses literal y+16 and impulse100;
    /// these two copied descriptor settings must not silently replace them.
    pub retained_y_bias: i32,
    pub retained_impulse: i32,
    pub blast_power: i32,
    pub retained_variation: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineEnvironment {
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    /// Actual common-body queries, not substitutes from an unrelated flag.
    pub wet: bool,
    pub touching: bool,
    pub detonation_requested: bool,
    pub registry_counter: u32,
    pub deletion_boundary: i32,
    pub duds_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MineEvent {
    None,
    Armed,
    Triggered,
    Beep,
    Dud,
    /// Exact452776/452a5b request: position y+16, profile power, impulse100.
    /// No percentage-variation draw precedes this request.
    Blast {
        position: GroundPosition,
        power: i32,
        impulse_percent: i32,
    },
    RemovedBelowBoundary,
}

/// The real owner supplies the current physical/candidate registry and the
/// one shared dud deck/random state. Probe and blast callbacks are immediate.
/// A caller stages the whole owner, including this state, before invoking it.
pub trait MineHost {
    type Error;
    fn proximity(&mut self, radius: i32, category_mask: u32) -> Result<bool, Self::Error>;
    /// Always consume4525b3's1138 draw, then draw from the shared16-slot deck.
    /// This occurs even when deployment protection or disabled duds prevents
    /// the subsequent dud branch. It is not a per-mine Bernoulli probability.
    fn dud_ticket(&mut self) -> Result<u32, Self::Error>;
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, Self::Error>,
    ) -> Result<R, Self::Error>;
    ///45255e..56a: apply the context friction coefficient through virtual94,
    ///then the literal1 through virtual58, before later queries or detonation.
    fn finish_arming(&mut self);
    /// Query the current body after any preceding arming/receiver mutation.
    fn physically_active(&self) -> bool;
    /// The existing physical registry supplies ordering; no second list here.
    fn refresh_physical_order(&mut self, wet: bool);
    fn set_collision_mask(&mut self, mask: u32);
    ///452810 calls45bf10 before latching the successful proximity trigger.
    /// Inert mines do not inherit a shared projectile's lifetime busy count.
    fn request_turn_busy(&mut self);
    ///Exact immediate45c000 words: cue, kind, volume, rate, final word.
    fn sound(&mut self, words: [u32; 5]) -> Result<(), Self::Error>;
    ///4526e9..73c: the shared45c3d0 smoke helper. Admit a retained spark in
    ///the common registry only while fewer than24 live; refusal keeps draws.
    fn particle(&mut self, particle: FireParticle) -> Result<(), Self::Error>;
    /// Deliver the existing synchronous blast before removing this receiver.
    fn blast(
        &mut self,
        position: GroundPosition,
        power: i32,
        impulse_percent: i32,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineState {
    pub profile: MineProfile,
    pub arming_ms: i32,
    pub fuse_ms: i32,
    pub trigger_radius: i32,
    /// Actual base-body88 contact policy. The same physical entry borrows this
    /// word during its next sweep; arming does not create another body owner.
    pub response_88: u32,
    pub triggered: u32,
    pub forced: u32,
    /// Factory425060 supplies1. Independent world427070 supplies0 and seeks
    /// ground separately. Accepting that flag does not implement world mines.
    pub dud_protected: u32,
    pub dud: u32,
    pub beep_bucket: i32,
    pub water_phase: i32,
    pub water_collision_latched: u32,
    pub contact_latched: u32,
    pub removed: bool,
}

impl MineState {
    pub fn new(profile: MineProfile, dud_protected: u32) -> Self {
        Self {
            profile,
            arming_ms: profile.arming_ms,
            fuse_ms: profile.fuse_ms,
            trigger_radius: profile.trigger_radius,
            response_88: u32::from(profile.arming_ms == 0),
            triggered: 0,
            forced: 0,
            dud_protected,
            dud: 0,
            beep_bucket: profile.fuse_ms / 250,
            water_phase: 0,
            water_collision_latched: 0,
            contact_latched: 0,
            removed: false,
        }
    }

    /// Mine426's additional work AFTER base413e50. It neither invents a
    /// proximity trigger nor bypasses the base receiver. Only exact6/8 branch.
    pub fn after_direct_hit(&mut self, kind: u32) {
        if matches!(kind, 6 | 8) {
            self.forced = 1;
            self.fuse_ms = 3000;
        }
    }

    pub fn advance_event<H: MineHost>(
        &mut self,
        observation: MineEnvironment,
        host: &mut H,
    ) -> Result<MineEvent, H::Error> {
        if self.removed {
            return Ok(MineEvent::None);
        }
        let mut event = MineEvent::None;
        if self.arming_ms != 0 {
            self.arming_ms = self.arming_ms.wrapping_sub(20);
            if self.arming_ms <= 0 {
                self.arming_ms = 0;
                host.finish_arming();
                self.response_88 = 1;
                event = MineEvent::Armed;
            }
        } else if self.triggered != 0 && !observation.wet {
            self.fuse_ms = self.fuse_ms.wrapping_sub(20);
            if self.fuse_ms <= 0 {
                let ticket = host.dud_ticket()?;
                let dud = self.forced == 0
                    && host.proximity(
                        self.profile.blast_power.wrapping_mul(2).wrapping_add(10),
                        self.profile.proximity_mask,
                    )?
                    && observation.duds_enabled
                    && ticket != 0
                    && self.dud_protected == 0;
                if dud {
                    self.fuse_ms = 0;
                    self.triggered = 0;
                    self.trigger_radius = 0;
                    self.dud = 1;
                    host.sound([0x3a, 5, 0x20000, 0x10000, 0])?;
                    //4526e9..742: ten smkdrk40 puffs, three45ca40 draws each,
                    // each submitted to45c3d0 before the next one's draws.
                    let position = observation.position;
                    for _ in 0..10 {
                        let particle = host.with_random(|random| {
                            let mut draw =
                                || (random.next_u32(GameRandomStream::State113c) & 0xffff) as i32;
                            let velocity_x = draw() - 0x8000;
                            let velocity_y = draw() - 0x8000;
                            let phase_delta = draw() / 200 + 0x20c;
                            Ok(FireParticle {
                                words: [
                                    0x6ff00,
                                    position.x,
                                    position.y,
                                    velocity_x,
                                    velocity_y,
                                    0x281,
                                    phase_delta,
                                ],
                            })
                        })?;
                        host.particle(particle)?;
                    }
                    event = MineEvent::Dud;
                } else {
                    return self.explode(observation.position, host);
                }
            } else {
                let bucket = self.fuse_ms / 250;
                if bucket != self.beep_bucket {
                    host.sound([0x39, 5, 0x10000, 0x10000, 0])?;
                    self.beep_bucket = bucket;
                    event = MineEvent::Beep;
                }
            }
        } else if !observation.wet && self.triggered == 0 {
            //452504..525: wrapping full-word absolute speeds, sum*4, sar16.
            let speed = observation
                .velocity
                .x
                .wrapping_abs()
                .wrapping_add(observation.velocity.y.wrapping_abs())
                .wrapping_shl(2)
                >> 16;
            let interval = 10i32.wrapping_sub(speed).max(1) as u32;
            if observation.registry_counter.is_multiple_of(interval)
                && host.proximity(self.trigger_radius, self.profile.proximity_mask)?
            {
                host.request_turn_busy();
                host.sound([0x38, 5, 0x10000, 0x10000, 0])?;
                self.triggered = 1;
                event = MineEvent::Triggered;
            }
        }
        if observation.position.y >> 16 >= observation.deletion_boundary {
            self.removed = true;
            return Ok(MineEvent::RemovedBelowBoundary);
        }
        if host.physically_active() || self.triggered != 0 || self.arming_ms != 0 {
            host.refresh_physical_order(observation.wet);
        }
        if observation.wet {
            self.water_phase = self.water_phase.wrapping_add(0x4000);
            while self.water_phase >= 0x10000 {
                self.water_phase = self.water_phase.wrapping_sub(0x10000);
                host.with_random(|random| {
                    random.next_u32(GameRandomStream::State113c);
                    Ok(())
                })?;
            }
            if self.water_collision_latched == 0 {
                host.set_collision_mask(0x400000);
                self.water_collision_latched = 1;
            }
        }
        if self.contact_latched == 0 && observation.touching {
            self.contact_latched = 1;
            //The saved +24 word is signed Vy, not magnitude/speed/damage.
            if observation.velocity.y > 0x10000 {
                host.sound([0x19, 5, 0x10000, 0x10000, 0])?;
            }
        }
        if self.contact_latched != 0 && !observation.touching {
            self.contact_latched = 0;
        }
        if !host.physically_active() {
            self.forced = 0;
        }
        if observation.detonation_requested {
            return self.explode(observation.position, host);
        }
        Ok(event)
    }

    fn explode<H: MineHost>(
        &mut self,
        mut position: GroundPosition,
        host: &mut H,
    ) -> Result<MineEvent, H::Error> {
        position.y = position.y.wrapping_add(0x100000);
        host.blast(position, self.profile.blast_power, 100)?;
        self.removed = true;
        Ok(MineEvent::Blast {
            position,
            power: self.profile.blast_power,
            impulse_percent: 100,
        })
    }
}

/// Original available/dealt lists at context+e90. This deck belongs to the
/// common match, never an individual MineState or a renderer. Initial entries
/// must come from the proved constructor; no guessed probability is supplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineDudDeck {
    deck: crate::random::DealDeck<u32, 16>,
}

impl MineDudDeck {
    ///4403e0 initializes ONE shared available deck with five zeros and one1.
    ///This is a constructor fact, not a guessed mine probability setting.
    pub fn original() -> Self {
        Self::new(&[0, 0, 0, 0, 0, 1]).expect("six bounded tickets")
    }

    pub fn new(entries: &[u32]) -> Option<Self> {
        if entries.is_empty() || entries.len() > 16 {
            return None;
        }
        let mut available = [0; 16];
        available[..entries.len()].copy_from_slice(entries);
        Some(Self {
            deck: crate::random::DealDeck::new(available, entries.len() as u8, 0),
        })
    }

    pub fn draw(&mut self, random: &mut GameRandomStreams) -> u32 {
        let draw = random.next_u32(GameRandomStream::State1138);
        self.deck.deal(draw & 0xffff)
    }

    pub const fn available(&self) -> (&[u32; 16], u8) {
        (&self.deck.available, self.deck.available_len)
    }
    pub const fn dealt(&self) -> (&[u32; 16], u8) {
        (&self.deck.dealt, self.deck.dealt_len)
    }
}
