//! Translated nonzero overlap recovered from `worms2.exe` procedure `0x417280`.
//!
//! The original scans a source descriptor against terrain image field `+0x38c0`.
//! This bounded mono profile implements that predicate, without assigning a
//! universal solidity rule, entity type, movement response or weapon behavior.

use core::fmt;

use crate::terrain::MonoMask;

/// Defensive bound on source pixel queries in one overlap call.
/// The original predicate contains no equivalent work limit.
pub const MAX_STAMP_PIXELS: u32 = 1_048_576;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StampError {
    ExtentOutsideImage,
    TooManyPixels,
}

impl fmt::Display for StampError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExtentOutsideImage => f.write_str("stamp extent exceeds its source image"),
            Self::TooManyPixels => f.write_str("stamp extent exceeds the pixel-query limit"),
        }
    }
}

impl core::error::Error for StampError {}

/// Borrowed source image and the descriptor fields read by the original predicate.
///
/// Width/height correspond to original descriptor offsets `+0x08/+0x0c`;
/// anchor offsets correspond to `+0x10/+0x14`. The original also has an unused
/// field at `+0x04`, which this type does not reproduce. Source coordinates start
/// at zero, independently of the image's clipping rectangle.
#[derive(Clone, Copy, Debug)]
pub struct MonoStamp<'a> {
    image: MonoMask<'a>,
    width: i32,
    height: i32,
    offset_x: i32,
    offset_y: i32,
}

impl<'a> MonoStamp<'a> {
    /// Preserve signed nonpositive extents as empty, as in the original predicate.
    /// Positive extents must fit the source dimensions and pixel-query budget.
    /// Those two checks define a defensive supported profile, not original checks.
    pub fn new(
        image: MonoMask<'a>,
        width: i32,
        height: i32,
        offset_x: i32,
        offset_y: i32,
    ) -> Result<Self, StampError> {
        if width > 0 && height > 0 {
            let layout = image.layout();
            if width > i32::from(layout.width()) || height > i32::from(layout.height()) {
                return Err(StampError::ExtentOutsideImage);
            }
            // Extent validation bounds both positive values to u16::MAX, so
            // their product fits in u32 on all supported target pointer widths.
            if (width as u32) * (height as u32) > MAX_STAMP_PIXELS {
                return Err(StampError::TooManyPixels);
            }
        }
        Ok(Self {
            image,
            width,
            height,
            offset_x,
            offset_y,
        })
    }
}

/// Return whether a nonzero source pixel covers a nonzero target pixel.
///
/// Scan rows first, then columns, returning immediately at the first overlap.
/// The anchor is translated by the descriptor's offsets with native 32-bit
/// wrapping subtraction/addition. Both getters retain their signed half-open
/// clipping and zero-outside behavior. The two borrowed images remain unchanged.
pub fn nonzero_overlap(
    target: &MonoMask<'_>,
    stamp: &MonoStamp<'_>,
    anchor_x: i32,
    anchor_y: i32,
) -> bool {
    // A nonpositive width never reads a source pixel in the original, even if
    // its outer row loop is positive. Avoid that empty loop in this pure profile.
    if stamp.width <= 0 || stamp.height <= 0 {
        return false;
    }
    let origin_x = anchor_x.wrapping_sub(stamp.offset_x);
    let origin_y = anchor_y.wrapping_sub(stamp.offset_y);
    // `target.get` is zero outside its clip and the answer is order-free, so
    // only source pixels landing inside the clip can matter. Coordinates that
    // would wrap keep the complete scan.
    let clip = target.layout().clip();
    if let (Some(_), Some(_)) = (
        origin_x.checked_add(stamp.width),
        origin_y.checked_add(stamp.height),
    ) {
        let source_layout = stamp.image.layout();
        let source_clip = source_layout.clip();
        let left = clip.left.saturating_sub(origin_x).max(source_clip.left);
        let right = clip
            .right
            .saturating_sub(origin_x)
            .min(stamp.width)
            .min(source_clip.right);
        let top = clip.top.saturating_sub(origin_y).max(source_clip.top);
        let bottom = clip
            .bottom
            .saturating_sub(origin_y)
            .min(stamp.height)
            .min(source_clip.bottom);
        if left >= right || top >= bottom {
            return false;
        }
        // Both clips validated these row/column addresses. Compare up to eight
        // source bits per step, preserving partial bytes and padded strides.
        let target_layout = target.layout();
        for y in top..bottom {
            let source_row = y as usize * source_layout.stride();
            let target_row = (origin_y + y) as usize * target_layout.stride();
            let mut x = left;
            while x < right {
                let count = (right - x).min(8) as u32;
                let sx = x as usize;
                let tx = (origin_x + x) as usize;
                let source = row_bits(stamp.image.rows(), source_row, sx, count);
                if source != 0 && source & row_bits(target.rows(), target_row, tx, count) != 0 {
                    return true;
                }
                x += count as i32;
            }
        }
        return false;
    }
    // Preserve wrapping coordinates even for stamps crossing i32::MAX.
    for source_y in 0..stamp.height {
        for source_x in 0..stamp.width {
            if stamp.image.get(source_x, source_y) != 0
                && target.get(
                    origin_x.wrapping_add(source_x),
                    origin_y.wrapping_add(source_y),
                ) != 0
            {
                return true;
            }
        }
    }
    false
}

