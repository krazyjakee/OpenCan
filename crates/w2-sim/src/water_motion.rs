//! Recovered450700 branch shared by ordinary4509f0 bodies.
//! No RNG, provider entry, audio or collision ownership is inferred here.

use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterMotionProfile {
    pub drag: i32,
    pub skip_horizontal_scale: i32,
}

impl WaterMotionProfile {
    /// Exact4138d0 constructor +9c/+f0 for the ordinary admitted body class.
    pub const ORDINARY: Self = Self {
        drag: 0xcccc,
        skip_horizontal_scale: 65536,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterMotionInput {
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub mask: u32,
    pub previous_wet: u32,
    pub waterline: i32,
    pub vertical_force: i32,
    pub profile: WaterMotionProfile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterMotion {
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub wet: u32,
    pub skipped: bool,
}

pub fn water_motion<E>(
    input: WaterMotionInput,
    mut surface_blocked: impl FnMut(GroundPosition) -> Result<bool, E>,
) -> Result<WaterMotion, E> {
    let mut result = WaterMotion {
        position: input.position,
        velocity: input.velocity,
        wet: 0,
        skipped: false,
    };
    if input.mask & 0x400000 == 0 || input.position.y >> 16 <= input.waterline {
        return Ok(result);
    }
    let surface = GroundPosition::new(input.position.x, input.waterline.wrapping_shl(16));
    if input.previous_wet == 0
        && input.velocity.y.wrapping_abs().wrapping_mul(3)
            < fixed_mul(input.velocity.x, input.profile.skip_horizontal_scale).wrapping_abs()
        && input.velocity.y.wrapping_abs() < 0x80000
        && input.velocity.x.wrapping_abs() > 0x60000
        && !surface_blocked(surface)?
    {
        result.position = surface;
        result.velocity.x = fixed_mul(input.velocity.x, input.profile.drag);
        result.velocity.y = input.velocity.y.wrapping_neg();
        result.skipped = true;
    } else {
        result.velocity.x = fixed_mul(input.velocity.x, input.profile.drag);
        result.velocity.y =
            fixed_mul(input.velocity.y, input.profile.drag).wrapping_add(input.vertical_force);
        result.wet = 1;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> WaterMotionInput {
        WaterMotionInput {
            position: GroundPosition::new(10 << 16, 697 << 16),
            velocity: MotionVelocity::new(7 << 16, 1 << 16),
            mask: 0x400000,
            previous_wet: 0,
            waterline: 696,
            vertical_force: 0x3d70,
            profile: WaterMotionProfile::ORDINARY,
        }
    }
    #[test]
    fn strict_skip_edges_previous_wet_and_actual_surface_contact_select_drag_or_skip() {
        let original = input();
        let skipped = water_motion(original, |position| {
            assert_eq!(position, GroundPosition::new(10 << 16, 696 << 16));
            Ok::<_, ()>(false)
        })
        .unwrap();
        assert!(skipped.skipped);
        assert_eq!(skipped.velocity.y, -65536);
        assert_eq!(skipped.wet, 0);
        for (previous_wet, vx, vy, blocked) in [
            (1, 7 << 16, 1 << 16, false),
            (0, 6 << 16, 1 << 16, false),
            (0, 7 << 16, 8 << 16, false),
            (0, 7 << 16, 1 << 16, true),
            (0, 9 << 16, 3 << 16, false),
        ] {
            let input = WaterMotionInput {
                previous_wet,
                velocity: MotionVelocity { x: vx, y: vy },
                ..original
            };
            let wet = water_motion(input, |_| Ok::<_, ()>(blocked)).unwrap();
            assert_eq!(wet.position, original.position);
            assert_eq!(
                wet.velocity,
                MotionVelocity::new(fixed_mul(vx, 0xcccc), fixed_mul(vy, 0xcccc) + 0x3d70)
            );
            assert_eq!(wet.wet, 1);
            assert!(!wet.skipped);
        }
    }
    #[test]
    fn waterline_is_strict_and_dry_path_never_queries_or_retains_old_wet_state() {
        for (mask, y) in [(0, 700), (0x400000, 696), (0x400000, -1)] {
            let input = WaterMotionInput {
                mask,
                previous_wet: 1,
                position: GroundPosition { x: 0, y: y << 16 },
                ..input()
            };
            let result =
                water_motion::<()>(input, |_| panic!("dry path queried water surface")).unwrap();
            assert_eq!(result.position, input.position);
            assert_eq!(result.velocity, input.velocity);
            assert_eq!(result.wet, 0);
        }
    }
}
