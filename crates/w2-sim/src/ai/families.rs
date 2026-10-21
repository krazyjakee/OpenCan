use super::{CpuDamageScore, CpuPlan, CpuPlanFamily};
use crate::fixed_word::fixed_mul;
use crate::hotseat_match::{normalize_vector, phase_vector, vector_phase};
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuFamilyInput {
    pub owner: u8,
    pub physical: u8,
    pub seed: u32,
    pub origin: [i32; 2],
    pub target: [i32; 2],
    pub radius: i32,
    pub power: i32,
}

///41e960's twenty-pixel Manhattan and eight-pixel vertical bounds. A placed
///plan still needs41ed20's real candidate admission and escape search before
///it may be selected. The current actor is excluded at this first score only.
pub fn cpu_placed_trial(
    input: CpuFamilyInput,
    mut score: impl FnMut([i32; 2], i32, i32, bool) -> CpuDamageScore,
) -> Option<CpuPlan> {
    let [x, y] = input.origin;
    let [tx, ty] = input.target;
    if y.wrapping_sub(ty) > 0x80000
        || x.wrapping_sub(tx)
            .wrapping_abs()
            .wrapping_add(y.wrapping_sub(ty).wrapping_abs())
            > 0x140000
    {
        return None;
    }
    let mut details = [0; 17];
    details[..7].copy_from_slice(&[
        input.radius,
        input.power,
        x,
        y,
        if tx > x { 1 } else { -1 },
        -1,
        -1,
    ]);
    Some(CpuPlan {
        owner: input.owner,
        physical: input.physical,
        saved_seed: input.seed,
        family: CpuPlanFamily::Placed,
        damage: score(input.origin, input.radius, input.power, true),
        details,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuDirectAmbiguity {
    ///Compatibility variant from the prior incomplete stack interpretation.
    ///The recovered43c7d1 write initializes the same physical slot read at
    ///43c7f9; neither supported phase branch produces this error.
    UninitializedAngle,
}

///43c770's straight ray. This is the CPU's approximate nine-point query,
///rather than an authoritative bullet or its eventual damage recipients.
pub fn cpu_direct_trial(
    input: CpuFamilyInput,
    range_pixels: i32,
    mut occupied: impl FnMut(i32, i32) -> bool,
    mut score: impl FnMut([i32; 2], i32, i32, bool) -> CpuDamageScore,
) -> Result<Option<CpuPlan>, CpuDirectAmbiguity> {
    let delta = MotionVelocity::new(
        input.target[0].wrapping_sub(input.origin[0]),
        input.target[1].wrapping_sub(input.origin[1]),
    );
    let Some(normalized) = normalize_vector(delta) else {
        return Ok(None);
    };
    let Some(phase) = vector_phase(
        normalized.direction.x,
        normalized.direction.y.wrapping_neg(),
    ) else {
        return Ok(None);
    };
    //43c7d1 writes the phase while two cdecl arguments remain on the
    //stack: [ESP+18] there is the SAME physical local [ESP+10] read at
    //43c7f9 after ADD ESP,8. Both branches have a defined angle.
    let (raw_angle, direction) = if phase < 0x8000 {
        ((0x8000_i32 - i32::from(phase)).wrapping_mul(2), 1)
    } else {
        (i32::from(phase).wrapping_mul(2).wrapping_sub(0x10000), -1)
    };
    let angle = (raw_angle & !0x1ff).wrapping_shl(7) / 128;
    let angle = angle.clamp(0, 0x10000);
    let launch_phase = if direction < 0 {
        0x20000 - angle
    } else {
        angle
    } / 2;
    let vector = phase_vector(launch_phase as u16);
    let Some(unit) = normalize_vector(MotionVelocity::new(vector.x, vector.y.wrapping_neg()))
    else {
        return Ok(None);
    };
    let range = range_pixels.wrapping_shl(16);
    if range < 0 || i32::try_from(unit.magnitude).ok().is_none_or(|m| range < m) {
        return Ok(None);
    }
    let mut travel = 0_i32;
    let mut hit = input.origin;
    while travel <= range {
        let point = [
            input.origin[0].wrapping_add(fixed_mul(unit.direction.x, travel)),
            input.origin[1].wrapping_add(fixed_mul(unit.direction.y, travel)),
        ];
        let pixels = point.map(|v| v >> 16);
        hit = pixels.map(|v| v.wrapping_shl(16));
        if footprint(pixels, &mut occupied) {
            break;
        }
        let Some(next) = travel.checked_add(0x10000) else {
            return Ok(None);
        };
        travel = next;
    }
    if travel <= 0 {
        return Ok(None);
    }
    let mut details = [0; 17];
    details[..12].copy_from_slice(&[
        input.radius,
        input.power,
        travel,
        input.origin[0],
        input.origin[1],
        input.target[0],
        input.target[1],
        hit[0],
        hit[1],
        angle,
        direction,
        -1,
    ]);
    Ok(Some(CpuPlan {
        owner: input.owner,
        physical: input.physical,
        saved_seed: input.seed,
        family: CpuPlanFamily::Direct,
        damage: score(hit, input.radius, input.power, false),
        details,
    }))
}

///405950's incoming line begins208 pixels above the world. The caller supplies
///the actual checked descriptor68/environment20 product, not an invented wind
///or gravity model. A non-descending raw input is unavailable to this bounded
///normal-world predictor rather than an unbounded loop.
pub fn cpu_targeted_trial(
    input: CpuFamilyInput,
    slope: i32,
    lower_limit: i32,
    direction: i32,
    mut occupied: impl FnMut(i32, i32) -> bool,
    mut score: impl FnMut([i32; 2], i32, i32, bool) -> CpuDamageScore,
) -> Option<CpuPlan> {
    let depth = input.target[1].wrapping_add(0xd00000);
    let horizontal = fixed_mul(depth, slope);
    let launch_x = input.target[0].wrapping_sub(horizontal);
    let normalized = normalize_vector(MotionVelocity::new(horizontal, depth))?;
    if normalized.direction.y <= 0 {
        return None;
    }
    let mut travel = 0_i32;
    let hit = loop {
        let pixels = [
            launch_x.wrapping_add(fixed_mul(normalized.direction.x, travel)) >> 16,
            fixed_mul(normalized.direction.y, travel).wrapping_sub(0xd00000) >> 16,
        ];
        if pixels[1] > lower_limit {
            return None;
        }
        if footprint(pixels, &mut occupied) {
            break pixels.map(|v| v.wrapping_shl(16));
        }
        travel = travel.checked_add(0x10000)?;
    };
    let mut details = [0; 17];
    details[..12].copy_from_slice(&[
        input.radius,
        input.power,
        input.origin[0],
        input.origin[1],
        input.target[0],
        input.target[1],
        hit[0],
        hit[1],
        launch_x,
        input.target[1],
        direction,
        -1,
    ]);
    Some(CpuPlan {
        owner: input.owner,
        physical: input.physical,
        saved_seed: input.seed,
        family: CpuPlanFamily::Targeted,
        damage: score(hit, input.radius, input.power, false),
        details,
    })
}

///44f110's actual physical13 vertical extent, integrating the positive
///initial velocity until gravity makes it nonpositive. Unknown/nonpositive
///gravity cannot be replaced by a guessed flight duration.
pub fn cpu_melee_top(jump_percent: i32, gravity: i32) -> Option<i32> {
    let mut velocity = jump_percent.wrapping_shl(17).wrapping_mul(3) / 100;
    if velocity > 0 && gravity <= 0 {
        return None;
    }
    let mut height = 0_i32;
    while velocity > 0 {
        height = height.wrapping_add(velocity);
        velocity = velocity.wrapping_sub(gravity);
    }
    Some((-15_i32).wrapping_sub(height >> 16))
}

fn footprint([x, y]: [i32; 2], occupied: &mut impl FnMut(i32, i32) -> bool) -> bool {
    //The sixth probe repeats left-middle in BOTH original predictors.
    [
        [-4, -4],
        [0, -4],
        [4, -4],
        [-4, 0],
        [0, 0],
        [-4, 0],
        [-4, 4],
        [0, 4],
        [4, 4],
    ]
    .iter()
    .any(|&[dx, dy]| occupied(x.wrapping_add(dx), y.wrapping_add(dy)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_admission_preserves_vertical_and_manhattan_edges_without_applying_damage() {
        let input = CpuFamilyInput {
            owner: 1,
            physical: 17,
            seed: 9,
            origin: [0, 10 << 16],
            target: [12 << 16, 2 << 16],
            radius: 50,
            power: 30,
        };
        let score = |position, radius, power, skip| {
            assert_eq!(
                (position, radius, power, skip),
                (input.origin, 50, 30, true)
            );
            CpuDamageScore {
                enemy: 30,
                friendly: 0,
            }
        };
        let plan = cpu_placed_trial(input, score).expect("exact20/8 boundary admitted");
        assert_eq!(plan.details[4..7], [1, -1, -1]);
        assert!(
            cpu_placed_trial(
                CpuFamilyInput {
                    target: [12 << 16, (2 << 16) - 1],
                    ..input
                },
                |_, _, _, _| panic!("rejected before scoring")
            )
            .is_none()
        );
    }
}

#[cfg(test)]
mod direct_phase_tests {
    use super::*;
    use crate::ai::{CpuExecution, CpuPhase, CpuProfile};

    #[test]
    fn both_direct_phase_branches_preserve_defined_angles_facing_queries_and_execution() {
        for direction in [-1, 1] {
            for (dy, angle) in [(-80, 0xc000), (0, 0x8000), (80, 0x4000)] {
                let input = CpuFamilyInput {
                    owner: 1,
                    physical: 9,
                    seed: 0x12345678,
                    origin: [200 << 16, 200 << 16],
                    target: [(200 + direction * 80) << 16, (200 + dy) << 16],
                    radius: 30,
                    power: 50,
                };
                let original = input;
                let mut queries = 0;
                let mut scored = None;
                let plan = cpu_direct_trial(
                    input,
                    240,
                    |x, y| {
                        queries += 1;
                        (x - 200).abs() >= 100 || (y - 200).abs() >= 100
                    },
                    |hit, radius, power, skip| {
                        assert_eq!((radius, power, skip), (30, 50, false));
                        scored = Some(hit);
                        CpuDamageScore {
                            enemy: 50,
                            friendly: 0,
                        }
                    },
                )
                .expect("both original initialized phase branches are defined")
                .unwrap();
                assert_eq!(input, original);
                assert!(queries > 0);
                assert!(plan.details[2] > 0);
                assert_eq!(plan.details[9], angle);
                assert_eq!(plan.details[10], direction);
                assert_eq!(scored, Some([plan.details[7], plan.details[8]]));
                assert_eq!((plan.details[7] - input.origin[0]).signum(), direction);
                assert_eq!(plan.saved_seed, input.seed);
                let mut execution = CpuExecution::new(CpuProfile::new(100, 0), input.seed);
                assert_eq!(plan.prepare_execution(&mut execution), CpuPhase::Family6c);
                assert_eq!(execution.face_direction, direction);
                assert_eq!(execution.aim.angle, angle);
            }
        }
    }
}
