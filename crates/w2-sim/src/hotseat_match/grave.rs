//! Ordinary42bda0/42c200 grave using the same4509f0 body kernel.

use super::{BallisticBody, BallisticProfile, BlastHitError, blast_hit};
use crate::ground_step::GroundPosition;
use crate::random::{GameRandomStream, GameRandomStreams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grave {
    pub body: BallisticBody,
    pub team: u32,
    pub facing: i32,
    pub damage: i32,
    pub wet: bool,
    pub bubble_phase: i32,
    pub phase: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraveEvent {
    /// Literal power20, impulse100 blast, with no variation draw.
    pub explosion: Option<GroundPosition>,
    pub bubble: Option<u8>,
    pub removed: bool,
}

impl Grave {
    pub fn new(position: GroundPosition, team: u32, facing: i32, friction: u8) -> Self {
        let mut packet = [0; 11];
        packet[2] = position.x as u32;
        packet[3] = position.y as u32;
        packet[5] = (-0x20000_i32) as u32;
        let mut body = BallisticBody::new(
            packet,
            BallisticProfile {
                force_velocity_percent: 100,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 100,
                bounce_percent: 60,
                friction_percent: 100,
                collision_mask: 0x440000,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            friction,
        );
        //42bda0 receives base414600 contact, not4363a0's projectile
        //scheme branch. Its body kernel must not draw the mode3 floor chance.
        body.contact = None;
        //42bda0 assigns these literal base words, independently of WEP.
        body.motion.contact_b4 = 0x9999;
        body.motion.contact_b8 = 0x9999;
        Self {
            body,
            team,
            facing,
            damage: 0,
            wet: false,
            bubble_phase: 0,
            phase: 0,
        }
    }

    pub fn active(&self) -> bool {
        self.body.velocity.x != 0
            || self.body.velocity.y != 0
            || self.body.wet_word != 0
            || self.body.active_force != 0
    }

    ///3fd delegates the common blast, then retains only its vertical impulse.
    /// A submerged grave ignores both damage and impulse permanently.
    pub fn receive_blast(
        &mut self,
        center: GroundPosition,
        power: i32,
        impulse: i32,
    ) -> Result<(), BlastHitError> {
        if !self.wet {
            let hit = blast_hit(self.body.position, center, power, impulse)?;
            self.body.velocity.x = 0;
            self.body.velocity.y = self.body.velocity.y.wrapping_add(hit.impulse.y);
            self.damage = self.damage.wrapping_add(hit.damage_word);
            self.body.sleeping = 0;
        }
        Ok(())
    }

    /// Run the grave's3ea handler, never the projectile fuse/perturbation handler.
    pub fn advance_event(
        &mut self,
        deletion_boundary: i32,
        random: &mut GameRandomStreams,
    ) -> GraveEvent {
        let mut event = GraveEvent::default();
        if self.body.wet_word != 0 && !self.wet {
            self.body.collision_mask = 0x400000;
            self.wet = true;
        }
        if self.body.position.y >> 16 >= deletion_boundary {
            self.body.removed = true;
            event.removed = true;
            return event;
        }
        self.phase = self.phase.wrapping_add(0x51e);
        if self.wet {
            self.bubble_phase = self.bubble_phase.wrapping_add(0x4000);
            if self.bubble_phase > 0xffff {
                self.bubble_phase -= 0x10000;
                event.bubble = Some((random.next_u32(GameRandomStream::State113c) & 3) as u8 + 1);
            }
        }
        if self.damage > 99 && !self.active() {
            event.explosion = Some(GroundPosition::new(
                self.body.position.x,
                self.body.position.y.wrapping_add(0xa0000),
            ));
            self.body.removed = true;
            event.removed = true;
        }
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion_step::MotionVelocity;
    use crate::random::GameRandom;

    #[test]
    fn grave_events_use_113c_bubbles_without_projectile_fuses_or_1138_perturbations() {
        let mut grave = Grave::new(GroundPosition { x: 0, y: 700 << 16 }, 2, -1, 96);
        let mut random = GameRandomStreams::new(123);
        grave.body.wet_word = 1;
        for _ in 0..3 {
            assert_eq!(grave.advance_event(896, &mut random).bubble, None);
        }
        let mut expected = GameRandom::new(123);
        let draw = expected.next_u32();
        assert_eq!(
            grave.advance_event(896, &mut random).bubble,
            Some((draw & 3) as u8 + 1)
        );
        assert_eq!(random.states().state_113c, draw);
        assert_eq!(random.states().state_1138, 123);
        assert_eq!(grave.body.collision_mask, 0x400000);
        assert_eq!(grave.body.primary_fuse_ms, 0);
        let before = grave;
        grave.receive_blast(grave.body.position, 70, 100).unwrap();
        assert_eq!(grave, before);
        grave.body.position.y = 896 << 16;
        assert!(grave.advance_event(896, &mut random).removed);
        assert_eq!(random.states().state_113c, draw);
    }

    #[test]
    fn damaged_grave_waits_for_actual_motion_then_emits_literal_blast_without_a_draw() {
        let position = GroundPosition::new(10 << 16, 20 << 16);
        let mut grave = Grave::new(position, 1, 1, 96);
        assert_eq!(
            (grave.body.motion.force_a4, grave.body.motion.force_a8),
            (0, 65536)
        );
        assert_eq!(
            (grave.body.motion.contact_b4, grave.body.motion.contact_b8),
            (0x9999, 0x9999)
        );
        grave.damage = 100;
        let mut random = GameRandomStreams::new(123);
        assert!(!grave.advance_event(896, &mut random).removed);
        grave.body.velocity = MotionVelocity { x: 0, y: 0 };
        assert_eq!(
            grave.advance_event(896, &mut random).explosion,
            Some(GroundPosition::new(position.x, position.y + 0xa0000))
        );
        assert_eq!(random.states(), GameRandomStreams::new(123).states());
    }
}
