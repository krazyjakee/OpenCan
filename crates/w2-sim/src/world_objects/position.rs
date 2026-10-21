//!43ba00's separate falling-start and ground-result positions.
use super::WorldBodyError;
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CratePosition {
    pub start: GroundPosition,
    pub ground: GroundPosition,
}

///Queries use the checked crate holder and exact44200 mask. Ordinary drops
///ascend from the ORIGINAL sampled Y after finding ground; forced drops use
///the ground result directly. Repeated terminal probes remain observable.
pub fn position_crate<E>(
    requested: GroundPosition,
    waterline: i32,
    forced: bool,
    mut blocked: impl FnMut(GroundPosition, u32) -> Result<bool, E>,
) -> Result<Option<CratePosition>, WorldBodyError<E>> {
    const STEP: i32 = 8 * 65536;
    const MASK: u32 = 0x44200;
    let mut output = CratePosition {
        start: requested,
        ground: requested,
    };
    if blocked(requested, MASK)? {
        return Ok(None);
    }
    let limit = waterline.wrapping_sub(64).wrapping_shl(16);
    loop {
        let below = GroundPosition::new(output.ground.x, output.ground.y.wrapping_add(STEP));
        if blocked(below, MASK)? || output.ground.y >= limit {
            break;
        }
        output.ground.y = output
            .ground
            .y
            .checked_add(STEP)
            .ok_or(WorldBodyError::PositionOverflow)?;
    }
    let below = GroundPosition::new(output.ground.x, output.ground.y.wrapping_add(STEP));
    if !blocked(below, MASK)? {
        return Ok(None);
    }
    if forced {
        output.start = output.ground;
        return Ok(Some(output));
    }
    loop {
        let above = GroundPosition::new(output.start.x, output.start.y.wrapping_sub(STEP));
        if blocked(above, MASK)? || output.start.y <= -256 * 65536 {
            break;
        }
        output.start.y = output
            .start
            .y
            .checked_sub(STEP)
            .ok_or(WorldBodyError::PositionOverflow)?;
    }
    Ok(Some(output))
}

///43be10's75 attempts. The nearest query is45d000: wrapped signed Manhattan
///distance at the ground result, mask806200, with an inclusive64pixel bound.
///All two draws per attempt come from the enclosing match's1138 stream.
pub fn random_crate_position<E>(
    cavern: bool,
    forced: bool,
    mut draw: impl FnMut() -> u32,
    mut position: impl FnMut(GroundPosition, bool) -> Result<Option<CratePosition>, E>,
    mut nearest: impl FnMut(GroundPosition, u32) -> Result<Option<i32>, E>,
) -> Result<Option<GroundPosition>, E> {
    for _ in 0..75 {
        let x = ((draw() & 0xffff) % 0x740 + 0x20) as i32;
        let y = ((draw() & 0xffff) % if cavern { 0x780 } else { 0x1e0 }) as i32;
        let Some(candidate) = position(GroundPosition::new(x << 16, y << 16), forced)? else {
            continue;
        };
        if !cavern && candidate.start.y > -128 * 65536 && !forced {
            continue;
        }
        if nearest(candidate.ground, 0x806200)?.is_none_or(|distance| distance >= 0x400000) {
            return Ok(Some(candidate.start));
        }
    }
    Ok(None)
}
