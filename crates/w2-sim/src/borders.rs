//! Pure mono border preparation from original terrain method 0x417cc0.
//!
//! Flags explicitly select left/right/top/bottom eight-pixel strips. Logical
//! bounds are reported separately from the validated image clip and dimensions.
//! Indexed colors, world responses and session-mode names are outside this API.

use crate::terrain::MonoMaskMut;

/// Original numeric logical bounds, which can be inverted on images below 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorderBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Set selected fixed-width strips using the existing clip-aware mono setter.
///
/// Flags are [left, right, top, bottom]. Geometry comes from the validated
/// storage layout. Strip coordinates and returned bounds are not clamped for
/// small images: the setter rejects out-of-clip pixels, while numeric bounds
/// retain 8 and width/height minus 8. No clip or padding is changed.
/// Each dimension is bounded by the layout's positive u16 profile, so even
/// all four edges require fewer than 2.1 million setter calls without allocation.
pub fn apply_borders(image: &mut MonoMaskMut<'_>, flags: [bool; 4]) -> BorderBounds {
    let layout = image.as_mask().layout();
    let width = i32::from(layout.width());
    let height = i32::from(layout.height());
    let mut bounds = BorderBounds {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    if flags[0] {
        for y in 0..height {
            for x in 0..8 {
                image.set(x, y, 1);
            }
        }
        bounds.left = 8;
    }
    if flags[1] {
        for y in 0..height {
            for x in width - 8..width {
                image.set(x, y, 1);
            }
        }
        bounds.right = width - 8;
    }
    if flags[2] {
        for y in 0..8 {
            for x in 0..width {
                image.set(x, y, 1);
            }
        }
        bounds.top = 8;
    }
    if flags[3] {
        for y in height - 8..height {
            for x in 0..width {
                image.set(x, y, 1);
            }
        }
        bounds.bottom = height - 8;
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{ClipRect, MaskLayout};

    #[test]
    fn all_sixteen_flag_combinations_change_only_the_selected_eight_pixel_edges() {
        let layout = MaskLayout::aligned(23, 19).unwrap();
        for bits in 0_u8..16 {
            let flags = [bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0];
            let mut rows = [0; 76];
            let mut image = MonoMaskMut::new(layout, &mut rows).unwrap();
            let bounds = apply_borders(&mut image, flags);
            assert_eq!(
                bounds,
                BorderBounds {
                    left: if flags[0] { 8 } else { 0 },
                    top: if flags[2] { 8 } else { 0 },
                    right: if flags[1] { 15 } else { 23 },
                    bottom: if flags[3] { 11 } else { 19 },
                }
            );
            for y in 0..19 {
                for x in 0..23 {
                    let selected = (flags[0] && x < 8)
                        || (flags[1] && x >= 15)
                        || (flags[2] && y < 8)
                        || (flags[3] && y >= 11);
                    assert_eq!(
                        image.get(x, y),
                        u8::from(selected),
                        "flags={bits} x={x} y={y}"
                    );
                }
            }
            assert_eq!(image.as_mask().layout(), layout);
            for row in image.into_rows().as_chunks::<4>().0 {
                assert_eq!(row[2] & 0x80, 0);
                assert_eq!(row[3], 0);
            }
        }
    }

    #[test]
    fn overlapping_corners_set_bits_without_expanding_the_selected_strips() {
        let layout = MaskLayout::packed(10, 10).unwrap();
        let mut rows = [0; 20];
        let mut image = MonoMaskMut::new(layout, &mut rows).unwrap();
        assert_eq!(
            apply_borders(&mut image, [true, false, true, false]),
            BorderBounds {
                left: 8,
                top: 8,
                right: 10,
                bottom: 10,
            }
        );
        assert_eq!(image.get(0, 0), 1);
        assert_eq!(image.get(7, 9), 1);
        assert_eq!(image.get(9, 7), 1);
        assert_eq!(image.get(8, 8), 0);
        assert_eq!(image.get(9, 9), 0);
        let count: u32 = image
            .as_mask()
            .rows()
            .iter()
            .map(|byte| byte.count_ones())
            .sum();
        assert_eq!(count, 96);
    }

    #[test]
    fn tiny_images_preserve_unclamped_numeric_bounds_and_clip_invalid_pixels() {
        let layout = MaskLayout::packed(3, 2).unwrap();
        let mut rows = [0; 2];
        let mut image = MonoMaskMut::new(layout, &mut rows).unwrap();
        assert_eq!(
            apply_borders(&mut image, [true; 4]),
            BorderBounds {
                left: 8,
                top: 8,
                right: -5,
                bottom: -6,
            }
        );
        assert_eq!(image.as_mask().layout(), layout);
        assert_eq!(image.into_rows(), &[7, 7]);
    }

    #[test]
    fn partial_bytes_and_padding_survive_custom_clip_without_rebasing() {
        let layout = MaskLayout::aligned(10, 3)
            .unwrap()
            .with_clip(ClipRect {
                left: 2,
                top: 1,
                right: 9,
                bottom: 3,
            })
            .unwrap();
        let mut rows = [
            0x55, 0xfc, 0xa5, 0x5a, 0x55, 0xfc, 0xa5, 0x5a, 0x55, 0xfc, 0xa5, 0x5a,
        ];
        let mut image = MonoMaskMut::new(layout, &mut rows).unwrap();
        assert_eq!(
            apply_borders(&mut image, [false, false, true, false]),
            BorderBounds {
                left: 0,
                top: 8,
                right: 10,
                bottom: 3,
            }
        );
        assert_eq!(image.as_mask().layout(), layout);
        assert_eq!(
            image.into_rows(),
            &[
                0x55, 0xfc, 0xa5, 0x5a, 0xfd, 0xfd, 0xa5, 0x5a, 0xfd, 0xfd, 0xa5, 0x5a
            ]
        );
    }

    #[test]
    fn no_selected_edges_preserve_every_initial_storage_byte() {
        let layout = MaskLayout::aligned(17, 6).unwrap();
        let mut rows = [0x69; 24];
        let mut image = MonoMaskMut::new(layout, &mut rows).unwrap();
        assert_eq!(
            apply_borders(&mut image, [false; 4]),
            BorderBounds {
                left: 0,
                top: 0,
                right: 17,
                bottom: 6,
            }
        );
        assert_eq!(image.into_rows(), &[0x69; 24]);
    }
}
