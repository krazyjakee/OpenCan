//! Bounded mono drawing leaf verified against original procedure `0x43e990`.
//!
//! Integer square roots reproduce the captured symmetric-write construction
//! under the recovered x87 truncation profile. Synthetic pixel comparisons
//! cover the generated-bank radii and six numeric environments. This module
//! assigns no crater, weapon, damage or universal terrain-solidity semantics.

use core::fmt;

use crate::terrain::MonoMaskMut;

/// Defensive work bound. The original drawing procedure does not enforce it.
pub const MAX_RADIUS: i32 = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RasterError {
    RadiusTooLarge,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("mono drawing radius exceeds the supported work limit")
    }
}

impl core::error::Error for RasterError {}

/// Draw the supported symmetric mono shape, setting for nonzero and clearing for zero.
///
/// Nonpositive signed radii succeed without writes. Reject radii above
/// `MAX_RADIUS` before any mutation. Setter clipping, padding preservation and
/// 32-bit wrapping center offsets follow the captured original leaves.
/// The original returns 1 even when no pixels are written; this safe API reports
/// successful completion with `Ok(())` instead.
pub fn draw_mono_disc(
    image: &mut MonoMaskMut<'_>,
    center_x: i32,
    center_y: i32,
    radius: i32,
    value: i32,
) -> Result<(), RasterError> {
    if radius > MAX_RADIUS {
        return Err(RasterError::RadiusTooLarge);
    }
    if radius <= 0 {
        return Ok(());
    }
    let radius_unsigned = radius as u32;
    let radius_term = radius_unsigned * radius_unsigned + radius_unsigned;
    for row in 0..radius {
        let row_unsigned = row as u32;
        // (radius + 0.5)^2 - (row + 0.5)^2 has exactly cancelling
        // quarter terms. The bounded integer radicand never overflows.
        let radicand = radius_term - row_unsigned * row_unsigned - row_unsigned;
        let horizontal_limit = integer_sqrt(radicand) as i32;
        let above = center_y.wrapping_sub(row);
        let below = center_y.wrapping_add(row);
        for column in 0..horizontal_limit {
            let left = center_x.wrapping_sub(column);
            let right = center_x.wrapping_add(column);
            image.set(left, above, value);
            image.set(right, above, value);
            image.set(left, below, value);
            image.set(right, below, value);
        }
    }
    Ok(())
}

