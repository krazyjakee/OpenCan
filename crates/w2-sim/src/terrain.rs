//! Bounded monochrome storage operations recovered from the original accessor.
//!
//! A bit's gameplay meaning and the authoritative terrain image are unresolved.
//! This module does not assign solidity, world coordinates or rasterize craters.

use core::fmt;

pub const MAX_MASK_BYTES: usize = 64 * 1024 * 1024;

/// Signed storage-coordinate rectangle with inclusive lower/exclusive upper bounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClipRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaskError {
    EmptyDimensions,
    ShortStride,
    SizeOverflow,
    TooLarge,
    InvalidClip,
    WrongStorageLength { expected: usize, actual: usize },
    WrongPackedStorageLength { expected: usize, actual: usize },
}

impl fmt::Display for MaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongStorageLength { expected, actual } => {
                write!(f, "mask storage has {actual} bytes; expected {expected}")
            }
            Self::WrongPackedStorageLength { expected, actual } => {
                write!(f, "packed source has {actual} bytes; expected {expected}")
            }
            _ => write!(f, "invalid monochrome storage: {self:?}"),
        }
    }
}

impl core::error::Error for MaskError {}

/// Validated storage geometry; callers explicitly choose packed or padded stride.
///
/// Dimensions use the loaded IMG's positive u16 profile. Clip bounds stay within
/// those dimensions, so negative input coordinates cannot access before the base.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MaskLayout {
    width: u16,
    height: u16,
    stride: usize,
    storage_bytes: usize,
    clip: ClipRect,
}

impl MaskLayout {
    /// Require a positive image, a sufficient stride and bounded complete rows.
    pub fn new(width: u16, height: u16, stride: usize) -> Result<Self, MaskError> {
        if width == 0 || height == 0 {
            return Err(MaskError::EmptyDimensions);
        }
        let packed_stride = usize::from(width).div_ceil(8);
        if stride < packed_stride {
            return Err(MaskError::ShortStride);
        }
        let storage_bytes = stride
            .checked_mul(usize::from(height))
            .ok_or(MaskError::SizeOverflow)?;
        if storage_bytes > MAX_MASK_BYTES {
            return Err(MaskError::TooLarge);
        }
        Ok(Self {
            width,
            height,
            stride,
            storage_bytes,
            clip: ClipRect {
                left: 0,
                top: 0,
                right: i32::from(width),
                bottom: i32::from(height),
            },
        })
    }

    pub fn packed(width: u16, height: u16) -> Result<Self, MaskError> {
        Self::new(width, height, usize::from(width).div_ceil(8))
    }

    pub fn aligned(width: u16, height: u16) -> Result<Self, MaskError> {
        let stride = usize::from(width).div_ceil(8).div_ceil(4) * 4;
        Self::new(width, height, stride)
    }

    /// Return a new layout only when the signed half-open clip is contained.
    /// Empty clipping rectangles are allowed and hide every bit they exclude.
    pub fn with_clip(mut self, clip: ClipRect) -> Result<Self, MaskError> {
        if clip.left < 0
            || clip.top < 0
            || clip.right < clip.left
            || clip.bottom < clip.top
            || clip.right > i32::from(self.width)
            || clip.bottom > i32::from(self.height)
        {
            return Err(MaskError::InvalidClip);
        }
        self.clip = clip;
        Ok(self)
    }

    pub const fn width(self) -> u16 {
        self.width
    }

    pub const fn height(self) -> u16 {
        self.height
    }

    pub const fn stride(self) -> usize {
        self.stride
    }

    pub const fn storage_bytes(self) -> usize {
        self.storage_bytes
    }

    pub const fn clip(self) -> ClipRect {
        self.clip
    }

    fn address(self, x: i32, y: i32) -> Option<(usize, u32)> {
        if x < self.clip.left || x >= self.clip.right || y < self.clip.top || y >= self.clip.bottom
        {
            return None;
        }
        let x = usize::try_from(x).ok()?;
        let y = usize::try_from(y).ok()?;
        let offset = y.checked_mul(self.stride)?.checked_add(x >> 3)?;
        if offset >= self.storage_bytes {
            return None;
        }
        Some((offset, (x & 7) as u32))
    }

