use crate::fixed_word::fixed_mul;
use crate::hotseat_match::{normalize_vector, phase_vector, vector_phase};
use crate::motion_step::MotionVelocity;

/// One original453150 ballistic search trial. All words come from the checked
/// current descriptor/world and an actual candidate/target, not an invented
/// target hit or replacement projectile simulation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuShotInput {
    pub origin: [i32; 2],
    pub target: [i32; 2],
    pub force: [i32; 2],
    pub ticks: u16,
    ///Actual descriptor68 in3/7 applies the fourteen-pixel launch offset.
    pub offset_launch: bool,
    pub air_detonation: bool,
    pub ceiling: bool,
    pub solid_borders: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuShotTrial {
    pub origin: [i32; 2],
    pub target: [i32; 2],
    pub hit: [i32; 2],
    pub angle: i32,
    pub power: i32,
    pub direction: i32,
    pub initial_velocity: [i32; 2],
    pub visits: u32,
    pub drift: i32,
}

/// Original453150 computes and quantizes a trial, then samples the borrowed
/// world query. It never moves a worm, changes terrain, applies damage or
/// spends ammunition. The eventual CPU command follows the ordinary Fire path.
pub fn cpu_shot_trial(
    input: CpuShotInput,
    mut occupied: impl FnMut(i32, i32) -> bool,
) -> Option<CpuShotTrial> {
    cpu_shot_trial_with_footprint(input, |pixels| {
        super::terrain::footprint_occupied(pixels, &mut occupied)
    })
}

/// Same exact `453150` trajectory search, accepting a pre-bundled nine-point
/// `452f90` footprint predicate so callers with a combined occupancy bitmask
/// can test all eight unique offsets in one pass.
pub(super) fn cpu_shot_trial_with_footprint(
    input: CpuShotInput,
    mut footprint: impl FnMut([i32; 2]) -> bool,
) -> Option<CpuShotTrial> {
    if input.ticks == 0 {
        return None;
    }
    let ticks = i32::from(input.ticks);
    let series = ticks.wrapping_mul(ticks + 1) / 2;
    let velocity = MotionVelocity {
        x: input.target[0]
            .wrapping_sub(input.force[0].wrapping_mul(series))
            .wrapping_sub(input.origin[0])
            / ticks,
        y: input.target[1]
            .wrapping_sub(input.force[1].wrapping_mul(series))
            .wrapping_sub(input.origin[1])
            / ticks,
    };
    let normalized = normalize_vector(velocity)?;
    //Original signed conversion cannot supply a meaningful magnitude beyond
    //this domain. Such a source is unavailable, not a wrapped valid trial.
    let magnitude = i32::try_from(normalized.magnitude).ok()?;
    let power = ((magnitude / 24) / 0x369) * 0x369;
    if !(0x1999..=0x10000).contains(&power) {
        return None;
    }
    let phase = i32::from(vector_phase(
        normalized.direction.x,
        normalized.direction.y.wrapping_neg(),
    )?);
    let (angle, direction) = if phase >= 0x8000 {
        (phase.wrapping_mul(2).wrapping_sub(0x10000), -1)
    } else {
        ((0x8000 - phase) * 2, 1)
    };
    let angle = ((angle & !0x1ff).wrapping_shl(7) / 128).clamp(0, 0x10000);
    let launch_phase = if direction < 0 {
        0x20000 - angle
    } else {
        angle
    } / 2;
    let vector = phase_vector(launch_phase as u16);
    let sine = vector.x;
    let cosine = vector.y.wrapping_neg();
    let mut origin = input.origin;
    if input.offset_launch {
        origin[0] = origin[0].wrapping_add(sine.wrapping_mul(14));
        origin[1] = origin[1].wrapping_add(cosine.wrapping_mul(14));
    }
    let initial_velocity = [
        fixed_mul(sine, power).wrapping_mul(24),
        fixed_mul(cosine, power).wrapping_mul(24),
    ];
    let mut position = origin;
    let mut velocity = initial_velocity;
    let mut visits = 0_u32;
    let mut hit = false;
    //The original condition is inclusive: a time input N permits N+1 visits.
    for _ in 0..=input.ticks {
        if hit {
            break;
        }
        velocity[0] = velocity[0].wrapping_add(input.force[0]);
        velocity[1] = velocity[1].wrapping_add(input.force[1]);
        let next = [
            position[0].wrapping_add(velocity[0]),
            position[1].wrapping_add(velocity[1]),
        ];
        (position, hit) = sample_segment(position, next, &mut footprint)?;
        let [x, y] = position.map(|word| word >> 16);
        if (input.ceiling && y <= 8)
            || (input.solid_borders && (x <= 8 || x >= 0x778 || y >= 0x2b0))
        {
            return None;
        }
        visits += 1;
    }
    if visits == 0 || (!hit && !input.air_detonation) {
        return None;
    }
    let drift = position.map(|word| word >> 16);
    let straight = [
        origin[0].wrapping_add(initial_velocity[0].wrapping_mul(visits as i32)) >> 16,
        origin[1].wrapping_add(initial_velocity[1].wrapping_mul(visits as i32)) >> 16,
    ];
    let distance = drift[0]
        .wrapping_sub(straight[0])
        .wrapping_abs()
        .wrapping_add(drift[1].wrapping_sub(straight[1]).wrapping_abs());
    let drift = (distance / visits as i32).wrapping_shl(16) / 15;
    Some(CpuShotTrial {
        origin,
        target: input.target,
        hit: position.map(|word| (word >> 16).wrapping_shl(16)),
        angle,
        power,
        direction,
        initial_velocity,
        visits,
        drift,
    })
}

