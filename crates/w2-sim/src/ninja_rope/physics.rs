//! The attached branch's one `451150` sweep over the existing live constraint.
//! Scratch origins are temporary query data; segment cells remain in the world.

use crate::motion_step::MotionVelocity;
use crate::{
    fixed_word::{checked_fixed_div, fixed_mul},
    ground_step::GroundPosition,
    mobility_tools::constraint::{
        CONSTRAINT_SEGMENTS, ConstraintError, ConstraintField as F, ConstraintSegmentField as S,
        ConstraintWorld,
    },
};

///414630 ignores its contact argument and negates each fixed-scaled component.
///The caller supplies the actual bodyC4; no friction/bounce alias is implied.
pub fn attached_base_velocity(velocity: MotionVelocity, coefficient_c4: i32) -> MotionVelocity {
    MotionVelocity::new(
        fixed_mul(velocity.x, coefficient_c4).wrapping_neg(),
        fixed_mul(velocity.y, coefficient_c4).wrapping_neg(),
    )
}

///Actual418ef0 virtual30 over the SAME actor. Its base414630 is a distinct
///delegate from free-body virtual2c, and cannot be replaced by edge reflection.
pub trait RopeAttachedContactHost {
    type Error;
    type Contact: Copy;
    fn base_contact_414630(&mut self, hit: Self::Contact) -> Result<(), Self::Error>;
    fn current_velocity(&mut self) -> Result<MotionVelocity, Self::Error>;
    fn word_2ac(&self) -> Result<u32, Self::Error>;
    fn clear_2ac(&mut self) -> Result<(), Self::Error>;
    fn impulse_114(&mut self, velocity: MotionVelocity) -> Result<(), Self::Error>;
}

pub fn attached_contact<H: RopeAttachedContactHost>(
    host: &mut H,
    hit: H::Contact,
) -> Result<(), H::Error> {
    host.base_contact_414630(hit)?;
    let velocity = host.current_velocity()?;
    if host.word_2ac()? != 0
        && velocity
            .x
            .wrapping_abs()
            .wrapping_add(velocity.y.wrapping_abs())
            < 0x100000
    {
        host.impulse_114(velocity)?;
        host.clear_2ac()?;
    }
    Ok(())
}

pub trait RopeSweepWorld: ConstraintWorld {
    type Contact: Copy;
    /// The original terrain holder's virtual44 point predicate, pixel inputs.
    fn segment_point(&mut self, pixel: [i32; 2]) -> Result<bool, Self::Error>;
    /// Same prepared44ff60 contact query/cache, with current source/mask.
    fn sweep_contact(
        &mut self,
        position: GroundPosition,
    ) -> Result<Option<Self::Contact>, Self::Error>;
    /// A successful sweep writes CC/D0 directly; it does not invoke FC or wake.
    fn swept_position(&mut self, position: GroundPosition) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy)]
struct Scratch {
    origin: GroundPosition,
    phase: i32,
}

fn read<W: ConstraintWorld>(world: &W, field: F) -> Result<i32, ConstraintError<W::Error>> {
    world
        .read(field)
        .map(|word| word as i32)
        .map_err(ConstraintError::World)
}
fn segment<W: ConstraintWorld>(
    world: &W,
    index: usize,
    field: S,
) -> Result<i32, ConstraintError<W::Error>> {
    world
        .read_segment(index, field)
        .map(|word| word as i32)
        .map_err(ConstraintError::World)
}
fn live_count<W: ConstraintWorld>(world: &W) -> Result<usize, ConstraintError<W::Error>> {
    let count = read(world, F::Count114)?;
    if !(1..=CONSTRAINT_SEGMENTS as i32).contains(&count) {
        return Err(ConstraintError::CountOutsideBuffer(count));
    }
    Ok(count as usize)
}