/// Exact floor square root for any u32, with a fixed finite search interval.
fn integer_sqrt(value: u32) -> u32 {
    let mut low = 0_u32;
    let mut high = 65_536_u32;
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        let square = u64::from(middle) * u64::from(middle);
        if square <= u64::from(value) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{ClipRect, MaskLayout};

    #[test]
    fn small_radii_have_explicit_row_spans_and_exclude_outer_radius_edges() {
        // Maximum included |x-center| for successive |y-center| rows.
        // These explicit masks distinguish the strict column limit from an
        // inclusive Euclidean-radius fill, particularly radius 1 and 6.
        let row_spans: [&[i32]; 6] = [
            &[0],
            &[1, 1],
            &[2, 2, 1],
            &[3, 3, 2, 1],
            &[4, 4, 3, 3, 2],
            &[5, 5, 5, 4, 3, 2],
        ];
        let layout = MaskLayout::packed(15, 15).unwrap();
        for (index, spans) in row_spans.iter().enumerate() {
            let radius = index as i32 + 1;
            let mut rows = [0; 30];
            let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
            draw_mono_disc(&mut mask, 7, 7, radius, 1).unwrap();
            for y in 0_i32..15 {
                for x in 0_i32..15 {
                    let dy = (y - 7).unsigned_abs() as usize;
                    let expected = spans.get(dy).is_some_and(|span| (x - 7).abs() <= *span);
                    assert_eq!(mask.get(x, y), u8::from(expected), "r={radius}, ({x},{y})");
                }
            }
            assert_eq!(mask.get(7 + radius, 7), 0);
            assert_eq!(mask.get(7, 7 + radius), 0);
        }
    }

    #[test]
    fn every_nonzero_value_sets_and_zero_clears_only_the_shape() {
        let layout = MaskLayout::aligned(13, 13).unwrap();
        for value in [1, -1, i32::MIN, i32::MAX] {
            let mut rows = [0; 52];
            let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
            draw_mono_disc(&mut mask, 6, 6, 2, value).unwrap();
            for y in 0..13 {
                for x in 0..13 {
                    let expected = (5..=7).contains(&x) && (5..=7).contains(&y);
                    assert_eq!(mask.get(x, y), u8::from(expected));
                }
            }
        }
        let mut rows = [0xff; 52];
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        draw_mono_disc(&mut mask, 6, 6, 2, 0).unwrap();
        for y in 0..13 {
            for x in 0..13 {
                let cleared = (5..=7).contains(&x) && (5..=7).contains(&y);
                assert_eq!(mask.get(x, y), u8::from(!cleared));
            }
        }
        let rows = mask.into_rows();
        for row in rows.as_chunks::<4>().0 {
            assert_eq!(row[1] & 0xe0, 0xe0);
            assert_eq!(&row[2..], &[0xff, 0xff]);
        }
    }

    #[test]
    fn retains_signed_half_open_clip_and_absolute_storage_coordinates() {
        let layout = MaskLayout::packed(5, 5)
            .unwrap()
            .with_clip(ClipRect {
                left: 1,
                top: 1,
                right: 4,
                bottom: 4,
            })
            .unwrap();
        let mut rows = [0xff; 5];
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        draw_mono_disc(&mut mask, 2, 2, 3, 0).unwrap();
        // The radius-3 shape covers the whole 3x3 clip. All neighboring storage
        // bits, including both excluded boundary rows, remain set.
        assert_eq!(mask.into_rows(), &[0xff, 0xf1, 0xf1, 0xf1, 0xff]);
    }

    #[test]
    fn off_image_centers_clip_each_write_and_extreme_centers_wrap_without_panicking() {
        let layout = MaskLayout::packed(3, 3).unwrap();
        let mut rows = [0; 3];
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        draw_mono_disc(&mut mask, -1, -1, 2, 1).unwrap();
        assert_eq!(mask.into_rows(), &[1, 0, 0]);
        let mut rows = [0xa5; 3];
        let before = rows;
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        for (x, y) in [(i32::MIN, 0), (i32::MAX, 0), (0, i32::MIN), (0, i32::MAX)] {
            draw_mono_disc(&mut mask, x, y, 6, 0).unwrap();
        }
        assert_eq!(mask.into_rows(), &before);
    }

    #[test]
    fn nonpositive_radii_succeed_without_mutation() {
        let layout = MaskLayout::packed(9, 2).unwrap();
        let mut rows = [0x55, 0xaa, 0x33, 0xcc];
        let before = rows;
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        for radius in [0, -1, i32::MIN] {
            assert_eq!(draw_mono_disc(&mut mask, 0, 0, radius, 0), Ok(()));
        }
        assert_eq!(mask.into_rows(), &before);
    }

    #[test]
    fn excessive_radius_is_rejected_before_any_mutation() {
        let layout = MaskLayout::packed(9, 2).unwrap();
        let mut rows = [0x55, 0xaa, 0x33, 0xcc];
        let before = rows;
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        for radius in [MAX_RADIUS + 1, i32::MAX] {
            assert_eq!(
                draw_mono_disc(&mut mask, 0, 0, radius, 0),
                Err(RasterError::RadiusTooLarge)
            );
        }
        assert_eq!(mask.into_rows(), &before);
    }

    #[test]
    fn integer_square_root_bounds_adjacent_squares_and_full_u32_range() {
        for value in [0, 1, 2, 3, 4, 8, 9, 10, 35, 36, 37, 1_049_600, u32::MAX] {
            let root = u64::from(integer_sqrt(value));
            assert!(root * root <= u64::from(value));
            assert!((root + 1) * (root + 1) > u64::from(value));
        }
    }
}