    fn check_storage(self, actual: usize) -> Result<(), MaskError> {
        if actual != self.storage_bytes {
            return Err(MaskError::WrongStorageLength {
                expected: self.storage_bytes,
                actual,
            });
        }
        Ok(())
    }
}

/// Borrowed LSB-first rows. Getter returns zero outside the validated clip.
#[derive(Clone, Copy, Debug)]
pub struct MonoMask<'a> {
    layout: MaskLayout,
    rows: &'a [u8],
}

impl<'a> MonoMask<'a> {
    pub fn new(layout: MaskLayout, rows: &'a [u8]) -> Result<Self, MaskError> {
        layout.check_storage(rows.len())?;
        Ok(Self { layout, rows })
    }

    pub const fn layout(&self) -> MaskLayout {
        self.layout
    }

    pub const fn rows(&self) -> &'a [u8] {
        self.rows
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        let Some((offset, shift)) = self.layout.address(x, y) else {
            return 0;
        };
        self.rows.get(offset).map_or(0, |byte| (*byte >> shift) & 1)
    }
}

/// Mutable borrowed rows, preserving all neighboring bits and padding bytes.
#[derive(Debug)]
pub struct MonoMaskMut<'a> {
    layout: MaskLayout,
    rows: &'a mut [u8],
}

impl<'a> MonoMaskMut<'a> {
    pub fn new(layout: MaskLayout, rows: &'a mut [u8]) -> Result<Self, MaskError> {
        layout.check_storage(rows.len())?;
        Ok(Self { layout, rows })
    }

    /// Copy immutable packed rows into explicit caller-owned storage.
    ///
    /// Validate both complete extents before writing. Every stored source byte,
    /// including partial final-byte tail bits, is copied unchanged. Destination
    /// row padding is preserved. Import copies all rows independently of the
    /// view clip and assigns no collision meaning to the bits.
    pub fn import_packed_rows(
        layout: MaskLayout,
        source: &[u8],
        destination: &'a mut [u8],
    ) -> Result<Self, MaskError> {
        layout.check_storage(destination.len())?;
        let packed = MaskLayout::packed(layout.width, layout.height)?;
        if source.len() != packed.storage_bytes {
            return Err(MaskError::WrongPackedStorageLength {
                expected: packed.storage_bytes,
                actual: source.len(),
            });
        }
        for (input, output) in source
            .chunks_exact(packed.stride)
            .zip(destination.chunks_exact_mut(layout.stride))
        {
            output[..packed.stride].copy_from_slice(input);
        }
        Ok(Self {
            layout,
            rows: destination,
        })
    }

