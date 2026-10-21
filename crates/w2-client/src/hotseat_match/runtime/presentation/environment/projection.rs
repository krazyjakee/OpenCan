//! Retained original view projection and bounds adjustment. UI zoom and DPI
//! do not replace the four original fixed words or their arithmetic.

use w2_sim::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneView {
    pub(in crate::hotseat_match) words: [i32; 4],
}

impl Default for SceneView {
    fn default() -> Self {
        //Complete410120: the retained distance is256 fixed pixels. Neither
        //410140 nor a display resize initializes this fourth word again.
        Self {
            words: [0, 0, 0, 256 << 16],
        }
    }
}

impl SceneView {
    ///`410140` writes exactly three words. The retained fourth word is not a
    ///fourth argument, a newly selected default, or a value to reset here.
    pub(in crate::hotseat_match) fn set_position(&mut self, position: [i32; 3]) {
        self.words[..3].copy_from_slice(&position);
    }

    ///410180's third input chooses the denominator; its fourth input is the
    ///comparison/correction depth. They are separate words even though the
    ///actual410380 caller supplies the same depth twice.
    fn point_with_scale(
        self,
        x: i32,
        y: i32,
        depth: i32,
        scale_depth: i32,
    ) -> Result<Option<([i32; 2], i32)>, FixedDivError> {
        let [view_x, view_y, view_depth, distance] = self.words;
        let denominator = depth.wrapping_sub(view_depth).wrapping_add(distance);
        if denominator <= 0 {
            return Ok(None);
        }
        let factor = checked_fixed_div(distance, denominator)?;
        let snapped = |word: i32| word.wrapping_add(0x8000) & !0xffff;
        let projected = [
            fixed_mul(x.wrapping_sub(snapped(view_x)), factor),
            fixed_mul(y.wrapping_sub(snapped(view_y)), factor),
        ];
        //The original also computes a scale after X/Y, although the layer
        //call does not forward it. Preserve its division error domain/order.
        let scale = if denominator != scale_depth {
            let ratio = checked_fixed_div(distance.wrapping_add(scale_depth), distance)?;
            fixed_mul(factor, ratio)
        } else {
            factor
        };
        Ok(Some((projected, scale)))
    }

    pub(in crate::hotseat_match) fn point(
        self,
        x: i32,
        y: i32,
        depth: i32,
    ) -> Result<Option<[i32; 2]>, FixedDivError> {
        Ok(self
            .point_with_scale(x, y, depth, depth)?
            .map(|(point, _)| point))
    }

    ///Inverse of the SAME depth-zero projection for a human target proposal.
    ///Admission remains with the actual normal target/control owner.
    pub(super) fn world_point(
        self,
        projected: [i32; 2],
    ) -> Result<Option<[i32; 2]>, FixedDivError> {
        let [x, y, depth, distance] = self.words;
        let denominator = distance.wrapping_sub(depth);
        if denominator <= 0 {
            return Ok(None);
        }
        let factor = checked_fixed_div(distance, denominator)?;
        let snapped = |word: i32| word.wrapping_add(0x8000) & !0xffff;
        Ok(Some([
            checked_fixed_div(projected[0], factor)?.wrapping_add(snapped(x)),
            checked_fixed_div(projected[1], factor)?.wrapping_add(snapped(y)),
        ]))
    }

