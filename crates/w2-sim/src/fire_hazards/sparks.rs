//! Selected410ca0/410e90 sprite-command lifecycle used by fire's45c3d0.
//! Rendering is optional; membership and30c8 draws belong to retained visits.
use super::*;

pub const FIRE_SPARK_CATEGORY: u32 = 0x11;
pub const MAX_FIRE_SPARKS: usize = 24;

/// Stored in the existing common registry, not a fire-private particle pool.
/// The caller enforces the shared45c3d0 count<24 gate on actual allocation and
/// decrements it once on retirement. Construction and drawing consume no RNG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireSparkState {
    pub order: i32,
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub phase: i32,
    pub phase_delta: i32,
    pub resource: i32,
    pub damping: i32,
    pub vertical_acceleration: i32,
}

impl FireSparkState {
    pub const fn construct(packet: FireParticle) -> Self {
        let words = packet.words;
        Self {
            order: words[0],
            position: GroundPosition::new(words[1], words[2]),
            velocity: MotionVelocity::new(words[3], words[4]),
            phase: 0,
            phase_delta: words[6],
            resource: words[5],
            damping: 0xf333,
            vertical_acceleration: -0x2666,
        }
    }

    /// One original3ed visit at the common event owner's fixed chronology.
    /// Do not call from a draw or skip when effects/motion/audio are reduced.
    /// Native191 confirms each4023fc has two arguments and an EAX result.
    pub fn advance(&mut self, random: &mut GameRandomStreams) -> bool {
        self.position.x = self.position.x.wrapping_add(self.velocity.x);
        self.position.y = self.position.y.wrapping_add(self.velocity.y);
        self.velocity.y = self.velocity.y.wrapping_add(self.vertical_acceleration);
        self.velocity.x = self
            .velocity
            .x
            .wrapping_add((random.next_u32(GameRandomStream::State30c8) & 0xffff) as i32 - 0x8000);
        self.velocity.y = self
            .velocity
            .y
            .wrapping_add((random.next_u32(GameRandomStream::State30c8) & 0xffff) as i32 - 0x8000);
        self.velocity.x = fixed_mul(self.velocity.x, self.damping);
        self.velocity.y = fixed_mul(self.velocity.y, self.damping);
        self.phase = self.phase.wrapping_add(self.phase_delta);
        self.phase & !0xffff >= 0x10000
    }

    pub const fn presentation_words(&self) -> [i32; 6] {
        [
            self.order,
            self.position.x,
            self.position.y,
            0,
            self.resource | 0x800000,
            self.phase,
        ]
    }

    pub const fn canonical_words(&self) -> [u32; 10] {
        [
            self.order as u32,
            self.position.x as u32,
            self.position.y as u32,
            self.velocity.x as u32,
            self.velocity.y as u32,
            self.phase as u32,
            self.phase_delta as u32,
            self.resource as u32,
            self.damping as u32,
            self.vertical_acceleration as u32,
        ]
    }
}