    pub fn as_mask(&self) -> MonoMask<'_> {
        MonoMask {
            layout: self.layout,
            rows: self.rows,
        }
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        self.as_mask().get(x, y)
    }

    /// Zero clears and any nonzero i32 sets, matching the original value test.
    /// Return true for an accepted coordinate, false for a clipped-out no-op.
    pub fn set(&mut self, x: i32, y: i32, value: i32) -> bool {
        let Some((offset, shift)) = self.layout.address(x, y) else {
            return false;
        };
        let Some(byte) = self.rows.get_mut(offset) else {
            return false;
        };
        let bit = 1_u8 << shift;
        if value == 0 {
            *byte &= !bit;
        } else {
            *byte |= bit;
        }
        true
    }

    pub fn into_rows(self) -> &'a mut [u8] {
        self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_import_preserves_partial_byte_tail_bits_and_destination_padding() {
        let layout = MaskLayout::aligned(10, 2).unwrap();
        let source = [0x81, 0xfe, 0x42, 0xfd];
        let mut destination = [0xa5; 8];
        let mask = MonoMaskMut::import_packed_rows(layout, &source, &mut destination).unwrap();
        assert_eq!(mask.get(0, 0), 1);
        assert_eq!(mask.get(9, 0), 1);
        assert_eq!(mask.get(8, 1), 1);
        assert_eq!(mask.get(9, 1), 0);
        assert_eq!(mask.get(10, 0), 0);
        assert_eq!(
            mask.into_rows(),
            &[0x81, 0xfe, 0xa5, 0xa5, 0x42, 0xfd, 0xa5, 0xa5]
        );
        assert_eq!(source, [0x81, 0xfe, 0x42, 0xfd]);
    }

    #[test]
    fn packed_import_rejects_all_source_or_destination_length_mismatches_before_writes() {
        let layout = MaskLayout::aligned(10, 2).unwrap();
        for source in [&[][..], &[1, 2, 3][..], &[1, 2, 3, 4, 5][..]] {
            let mut destination = [0x5a; 8];
            assert_eq!(
                MonoMaskMut::import_packed_rows(layout, source, &mut destination).unwrap_err(),
                MaskError::WrongPackedStorageLength {
                    expected: 4,
                    actual: source.len()
                }
            );
            assert_eq!(destination, [0x5a; 8]);
        }
        let mut destination = [0x5a; 9];
        assert_eq!(
            MonoMaskMut::import_packed_rows(layout, &[1, 2, 3, 4], &mut destination).unwrap_err(),
            MaskError::WrongStorageLength {
                expected: 8,
                actual: 9
            }
        );
        assert_eq!(destination, [0x5a; 9]);
        let mut short = [0x5a; 7];
        assert!(MonoMaskMut::import_packed_rows(layout, &[1, 2, 3, 4], &mut short).is_err());
        assert_eq!(short, [0x5a; 7]);
    }

    #[test]
    fn packed_import_copies_full_storage_even_when_the_view_clip_hides_pixels() {
        let layout = MaskLayout::packed(9, 2)
            .unwrap()
            .with_clip(ClipRect {
                left: 8,
                top: 1,
                right: 9,
                bottom: 2,
            })
            .unwrap();
        let source = [0xff, 0xff, 0xff, 0xff];
        let mut destination = [0; 4];
        let mask = MonoMaskMut::import_packed_rows(layout, &source, &mut destination).unwrap();
        assert_eq!(mask.get(0, 0), 0);
        assert_eq!(mask.get(8, 1), 1);
        assert_eq!(mask.into_rows(), &source);
    }

    #[test]
    fn imported_mutation_changes_owned_rows_and_leaves_immutable_source_unchanged() {
        let layout = MaskLayout::packed(8, 2).unwrap();
        let source = [0x01, 0x80];
        let mut destination = [0; 2];
        let mut mask = MonoMaskMut::import_packed_rows(layout, &source, &mut destination).unwrap();
        assert!(mask.set(0, 0, 0));
        assert!(mask.set(1, 1, -1));
        assert_eq!(mask.into_rows(), &[0, 0x82]);
        assert_eq!(source, [0x01, 0x80]);
    }

    #[test]
    fn reads_lsb_first_across_partial_bytes_and_separate_rows() {
        let layout = MaskLayout::packed(10, 2).unwrap();
        let rows = [0x81, 0xfe, 0x42, 0xfd];
        let mask = MonoMask::new(layout, &rows).unwrap();
        assert_eq!(mask.get(0, 0), 1);
        assert_eq!(mask.get(1, 0), 0);
        assert_eq!(mask.get(7, 0), 1);
        assert_eq!(mask.get(8, 0), 0);
        assert_eq!(mask.get(9, 0), 1);
        assert_eq!(mask.get(1, 1), 1);
        assert_eq!(mask.get(6, 1), 1);
        assert_eq!(mask.get(8, 1), 1);
        assert_eq!(mask.get(9, 1), 0);
        assert_eq!(mask.get(10, 0), 0);
    }

    #[test]
    fn signed_half_open_clip_hides_edges_without_rebasing_storage() {
        let layout = MaskLayout::packed(10, 3)
            .unwrap()
            .with_clip(ClipRect {
                left: 7,
                top: 1,
                right: 9,
                bottom: 2,
            })
            .unwrap();
        let rows = [0, 0, 0x80, 0x01, 0, 0];
        let mask = MonoMask::new(layout, &rows).unwrap();
        assert_eq!(mask.get(7, 1), 1);
        assert_eq!(mask.get(8, 1), 1);
        for (x, y) in [
            (6, 1),
            (9, 1),
            (7, 0),
            (7, 2),
            (-1, 1),
            (7, -1),
            (i32::MAX, 1),
            (i32::MIN, 1),
        ] {
            assert_eq!(mask.get(x, y), 0);
        }
    }

    #[test]
    fn nonzero_sets_zero_clears_and_other_bits_and_padding_survive() {
        let layout = MaskLayout::aligned(10, 2).unwrap();
        assert_eq!(layout.stride(), 4);
        let mut rows = [0x55, 0xfc, 0xa5, 0x5a, 0xaa, 0xfd, 0x33, 0xcc];
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        assert!(mask.set(1, 0, -1));
        assert!(mask.set(0, 0, 0));
        assert!(mask.set(9, 1, i32::MIN));
        assert!(mask.set(8, 1, 0));
        assert_eq!(mask.get(9, 1), 1);
        assert_eq!(
            mask.into_rows(),
            &[0x56, 0xfc, 0xa5, 0x5a, 0xaa, 0xfe, 0x33, 0xcc]
        );
    }

    #[test]
    fn clipped_updates_leave_the_entire_storage_unchanged() {
        let layout = MaskLayout::packed(9, 2)
            .unwrap()
            .with_clip(ClipRect {
                left: 1,
                top: 1,
                right: 8,
                bottom: 2,
            })
            .unwrap();
        let mut rows = [0x55, 0xaa, 0x33, 0xcc];
        let before = rows;
        let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
        for (x, y) in [
            (-1, 1),
            (0, 1),
            (8, 1),
            (1, 0),
            (1, 2),
            (i32::MAX, i32::MAX),
        ] {
            assert!(!mask.set(x, y, 123));
        }
        assert_eq!(mask.into_rows(), &before);
    }

    #[test]
    fn rejects_short_long_and_oversized_storage_profiles() {
        assert_eq!(MaskLayout::packed(0, 1), Err(MaskError::EmptyDimensions));
        assert_eq!(MaskLayout::new(9, 1, 1), Err(MaskError::ShortStride));
        assert_eq!(
            MaskLayout::new(1, 2, usize::MAX),
            Err(MaskError::SizeOverflow)
        );
        assert_eq!(
            MaskLayout::new(1, 1, MAX_MASK_BYTES + 1),
            Err(MaskError::TooLarge)
        );
        let layout = MaskLayout::packed(9, 2).unwrap();
        assert!(matches!(
            MonoMask::new(layout, &[0; 3]),
            Err(MaskError::WrongStorageLength {
                expected: 4,
                actual: 3
            })
        ));
        assert!(matches!(
            MonoMask::new(layout, &[0; 5]),
            Err(MaskError::WrongStorageLength {
                expected: 4,
                actual: 5
            })
        ));
        let mut short = [0xa5; 3];
        assert!(MonoMaskMut::new(layout, &mut short).is_err());
        assert_eq!(short, [0xa5; 3]);
    }

    #[test]
    fn clip_validation_rejects_negative_reversed_and_outside_bounds() {
        let layout = MaskLayout::packed(8, 2).unwrap();
        for clip in [
            ClipRect {
                left: -1,
                top: 0,
                right: 8,
                bottom: 2,
            },
            ClipRect {
                left: 0,
                top: -1,
                right: 8,
                bottom: 2,
            },
            ClipRect {
                left: 5,
                top: 0,
                right: 4,
                bottom: 2,
            },
            ClipRect {
                left: 0,
                top: 2,
                right: 8,
                bottom: 1,
            },
            ClipRect {
                left: 0,
                top: 0,
                right: 9,
                bottom: 2,
            },
            ClipRect {
                left: 0,
                top: 0,
                right: 8,
                bottom: 3,
            },
        ] {
            assert_eq!(layout.with_clip(clip), Err(MaskError::InvalidClip));
        }
        let empty = layout
            .with_clip(ClipRect {
                left: 4,
                top: 0,
                right: 4,
                bottom: 2,
            })
            .unwrap();
        let mut rows = [0xff; 2];
        let mut mask = MonoMaskMut::new(empty, &mut rows).unwrap();
        assert_eq!(mask.get(4, 0), 0);
        assert!(!mask.set(4, 0, 0));
        assert_eq!(mask.into_rows(), &[0xff; 2]);
    }
}
