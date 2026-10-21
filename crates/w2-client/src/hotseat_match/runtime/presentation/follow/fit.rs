//! Complete410810: target fit and X/Y correction. Unlike410380, this shrinks
//! a projected target that exceeds the inner viewport.
use super::{Bounds, CameraView};
use crate::StringErr;
use w2_sim::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};

fn project(
    view: CameraView,
    point: [i32; 2],
    depth: i32,
) -> Result<Option<([i32; 2], i32)>, FixedDivError> {
    let [x, y, z, distance] = view.words;
    let denominator = depth.wrapping_sub(z).wrapping_add(distance);
    if denominator <= 0 {
        return Ok(None);
    }
    let factor = checked_fixed_div(distance, denominator)?;
    let snap = |word: i32| word.wrapping_add(0x8000) & !0xffff;
    let projected = [
        fixed_mul(point[0].wrapping_sub(snap(x)), factor),
        fixed_mul(point[1].wrapping_sub(snap(y)), factor),
    ];
    let scale = if denominator != depth {
        fixed_mul(
            factor,
            checked_fixed_div(distance.wrapping_add(depth), distance)?,
        )
    } else {
        factor
    };
    Ok(Some((projected, scale)))
}

pub(super) fn region(
    view: &mut CameraView,
    size: [i32; 2],
    bounds: Bounds,
    depth: i32,
) -> Result<(), String> {
    let mut next = *view;
    let half = size.map(|word| word.wrapping_shl(16) / 2);
    let lower = half.map(i32::wrapping_neg);
    let first_world = [bounds.left, bounds.top];
    let last_world = [bounds.right, bounds.bottom];
    let eligible = |view, point| {
        project(view, point, depth)
            .string_err()?
            .ok_or_else(|| "The original target camera plane is ineligible.".to_owned())
    };
    let (mut first, _) = eligible(next, first_world)?;
    let (mut last, mut scale) = eligible(next, last_world)?;
    for axis in 0..2 {
        let viewport_span = half[axis].wrapping_sub(lower[axis]).wrapping_abs();
        if last[axis].wrapping_sub(first[axis]).wrapping_abs() > viewport_span {
            let span = last_world[axis]
                .wrapping_sub(first_world[axis])
                .wrapping_abs();
            let ratio = checked_fixed_div(viewport_span, span).string_err()?;
            let distance = next.words[3];
            next.words[2] = distance.wrapping_sub(checked_fixed_div(distance, ratio).string_err()?);
            //4109b4 still has two pushed division arguments: esp+48 names
            //the original left argument at restored esp+40, not right.
            (first, _) = eligible(next, first_world)?;
            (last, scale) = eligible(next, last_world)?;
            if axis == 1 {
                (last, scale) = eligible(next, last_world)?;
            }
        }
    }
    for axis in 0..2 {
        let correction = if first[axis] < lower[axis] {
            Some(first[axis].wrapping_sub(lower[axis]))
        } else if half[axis] < last[axis] {
            Some(last[axis].wrapping_sub(half[axis]))
        } else {
            None
        };
        if let Some(correction) = correction {
            next.words[axis] =
                next.words[axis].wrapping_add(checked_fixed_div(correction, scale).string_err()?);
        }
    }
    *view = next;
    Ok(())
}