/// One original call, retaining the supplied remaining16.16 fraction. A corner
/// collision updates its live marker and leaves the last accepted body pose;
/// a returned body contact is dispatched by the enclosing shared body kernel.
/// Errors retain earlier writes for the existing outer transaction to roll back.
pub fn attached_sweep<W: RopeSweepWorld>(
    world: &mut W,
    remaining: &mut u32,
) -> Result<Option<W::Contact>, ConstraintError<W::Error>> {
    let mut origin = GroundPosition::new(read(world, F::AnchorX108)?, read(world, F::AnchorY10c)?);
    let mut scratch = [Scratch {
        origin: GroundPosition { x: 0, y: 0 },
        phase: 0,
    }; CONSTRAINT_SEGMENTS];
    let mut phase = 0i32;
    let mut index = 0;
    while index < live_count(world)? {
        phase = phase.wrapping_add(segment(world, index, S::Angle4)?);
        scratch[index] = Scratch { origin, phase };
        let c = world.coefficients(phase)?;
        origin.x = origin.x.wrapping_add(c.sine.wrapping_mul(8));
        origin.y = origin.y.wrapping_sub(c.cosine.wrapping_mul(8));
        index += 1;
    }
    let c = world.coefficients(phase)?;
    let speed = fixed_mul(read(world, F::VelocityXd8)?, c.cosine)
        .wrapping_add(fixed_mul(read(world, F::VelocityYdc)?, c.sine));
    if speed == 0 {
        world.write(F::VelocityXd8, 0)?;
        world.write(F::VelocityYdc, 0)?;
        *remaining = 0;
        return Ok(None);
    }
    let speed = speed.clamp(-0x100000, 0x100000);
    let direction = if speed < 0 { -1i32 } else { 1 };
    let length = read(world, F::Length110)?;
    // SAR16 then signed/8, then low-word SHL19 is not fixed length/8.
    let mut free_length = length.wrapping_sub(((length >> 16) / 8).wrapping_shl(19));
    let mut first = live_count(world)? - 1;
    while first > 0 && segment(world, first - 1, S::Word0)? == 0 {
        free_length = free_length.wrapping_add(0x80000);
        first -= 1;
    }
    if free_length <= 0x10000 {
        *remaining = 0;
        return Ok(None);
    }
    let rate = checked_fixed_div(speed, fixed_mul(0x6487e, free_length))
        .map_err(ConstraintError::FixedDivision)?
        .clamp(-0x1999, 0x1999);
    let steps = (speed.wrapping_abs() >> 16).wrapping_add(1);
    let mut completed = 0;
    for step in 1..=steps {
        let fraction = step.wrapping_shl(16) / steps;
        let next_phase = phase.wrapping_add(fixed_mul(rate, fraction));
        if first != 0 && segment(world, first - 1, S::Word0)? != direction {
            let pivot = scratch[first - 1].phase;
            if (phase <= pivot && next_phase > pivot) || (phase >= pivot && next_phase < pivot) {
                world.write_segment(first, S::Angle4, 0)?;
                world.write_segment(first - 1, S::Word0, 0)?;
                return Ok(None); // This branch leaves the supplied fraction unchanged.
            }
        }
        let mut probe = scratch[first].origin;
        let mut cursor = first;
        while cursor + 1 < live_count(world)? {
            let c = world.coefficients(next_phase)?;
            probe.x = probe.x.wrapping_add(c.sine.wrapping_mul(8));
            probe.y = probe.y.wrapping_sub(c.cosine.wrapping_mul(8));
            if world.segment_point([probe.x >> 16, probe.y >> 16])? {
                world.write_segment(cursor, S::Word0, direction as u32)?;
                *remaining = remaining.wrapping_sub(fixed_mul(*remaining as i32, completed) as u32);
                return Ok(None);
            }
            cursor += 1;
        }
        let c = world.coefficients(next_phase)?;
        let target = GroundPosition {
            x: scratch[first]
                .origin
                .x
                .wrapping_add(fixed_mul(free_length, c.sine)),
            y: scratch[first]
                .origin
                .y
                .wrapping_sub(fixed_mul(free_length, c.cosine)),
        };
        if let Some(hit) = world.sweep_contact(target)? {
            *remaining = remaining.wrapping_sub(fixed_mul(*remaining as i32, completed) as u32);
            return Ok(Some(hit));
        }
        let delta = if first == 0 {
            next_phase
        } else {
            next_phase.wrapping_sub(scratch[first - 1].phase)
        };
        world.write_segment(first, S::Angle4, delta as u32)?;
        // The original recomputes both coefficients after the query/store.
        let c = world.coefficients(next_phase)?;
        world.write(F::VelocityXd8, fixed_mul(speed, c.cosine) as u32)?;
        let c = world.coefficients(next_phase)?;
        world.write(F::VelocityYdc, fixed_mul(speed, c.sine) as u32)?;
        world.swept_position(target)?;
        completed = fraction;
    }
    *remaining = 0;
    Ok(None)
}

/// The4509f0 branch after its two sweep/virtual30 visits, before common clamp
/// and support/sleep tail. The mask here is an explicit original ANDffff.
pub fn finish_attached_motion<W: ConstraintWorld>(
    world: &mut W,
    coefficient_c8: i32,
) -> Result<(), ConstraintError<W::Error>> {
    let mut phase = 0i32;
    for index in 0..live_count(world)? {
        phase = phase.wrapping_add(segment(world, index, S::Angle4)?);
    }
    world.write(F::AngleD4, phase.wrapping_add(0x8000) as u32 & 0xffff)?;
    let phase = phase as u32 & 0xffff;
    let c = world.coefficients(phase as i32)?;
    let projection = fixed_mul(read(world, F::VelocityXd8)?, c.cosine)
        .wrapping_add(fixed_mul(read(world, F::VelocityYdc)?, c.sine));
    let damping = if phase < 0x8001 {
        (phase as i32) < coefficient_c8 && projection < 0
    } else {
        ((0x10000 - phase) as i32) < coefficient_c8 && projection > 0
    };
    if damping {
        let x = read(world, F::VelocityXd8)?.wrapping_mul(19) / 20;
        world.write(F::VelocityXd8, x as u32)?;
        let y = read(world, F::VelocityYdc)?.wrapping_mul(19) / 20;
        world.write(F::VelocityYdc, y as u32)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
