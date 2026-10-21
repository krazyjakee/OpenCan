//! Targeted weapons and the Mortar child packet consumed by the normal match.
//!
//! This module owns no clock, renderer, storage or independent projectile loop.
//! The shared registry supplies physics and the accepted entity-event order.

use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::hotseat_match::phase_vector;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

/// Original424460 clamps Mortar's actor220 before its128-step quantization.
/// The original raw actor168 selector is3; this is not a WEP-row ordinal.
pub const MORTAR_MAX_AIM: i32 = 0xfc00;

pub fn quantized_aim(aim: i32, mortar: bool) -> i32 {
    let aim = if mortar {
        aim.clamp(0, MORTAR_MAX_AIM)
    } else {
        aim
    };
    let steps = aim.wrapping_shl(7) >> 16;
    (steps.wrapping_mul(0x10000) / 128).clamp(0, 0x10000)
}

/// An explicit host-selected16.16 world point, distinct from canvas pixels.
/// Construction enforces the actual prepared image bounds without clamping an
/// invalid request into a different accepted target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldTarget {
    point: GroundPosition,
}

impl WorldTarget {
    ///41a9a0/411 sign-extends each packed16-bit coordinate before shifting.
    ///This internal gameplay packet is distinct from a host canvas request;
    ///its caller must still use the normal owner/mode/stock admission.
    pub const fn from_original_packet(packed: u32) -> Self {
        Self {
            point: GroundPosition::new(
                (packed as u16 as i16 as i32) << 16,
                ((packed >> 16) as u16 as i16 as i32) << 16,
            ),
        }
    }

    pub fn checked(point: GroundPosition, width: u16, height: u16) -> Option<Self> {
        (width != 0
            && height != 0
            && point.x >= 0
            && point.y >= 0
            && i64::from(point.x) < i64::from(width) * 65536
            && i64::from(point.y) < i64::from(height) * 65536)
            .then_some(Self { point })
    }

    pub const fn point(self) -> GroundPosition {
        self.point
    }

    pub const fn packet_words(self) -> [u32; 2] {
        [self.point.x as u32, self.point.y as u32]
    }
}

/// Exact436bb0 child launch settings. Count is bounded by the match before this
/// arithmetic is called; capacity/error handling must stage RNG with the owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MortarChildren {
    pub count: u8,
    pub power_percent: i32,
    pub power_variation_percent: i32,
    /// Negative selects the actual contact-velocity quadrant; otherwise degrees.
    pub angle_degrees: i32,
    pub spread_degrees: i32,
}

impl MortarChildren {
    /// One constructor request in original ascending1..count order. Packet
    /// identity/target/fuse/bounce are inherited, word8 selects secondary data.
    /// Both1138 draws occur before allocation/placement, even at zero variation.
    pub fn packet(
        self,
        mut parent: [u32; 11],
        ordinal: u8,
        impact: GroundPosition,
        incoming: MotionVelocity,
        random: &mut GameRandomStreams,
    ) -> Option<[u32; 11]> {
        if ordinal == 0 || ordinal > self.count {
            return None;
        }
        let degrees = if self.angle_degrees < 0 {
            if incoming.x.wrapping_abs() < incoming.y.wrapping_abs() {
                if incoming.y < 0 { 180 } else { 0 }
            } else if incoming.x < 0 {
                90
            } else {
                270
            }
        } else {
            self.angle_degrees
        };
        let base = self.power_percent.wrapping_shl(16) / 100;
        let variation = self.power_variation_percent.wrapping_mul(base) / 100;
        let speed_draw = random.next_u32(GameRandomStream::State1138);
        let speed = base
            .wrapping_sub(variation)
            .wrapping_add(fixed_mul(variation, (speed_draw & 0xffff) as i32));
        let angle_draw = random.next_u32(GameRandomStream::State1138);
        let angle = (degrees.wrapping_shl(16) / 360).wrapping_add(
            self.spread_degrees
                .wrapping_mul((angle_draw & 0xffff) as i32 - 0x8000)
                / 360,
        );
        let direction = phase_vector(angle as u16);
        parent[2] = impact.x.wrapping_add(direction.x.wrapping_mul(8)) as u32;
        parent[3] = impact.y.wrapping_add(direction.y.wrapping_mul(20)) as u32;
        parent[4] = fixed_mul(direction.x, speed).wrapping_mul(24) as u32;
        parent[5] = fixed_mul(direction.y.wrapping_neg(), speed)
            .wrapping_mul(24)
            .wrapping_neg() as u32;
        parent[8] = u32::from(ordinal);
        Some(parent)
    }
}

#[cfg(test)]
mod tests;

mod steering;
pub use steering::{HomingProfile, HomingState, HomingStep};