    ///Complete410380. Width/height are logical surface pixels, not host
    ///wall time, UI points or a replacement simulation/world extent. Retain
    ///the original horizontal-fit then vertical-fit then X/Y clamp order.
    ///An ineligible plane or numeric error preserves the retained view.
    pub(in crate::hotseat_match) fn fit(
        &mut self,
        size: [i32; 2],
        world: [i32; 4],
        depth: i32,
    ) -> Result<bool, FixedDivError> {
        let mut next = *self;
        let half = size.map(|value| value.wrapping_shl(16) / 2);
        let lower = half.map(i32::wrapping_neg);
        let [left, top, right, bottom] = world;
        let Some((mut first, _)) = next.point_with_scale(left, top, depth, depth)? else {
            return Ok(false);
        };
        let Some((mut last, mut scale)) = next.point_with_scale(right, bottom, depth, depth)?
        else {
            return Ok(false);
        };
        for axis in 0..2 {
            let viewport_span = half[axis].wrapping_sub(lower[axis]).wrapping_abs();
            if last[axis].wrapping_sub(first[axis]).wrapping_abs() < viewport_span {
                let world_span = (if axis == 0 {
                    right.wrapping_sub(left)
                } else {
                    bottom.wrapping_sub(top)
                })
                .wrapping_abs();
                let ratio = checked_fixed_div(viewport_span, world_span)?;
                let distance = next.words[3];
                next.words[2] = distance.wrapping_sub(checked_fixed_div(distance, ratio)?);
                let Some((point, _)) = next.point_with_scale(left, top, depth, depth)? else {
                    return Ok(false);
                };
                first = point;
                let Some((point, factor)) = next.point_with_scale(right, bottom, depth, depth)?
                else {
                    return Ok(false);
                };
                last = point;
                scale = factor;
                //The vertical branch's final explicit410180 call repeats
                //the right/bottom point after both inline projections.
                if axis == 1 {
                    let Some((point, factor)) =
                        next.point_with_scale(right, bottom, depth, depth)?
                    else {
                        return Ok(false);
                    };
                    last = point;
                    scale = factor;
                }
            }
        }
        for axis in 0..2 {
            let correction = if lower[axis] < first[axis] {
                Some(first[axis].wrapping_sub(lower[axis]))
            } else if last[axis] < half[axis] {
                Some(last[axis].wrapping_sub(half[axis]))
            } else {
                None
            };
            if let Some(correction) = correction {
                next.words[axis] =
                    next.words[axis].wrapping_add(checked_fixed_div(correction, scale)?);
            }
        }
        *self = next;
        Ok(true)
    }

    ///`40f330` case4 forwards fixed X/Y plus resource/phase to graphics68.
    ///Both projected points must be eligible before either mixed coordinate
    ///is used. A mode1 layer takes X from depth2 and Y from depth1.
    pub(super) fn layer(self, packet: [u32; 9]) -> Result<Option<[u32; 4]>, FixedDivError> {
        let [_, _, mode, x, y, first_depth, second_depth, resource, phase] = packet;
        let Some(first) = self.point(x as i32, y as i32, first_depth as i32)? else {
            return Ok(None);
        };
        let position = if mode == 0 {
            first
        } else {
            let Some(second) = self.point(x as i32, y as i32, second_depth as i32)? else {
                return Ok(None);
            };
            [
                if mode & 1 != 0 { second[0] } else { first[0] },
                if mode & 2 != 0 { second[1] } else { first[1] },
            ]
        };
        Ok(Some([
            position[0] as u32,
            position[1] as u32,
            resource,
            phase,
        ]))
    }

    ///40f2a0 tag9 always uses mode0 at the selected main caller. Its fifth
    ///argument is an INTEGER line count; it is not projected or snapped into
    ///another depth. The uninitialized mode0 second-depth slot is never read.
    pub(super) fn terrain(self, arguments: [u32; 6]) -> Result<Option<[i32; 4]>, FixedDivError> {
        let [_, x, y, depth, rows, flags] = arguments;
        Ok(self
            .point(
                (x & 0xffff_0000) as i32,
                (y & 0xffff_0000) as i32,
                (depth & 0xffff_0000) as i32,
            )?
            .map(|position| {
                [
                    position[0] >> 16,
                    position[1] >> 16,
                    rows as i32,
                    flags as i32,
                ]
            }))
    }

    ///The complete cached case0 projects both rectangle corners at the same
    ///depth, then forwards integer pixel coordinates plus the resolved color
    ///to graphics64. This does not guess that recipient's edge convention.
    pub(super) fn region(self, packet: [u32; 8]) -> Result<Option<[u32; 5]>, FixedDivError> {
        let [_, _, color, left, top, right, bottom, depth] = packet;
        let Some(first) = self.point(left as i32, top as i32, depth as i32)? else {
            return Ok(None);
        };
        let Some(second) = self.point(right as i32, bottom as i32, depth as i32)? else {
            return Ok(None);
        };
        Ok(Some([
            (first[0] >> 16) as u32,
            (first[1] >> 16) as u32,
            (second[0] >> 16) as u32,
            (second[1] >> 16) as u32,
            color,
        ]))
    }

    ///Case8 forwards integer Y and the image to graphics54. Its source X
    ///projection is computed but not forwarded, just as the scale is not.
    pub(super) fn gradient(self, packet: [u32; 5]) -> Result<Option<[u32; 2]>, FixedDivError> {
        let [_, _, y, depth, image] = packet;
        Ok(self
            .point(0, y as i32, depth as i32)?
            .map(|point| [(point[1] >> 16) as u32, image]))
    }
}
