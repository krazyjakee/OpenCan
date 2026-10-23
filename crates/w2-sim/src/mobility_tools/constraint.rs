//! Shared414af0/C8,414d20/D0,414d30/D4 and4061a0 numerics for60/61.
//! Root lends the SAME prepared actor/registry, never a copied constraint.

use crate::{
    fixed_word::{FixedDivError, checked_fixed_div, fixed_mul},
    ground_step::GroundPosition,
    hotseat_match::{normalize_vector, vector_phase},
    motion_step::MotionVelocity,
};
use core::fmt;

mod coefficients;

pub const CONSTRAINT_SEGMENTS: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConstraintSegment {
    ///The first original segment word. Its meaning is not inferred here.
    pub word_0: u32,
    pub angle_delta_4: i32,
}

///One bounded inline130 buffer and its retained numeric cells. Active104 and
///buffer130 presence stay in the existing prepared actor, not duplicate bools.
///Copy is available for the enclosing transaction; kernels never copy/write
///this state across a callback. Inactive segment contents are Rust state only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConstraintState {
    pub anchor_108: GroundPosition,
    pub length_110: i32,
    pub count_114: i32,
    pub segments_130: [ConstraintSegment; CONSTRAINT_SEGMENTS],
}

impl Default for ConstraintState {
    fn default() -> Self {
        Self {
            anchor_108: GroundPosition { x: 0, y: 0 },
            length_110: 0,
            count_114: 0,
            segments_130: [ConstraintSegment::default(); CONSTRAINT_SEGMENTS],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintField {
    Active104,
    AnchorX108,
    AnchorY10c,
    Length110,
    Count114,
    VelocityXd8,
    VelocityYdc,
    AngleD4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintSegmentField {
    Word0,
    Angle4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConstraintCoefficients {
    pub sine: i32,
    pub cosine: i32,
}

///42c6f0/42c6d0 consume signed32 through FILD, then the exact binary64 circle
///coefficient. Preserve that full argument and the accepted FINIT profile's
///64-bit significand product
///before reducing the trigonometric argument; never alias the input to u16.
pub fn constraint_coefficients(phase: i32) -> ConstraintCoefficients {
    coefficients::signed_phase(phase)
}

///Short-lived access to ONE actual physical actor. Scalar writes change ONLY
///the requested field. FC callbacks can change these same cells; later reads
///must see them. Allocate/release change the actual130 presence, without
///choosing gameplay, clearing the whole state or fabricating a pointer value.
pub trait ConstraintWorld {
    type Error;
    fn read(&self, field: ConstraintField) -> Result<u32, Self::Error>;
    fn write(&mut self, field: ConstraintField, value: u32) -> Result<(), Self::Error>;
    fn read_segment(&self, index: usize, field: ConstraintSegmentField)
    -> Result<u32, Self::Error>;
    fn write_segment(
        &mut self,
        index: usize,
        field: ConstraintSegmentField,
        value: u32,
    ) -> Result<(), Self::Error>;
    fn allocate_segments_130(&mut self) -> Result<(), Self::Error>;
    fn release_segments_130(&mut self) -> Result<(), Self::Error>;
    fn position(&self) -> Result<GroundPosition, Self::Error>;
    fn try_position_fc(&mut self, target: GroundPosition) -> Result<bool, Self::Error>;
    ///Neutral42c6f0/42c6d0 provider for this full signed phase. Preserve the
    ///original signed argument/product through the adapter above; a host
    ///callback error must not be replaced by collision rejection.
    fn coefficients(&self, phase: i32) -> Result<ConstraintCoefficients, Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConstraintError<E> {
    World(E),
    CountOutsideBuffer(i32),
    SegmentOutsideBuffer(i32),
    FixedDivision(FixedDivError),
}

impl<E> From<E> for ConstraintError<E> {
    fn from(error: E) -> Self {
        Self::World(error)
    }
}
impl<E: fmt::Display> fmt::Display for ConstraintError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World(error) => error.fmt(f),
            Self::CountOutsideBuffer(count) => write!(
                f,
                "constraint count{count} exceeds the bounded256-segment domain"
            ),
            Self::SegmentOutsideBuffer(index) => {
                write!(f, "constraint segment{index} is outside the bounded buffer")
            }
            Self::FixedDivision(error) => error.fmt(f),
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for ConstraintError<E> {}

fn count<W: ConstraintWorld>(world: &W) -> Result<i32, ConstraintError<W::Error>> {
    let count = world.read(ConstraintField::Count114)? as i32;
    if !(0..=CONSTRAINT_SEGMENTS as i32).contains(&count) {
        return Err(ConstraintError::CountOutsideBuffer(count));
    }
    Ok(count)
}

fn segment_index<E>(index: i32) -> Result<usize, ConstraintError<E>> {
    if !(0..CONSTRAINT_SEGMENTS as i32).contains(&index) {
        return Err(ConstraintError::SegmentOutsideBuffer(index));
    }
    Ok(index as usize)
}

fn segment_angle<W: ConstraintWorld>(
    world: &W,
    index: i32,
) -> Result<i32, ConstraintError<W::Error>> {
    world
        .read_segment(segment_index(index)?, ConstraintSegmentField::Angle4)
        .map(|value| value as i32)
        .map_err(ConstraintError::World)
}

fn zero_segment<W: ConstraintWorld>(
    world: &mut W,
    index: i32,
) -> Result<(), ConstraintError<W::Error>> {
    let index = segment_index(index)?;
    world.write_segment(index, ConstraintSegmentField::Word0, 0)?;
    world
        .write_segment(index, ConstraintSegmentField::Angle4, 0)
        .map_err(ConstraintError::World)
}

fn requested_count(length: i32) -> i32 {
    ((length / 8) >> 16).wrapping_add(1)
}

fn attachment_target<W: ConstraintWorld>(
    world: &W,
    anchor: GroundPosition,
    angle: i32,
    length: i32,
) -> Result<GroundPosition, ConstraintError<W::Error>> {
    let coefficients = world.coefficients(angle)?;
    Ok(GroundPosition {
        x: anchor.x.wrapping_add(fixed_mul(coefficients.sine, length)),
        //C8 multiplies positive cosine THEN subtracts; do not replace this
        //with fixed_mul(-cos,length), whose negative rounding can differ.
        y: anchor
            .y
            .wrapping_sub(fixed_mul(coefficients.cosine, length)),
    })
}

///Full C8 source order. A false late bound retains FC placement,108/10c/110/114;
///there is no implicit rollback or activation. Caller owns transaction errors.
pub fn attach_constraint<W: ConstraintWorld>(
    world: &mut W,
    anchor: GroundPosition,
) -> Result<bool, ConstraintError<W::Error>> {
    use ConstraintField::*;
    if world.read(Active104)? != 0 {
        return Ok(false);
    }
    let position = world.position()?;
    let delta = MotionVelocity::new(
        position.x.wrapping_sub(anchor.x),
        position.y.wrapping_sub(anchor.y),
    );
    let Some(vector) = normalize_vector(delta) else {
        return Ok(false);
    };
    let mut length = vector.magnitude as i32;
    if length < 0xa0000 {
        return Ok(false);
    }
    //42c710's returned word is already a zero-extended full-circle phase.
    let angle =
        i32::from(vector_phase(delta.x, delta.y.wrapping_neg()).expect("nonzero constraint delta"));
    let target = attachment_target(world, anchor, angle, length)?;
    if !world.try_position_fc(target)? {
        length = length.wrapping_sub(0x10000);
        let target = attachment_target(world, anchor, angle, length)?;
        if !world.try_position_fc(target)? {
            return Ok(false);
        }
    }
    world.write(AnchorX108, anchor.x as u32)?;
    world.write(AnchorY10c, anchor.y as u32)?;
    world.write(Length110, length as u32)?;
    let new_count = requested_count(length);
    world.write(Count114, new_count as u32)?;
    if new_count > CONSTRAINT_SEGMENTS as i32 {
        return Ok(false);
    }
    world.allocate_segments_130()?;
    let mut index = 0;
    while index < count(world)? {
        zero_segment(world, index)?;
        index += 1;
    }
    world.write_segment(0, ConstraintSegmentField::Angle4, angle as u32)?;
    world.write(Active104, 1)?;
    world.write(AngleD4, angle.wrapping_add(0x8000) as u32 & 0xffff)?;
    Ok(true)
}

///414d20 returns110 even when104 is zero; it is not an absolute-Y getter.
pub fn constraint_length<W: ConstraintWorld>(world: &W) -> Result<i32, W::Error> {
    world
        .read(ConstraintField::Length110)
        .map(|value| value as i32)
}

///CC414ce0 retains108/10c/110/114, releases130 only if104 was nonzero, and
///always clears the SAME original104 flag. Buffer storage policy stays Root's.
pub fn release_constraint<W: ConstraintWorld>(world: &mut W) -> Result<(), W::Error> {
    if world.read(ConstraintField::Active104)? != 0 {
        world.release_segments_130()?;
    }
    world.write(ConstraintField::Active104, 0)
}

///Shared worm virtual20/415020. Its blast receiver41a9a0 asks this BEFORE the
///damage-zero exit, so a blast can reach the tether without reaching the body.
///Points are the anchor, each later eight-pixel segment start and bodyCC/D0,
///the same list4149c0 draws. Strict Manhattan distance below(power+2)<<17;
///unlike413e50 there is no ten-pixel body allowance.
pub fn constraint_blast_reach(
    active_104: bool,
    state: &ConstraintState,
    body: GroundPosition,
    origin: GroundPosition,
    power: i32,
) -> Result<bool, ConstraintError<core::convert::Infallible>> {
    let radius = power.wrapping_add(2).wrapping_shl(17);
    if !active_104 || radius == 0 {
        return Ok(false);
    }
    if state.count_114 > CONSTRAINT_SEGMENTS as i32 {
        return Err(ConstraintError::CountOutsideBuffer(state.count_114));
    }
    let reaches = |point: GroundPosition| {
        point
            .x
            .wrapping_sub(origin.x)
            .wrapping_abs()
            .wrapping_add(point.y.wrapping_sub(origin.y).wrapping_abs())
            < radius
    };
    let mut point = state.anchor_108;
    let mut phase = 0_i32;
    for segment in &state.segments_130[..state.count_114.max(0) as usize] {
        if reaches(point) {
            return Ok(true);
        }
        phase = phase.wrapping_add(segment.angle_delta_4);
        let coefficients = constraint_coefficients(phase);
        point.x = point.x.wrapping_add(coefficients.sine.wrapping_mul(8));
        point.y = point.y.wrapping_sub(coefficients.cosine.wrapping_mul(8));
    }
    Ok(reaches(body))
}

///414d30. Prefix traversal uses eight-pixel steps; the last fractional segment
///uses fixed_mul of NEGATED cosine (different rounding from C8 subtraction).
///FC false retains only its own side effects. FC success rereads current count
///for extension and current110/velocities for the ordered success tail.
pub fn resize_constraint<W: ConstraintWorld>(
    world: &mut W,
    requested: i32,
) -> Result<bool, ConstraintError<W::Error>> {
    use ConstraintField::*;
    if world.read(Active104)? == 0 || requested < 0xa0000 {
        return Ok(false);
    }
    let new_count = requested_count(requested);
    let old_length = world.read(Length110)? as i32;
    let growing = requested >= old_length;
    if growing && new_count > CONSTRAINT_SEGMENTS as i32 {
        return Ok(false);
    }
    let mut point = GroundPosition::new(
        world.read(AnchorX108)? as i32,
        world.read(AnchorY10c)? as i32,
    );
    let mut phase = 0_i32;
    let mut index = 0_i32;
    //Grow rereads live114 at each original loop boundary; shrink holds the
    //new count computed from its incoming argument. Both remain bounded.
    while index
        < if growing {
            count(world)?.wrapping_sub(1)
        } else {
            new_count.wrapping_sub(1)
        }
    {
        phase = phase.wrapping_add(segment_angle(world, index)?);
        let coefficients = world.coefficients(phase)?;
        point.x = point.x.wrapping_add(coefficients.sine.wrapping_mul(8));
        point.y = point
            .y
            .wrapping_add(coefficients.cosine.wrapping_neg().wrapping_mul(8));
        index += 1;
    }
    let prefix_count = if growing { count(world)? } else { new_count };
    let remainder = requested.wrapping_add(1_i32.wrapping_sub(prefix_count).wrapping_shl(19));
    phase = phase.wrapping_add(segment_angle(world, index)?);
    let coefficients = world.coefficients(phase)?;
    point.x = point
        .x
        .wrapping_add(fixed_mul(coefficients.sine, remainder));
    point.y = point
        .y
        .wrapping_add(fixed_mul(coefficients.cosine.wrapping_neg(), remainder));
    if !world.try_position_fc(point)? {
        return Ok(false);
    }
    if growing {
        let current_count = count(world)?;
        for index in current_count..new_count {
            zero_segment(world, index)?;
        }
    }
    let current_length = world.read(Length110)? as i32;
    world.write(Count114, new_count as u32)?;
    let ratio =
        checked_fixed_div(current_length, requested).map_err(ConstraintError::FixedDivision)?;
    let x = world.read(VelocityXd8)? as i32;
    world.write(VelocityXd8, fixed_mul(x, ratio) as u32)?;
    let y = world.read(VelocityYdc)? as i32;
    world.write(VelocityYdc, fixed_mul(y, ratio) as u32)?;
    world.write(Length110, requested as u32)?;
    Ok(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constructor198Unavailable {
    ZeroForce,
    NonTerminatingVelocityCycle,
    VelocityOverflowDomain(i32),
}

impl fmt::Display for Constructor198Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroForce => f.write_str("constructor198 cannot terminate with zero registry force"),
            Self::NonTerminatingVelocityCycle => f.write_str("constructor198 forceMIN alternates velocityMIN/0 and cannot reach its signed threshold"),
            Self::VelocityOverflowDomain(force) => write!(f, "constructor198 force{force} requires signed velocity/lookahead overflow before its threshold; that wrapped control domain is unavailable"),
        }
    }
}
impl core::error::Error for Constructor198Unavailable {}

///4061a0: caller supplies ONE actual registry virtual1c Y-force read. No
///resource height/default/retreat value is a substitute. The closed-form sum
///is identical to the captured recurrence for positive force, including low32
///distance wrapping before the final signed shift. Zero/MIN cannot terminate;
///other negative inputs require an unproved wrapped velocity-control domain.
pub fn constructor_clearance_198(registry_force_y: i32) -> Result<i32, Constructor198Unavailable> {
    if registry_force_y >= 0x80000 {
        return Ok(0);
    }
    if registry_force_y == 0 {
        return Err(Constructor198Unavailable::ZeroForce);
    }
    if registry_force_y == i32::MIN {
        return Err(Constructor198Unavailable::NonTerminatingVelocityCycle);
    }
    if registry_force_y < 0 {
        return Err(Constructor198Unavailable::VelocityOverflowDomain(
            registry_force_y,
        ));
    }
    let force = i64::from(registry_force_y);
    let steps = (0x80000_i64 + force - 1) / force - 1;
    let distance = force * steps * (steps - 1) / 2;
    let distance = distance as i32;
    Ok(distance >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blast_reaches_tether_points_strictly_before_body_damage() {
        const PX: i32 = 0x10000;
        let at = |x: i32, y: i32| GroundPosition {
            x: x * PX,
            y: y * PX,
        };
        let mut state = ConstraintState {
            anchor_108: at(0, 0),
            length_110: 12 * PX,
            count_114: 2,
            ..ConstraintState::default()
        };
        let body = at(0, -300);
        // Phase zero steps eight pixels up; power3 is a ten-pixel radius. The
        // final computed step (0,-16) is not a point: only the body follows.
        for (active, origin, reached) in [
            (false, at(0, 9), false),
            (true, at(0, 10), false),
            (true, at(0, 9), true),
            (true, at(0, -17), true),
            (true, at(0, -25), false),
            (true, at(4, -305), true),
        ] {
            assert_eq!(
                constraint_blast_reach(active, &state, body, origin, 3),
                Ok(reached),
                "{origin:?}"
            );
        }
        let anchor_only = crate::hotseat_match::blast_hit(body, at(0, 9), 3, 100).unwrap();
        assert_eq!(anchor_only.damage_word, 0);
        state.count_114 = 0;
        assert_eq!(
            constraint_blast_reach(true, &state, body, at(0, 9), 3),
            Ok(false)
        );
        state.count_114 = CONSTRAINT_SEGMENTS as i32 + 1;
        assert_eq!(
            constraint_blast_reach(true, &state, body, at(0, 9), 3),
            Err(ConstraintError::CountOutsideBuffer(257))
        );
    }
}
