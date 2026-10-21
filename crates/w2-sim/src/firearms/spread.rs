//! Original424090 trigger spread and424d90 ordered per-ray rotation.

use crate::fixed_word::fixed_mul;
use crate::hotseat_match::phase_vector;
use crate::motion_step::MotionVelocity;

/// The original signed low-word product wraps before signed division by360.
/// Zero spread still consumes its caller's random draw.
pub fn spread_phase(degrees: i32, draw: u32) -> i32 {
    let centered = (draw & 0xffff) as i32 - 0x8000;
    degrees.wrapping_mul(centered) / 360
}

/// Original424090 aims from the trigger draw `fire_shot` takes before any
/// 424d90 ray draw.
/// The returned Y is the packet's positive cosine, not screen-down motion.
pub(super) fn aim_direction(
    aim: i32,
    facing: i32,
    trigger_spread_degrees: i32,
    trigger_draw: u32,
) -> MotionVelocity {
    let reflected = if facing < 0 {
        0x20000_i32.wrapping_sub(aim)
    } else {
        aim
    };
    let angle = reflected.wrapping_add(spread_phase(trigger_spread_degrees, trigger_draw));
    let direction = phase_vector((angle / 2) as u16);
    MotionVelocity::new(direction.x, direction.y.wrapping_neg())
}

pub(super) fn rotated_direction(direction: MotionVelocity, phase: i32) -> MotionVelocity {
    let unit = phase_vector(phase as u16);
    let cosine = unit.y.wrapping_neg();
    let sine = unit.x;
    MotionVelocity::new(
        fixed_mul(cosine, direction.x).wrapping_add(fixed_mul(sine, direction.y)),
        fixed_mul(cosine, direction.y).wrapping_add(fixed_mul(sine.wrapping_neg(), direction.x)),
    )
}