///452f90's own approximate footprint/query, independent of the real projectile
///collision owner. Keep the repeated left-middle probe: replacing it with the
///unqueried right-middle point would change original planning decisions.
#[inline]
fn sample_segment(
    origin: [i32; 2],
    next: [i32; 2],
    footprint: &mut impl FnMut([i32; 2]) -> bool,
) -> Option<([i32; 2], bool)> {
    let delta = [
        next[0].wrapping_sub(origin[0]),
        next[1].wrapping_sub(origin[1]),
    ];
    let count = (delta[0]
        .wrapping_abs()
        .wrapping_add(delta[1].wrapping_abs())
        >> 16)
        / 6
        + 1;
    if count < 1 {
        return None;
    }
    if count == 1 {
        if footprint(origin.map(|word| word >> 16)) {
            return Some((origin, true));
        }
        let end = [
            origin[0].wrapping_add(delta[0]),
            origin[1].wrapping_add(delta[1]),
        ];
        if footprint(end.map(|word| word >> 16)) {
            return Some((end, true));
        }
        return Some((end, false));
    }
    let mut numerator = [0_i32; 2];
    let mut position = origin;
    for _ in 0..=count {
        position = [
            origin[0].wrapping_add(numerator[0] / count),
            origin[1].wrapping_add(numerator[1] / count),
        ];
        let pixels = position.map(|word| word >> 16);
        if footprint(pixels) {
            return Some((position, true));
        }
        numerator[0] = numerator[0].wrapping_add(delta[0]);
        numerator[1] = numerator[1].wrapping_add(delta[1]);
    }
    Some((position, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footprint_trial_matches_point_trial_for_slow_fast_and_out_of_range_shots() {
        let mut wall = |x: i32, y: i32| !(20..400).contains(&x) || y >= 320;
        for (target, ticks) in [
            ([140 << 16, 200 << 16], 10),
            ([260 << 16, 180 << 16], 50),
            ([120 << 16, 200 << 16], 250),
            ([1900 << 16, 200 << 16], 5),
        ] {
            let input = CpuShotInput {
                origin: [100 << 16, 200 << 16],
                target,
                force: [0, 0x3d70],
                ticks,
                offset_launch: true,
                air_detonation: false,
                ceiling: true,
                solid_borders: false,
            };
            let by_point = cpu_shot_trial(input, wall);
            let by_footprint = cpu_shot_trial_with_footprint(input, |pixels| {
                super::super::terrain::footprint_occupied(pixels, &mut wall)
            });
            assert_eq!(by_point, by_footprint);
        }
    }
}