fn row_bits(rows: &[u8], row: usize, x: usize, count: u32) -> u16 {
    let shift = x & 7;
    let index = row + (x >> 3);
    let mut bits = u16::from(rows[index]) >> shift;
    if shift + count as usize > 8 {
        bits |= u16::from(rows[index + 1]) << (8 - shift);
    }
    bits & ((1 << count) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{ClipRect, MaskLayout};

    #[test]
    fn byte_scan_preserves_unaligned_clips_padding_and_partial_stamp_extents() {
        for width in [1, 7, 8, 9, 15, 17, 31] {
            let layout = MaskLayout::aligned(width, 5).unwrap();
            let mut source_rows = [0_u8; 20];
            let mut target_rows = [0_u8; 20];
            for index in 0..20 {
                source_rows[index] = (index as u8).wrapping_mul(67).wrapping_add(139);
                target_rows[index] = (index as u8).wrapping_mul(29).wrapping_add(71);
            }
            for inset in [0, 1, width / 2] {
                let inset = inset.min(width / 2);
                let source_layout = layout
                    .with_clip(ClipRect {
                        left: i32::from(inset),
                        top: 1,
                        right: i32::from(width - inset),
                        bottom: 4,
                    })
                    .unwrap();
                let target_layout = layout
                    .with_clip(ClipRect {
                        left: 0,
                        top: 0,
                        right: i32::from(width.saturating_sub(1)),
                        bottom: 5,
                    })
                    .unwrap();
                let source = MonoMask::new(source_layout, &source_rows).unwrap();
                let target = MonoMask::new(target_layout, &target_rows).unwrap();
                for extent in [1, i32::from(width)] {
                    let stamp = MonoStamp::new(source, extent, 4, -3, 2).unwrap();
                    for y in -7..9 {
                        for x in -40..40 {
                            let full = (0..4).any(|sy| {
                                (0..extent).any(|sx| {
                                    source.get(sx, sy) != 0
                                        && target.get(x + 3 + sx, y - 2 + sy) != 0
                                })
                            });
                            assert_eq!(
                                nonzero_overlap(&target, &stamp, x, y),
                                full,
                                "width={width} inset={inset} extent={extent} anchor={x},{y}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn clipped_scan_matches_the_complete_scan_at_every_anchor() {
        // A 20x12 target with a sub-rectangle clip and a scattered pattern.
        let layout = MaskLayout::packed(20, 12)
            .unwrap()
            .with_clip(ClipRect {
                left: 2,
                top: 1,
                right: 17,
                bottom: 10,
            })
            .unwrap();
        let mut rows = [0_u8; 36];
        for (index, byte) in rows.iter_mut().enumerate() {
            *byte = (index as u8).wrapping_mul(37) & 0b1001_0110;
        }
        let target = MonoMask::new(layout, &rows).unwrap();
        let source_layout = MaskLayout::packed(5, 4).unwrap();
        let source_rows = [0b10001, 0b01010, 0b00100, 0b11011];
        let source = MonoMask::new(source_layout, &source_rows).unwrap();
        let stamp = MonoStamp::new(source, 5, 4, 2, 1).unwrap();
        let complete = |x: i32, y: i32| {
            let origin = [x.wrapping_sub(2), y.wrapping_sub(1)];
            (0..4).any(|sy| {
                (0..5).any(|sx| {
                    source.get(sx, sy) != 0
                        && target.get(origin[0].wrapping_add(sx), origin[1].wrapping_add(sy)) != 0
                })
            })
        };
        let mut hits = 0;
        for y in -8..20 {
            for x in -10..30 {
                assert_eq!(
                    nonzero_overlap(&target, &stamp, x, y),
                    complete(x, y),
                    "{x} {y}"
                );
                hits += usize::from(complete(x, y));
            }
        }
        assert!(hits > 0);
        for (x, y) in [
            (i32::MAX, 3),
            (i32::MAX - 2, i32::MAX),
            (i32::MIN, 4),
            (5, i32::MIN + 1),
            (i32::MIN + 3, i32::MAX - 1),
        ] {
            assert_eq!(
                nonzero_overlap(&target, &stamp, x, y),
                complete(x, y),
                "{x} {y}"
            );
        }
    }

    #[test]
    fn follows_source_shape_and_requires_nonzero_pixels_in_both_images() {
        let layout = MaskLayout::packed(3, 2).unwrap();
        let source_rows = [0b101, 0b010];
        let source = MonoMask::new(layout, &source_rows).unwrap();
        let stamp = MonoStamp::new(source, 3, 2, 0, 0).unwrap();
        for (rows, expected) in [
            ([0b010, 0b101], false),
            ([0, 0], false),
            ([0b100, 0], true),
            ([0, 0b010], true),
        ] {
            let target = MonoMask::new(layout, &rows).unwrap();
            assert_eq!(nonzero_overlap(&target, &stamp, 0, 0), expected);
        }
        assert_eq!(source.rows(), &source_rows);
    }

    #[test]
    fn subtracts_descriptor_offsets_before_translating_each_source_coordinate() {
        let source = MonoMask::new(MaskLayout::packed(2, 2).unwrap(), &[0, 0b10]).unwrap();
        let stamp = MonoStamp::new(source, 2, 2, 3, 5).unwrap();
        let target_rows = [0, 0, 0b0001_0000, 0];
        let target = MonoMask::new(MaskLayout::packed(8, 4).unwrap(), &target_rows).unwrap();
        // Source (1,1) maps to (7-3+1, 6-5+1) = (5,2), which is unset.
        assert!(!nonzero_overlap(&target, &stamp, 7, 6));
        // Moving the horizontal anchor left maps the same pixel to (4,2).
        assert!(nonzero_overlap(&target, &stamp, 6, 6));
        assert!(!nonzero_overlap(&target, &stamp, 6, 5));
        assert_eq!(target.rows(), &target_rows);
    }

    #[test]
    fn respects_source_and_target_clips_without_rebasing_either_image() {
        let source_layout = MaskLayout::packed(4, 2)
            .unwrap()
            .with_clip(ClipRect {
                left: 2,
                top: 1,
                right: 3,
                bottom: 2,
            })
            .unwrap();
        let source = MonoMask::new(source_layout, &[0xff, 0xff]).unwrap();
        let stamp = MonoStamp::new(source, 4, 2, 0, 0).unwrap();
        let target_layout = MaskLayout::packed(4, 2)
            .unwrap()
            .with_clip(ClipRect {
                left: 1,
                top: 1,
                right: 2,
                bottom: 2,
            })
            .unwrap();
        let target = MonoMask::new(target_layout, &[0xff, 0xff]).unwrap();
        assert!(!nonzero_overlap(&target, &stamp, 0, 0));
        assert!(nonzero_overlap(&target, &stamp, -1, 0));
        assert!(!nonzero_overlap(&target, &stamp, -1, -1));
        let narrow_stamp = MonoStamp::new(source, 2, 2, 0, 0).unwrap();
        assert!(!nonzero_overlap(&target, &narrow_stamp, -1, 0));
    }

    #[test]
    fn signed_nonpositive_extents_are_empty_even_with_extreme_other_fields() {
        let image = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap();
        for (width, height) in [
            (0, 1),
            (1, 0),
            (-1, 1),
            (1, -1),
            (i32::MIN, i32::MAX),
            (i32::MAX, i32::MIN),
        ] {
            let stamp = MonoStamp::new(image, width, height, i32::MIN, i32::MAX).unwrap();
            assert!(!nonzero_overlap(&image, &stamp, i32::MAX, i32::MIN));
        }
    }

    #[test]
    fn wraps_native_coordinate_arithmetic_and_leaves_outside_queries_zero() {
        let source = MonoMask::new(MaskLayout::packed(2, 1).unwrap(), &[0b10]).unwrap();
        let target = MonoMask::new(MaskLayout::packed(2, 1).unwrap(), &[1]).unwrap();
        let stamp = MonoStamp::new(source, 2, 1, i32::MIN, i32::MIN).unwrap();
        // MAX - MIN wraps to -1; source x=1 then reaches target x=0.
        assert!(nonzero_overlap(&target, &stamp, i32::MAX, i32::MIN));
        let stamp = MonoStamp::new(source, 2, 1, 0, 0).unwrap();
        // MAX + 1 wraps to MIN, which the target getter clips out.
        assert!(!nonzero_overlap(&target, &stamp, i32::MAX, 0));
        let stamp = MonoStamp::new(source, 2, 1, 0, 0).unwrap();
        assert!(nonzero_overlap(&target, &stamp, -1, 0));
        assert!(!nonzero_overlap(&target, &stamp, 1, 0));
    }

    #[test]
    fn uses_logical_dimensions_and_ignores_aligned_padding_and_partial_byte_tail() {
        let layout = MaskLayout::aligned(9, 2).unwrap();
        let source = MonoMask::new(layout, &[0, 0xfe, 0xff, 0xff, 0, 1, 0xff, 0xff]).unwrap();
        let target = MonoMask::new(layout, &[0xff; 8]).unwrap();
        let first_row = MonoStamp::new(source, 9, 1, 0, 0).unwrap();
        assert!(!nonzero_overlap(&target, &first_row, 0, 0));
        let both_rows = MonoStamp::new(source, 9, 2, 0, 0).unwrap();
        assert!(nonzero_overlap(&target, &both_rows, 0, 0));
        let exclude_last_column = MonoStamp::new(source, 8, 2, 0, 0).unwrap();
        assert!(!nonzero_overlap(&target, &exclude_last_column, 0, 0));
    }

    #[test]
    fn rejects_positive_extents_outside_the_source_and_bounds_query_work() {
        let image = MonoMask::new(MaskLayout::packed(2, 2).unwrap(), &[0; 2]).unwrap();
        for (width, height) in [(3, 2), (2, 3), (i32::MAX, 1), (1, i32::MAX)] {
            assert_eq!(
                MonoStamp::new(image, width, height, 0, 0).unwrap_err(),
                StampError::ExtentOutsideImage
            );
        }
        let rows = [0; 129 * 1024];
        let image = MonoMask::new(MaskLayout::packed(1025, 1024).unwrap(), &rows).unwrap();
        assert!(MonoStamp::new(image, 1024, 1024, 0, 0).is_ok());
        assert_eq!(
            MonoStamp::new(image, 1025, 1024, 0, 0).unwrap_err(),
            StampError::TooManyPixels
        );
        assert_eq!(image.rows(), &rows);
    }
}
