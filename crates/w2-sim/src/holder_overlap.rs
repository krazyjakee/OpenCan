//! Complete-word overlap from original helper 0x45d380.
//!
//! The caller supplies the selected shifted holder bank. This function reads
//! physical little-endian dwords, including bits outside logical width in the
//! final intersecting word. It does not supply a pixel-getter fallback or infer
//! terrain, actor types, registry filtering or movement response.

use core::fmt;

use crate::terrain::{ClipRect, MonoMask};

/// Defensive bound on intersecting dword comparisons before any row reads.
pub const MAX_OVERLAP_WORDS: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordOverlapImage {
    Target,
    ShiftedSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordOverlapError {
    UnalignedOffset(i32),
    NonFullClip {
        image: WordOverlapImage,
        clip: ClipRect,
    },
    UnalignedStride {
        image: WordOverlapImage,
        stride: usize,
    },
    TooManyWords {
        words: usize,
        maximum: usize,
    },
}

impl fmt::Display for WordOverlapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnalignedOffset(dx) => write!(f, "Holder offset {dx} is not aligned to 32 bits"),
            Self::NonFullClip { image, .. } => {
                write!(f, "{image:?} holder overlap requires a full image clip")
            }
            Self::UnalignedStride { image, stride } => write!(
                f,
                "{image:?} row stride {stride} does not contain complete dwords"
            ),
            Self::TooManyWords { words, maximum } => write!(
                f,
                "Holder overlap needs {words} word comparisons; maximum is {maximum}"
            ),
        }
    }
}

impl core::error::Error for WordOverlapError {}

/// Test physical words in a signed translated logical rectangle intersection.
///
/// `dx` must already be aligned to 32 pixels: the holder caller selects bank
/// `whole_x & 31` separately and supplies `whole_x & !31`. `dy` is unaligned.
/// Both images must have full clips and strides divisible by four. Their
/// validated positive-u16 dimensions and exact row storage then guarantee the
/// complete words spanning the intersection exist, including the final padding.
///
/// Rectangle edges use wrapping i32 addition and signed comparisons. A disjoint
/// intersection returns false. An intersecting right edge is rounded up to the
/// next 32-bit boundary without masking tail bits. Rows scan bottom to top,
/// words left to right, stopping at the first nonzero AND. Metadata and the
/// defensive work bound are checked before reading either image's rows.
pub fn overlap_words(
    target: MonoMask<'_>,
    shifted_source: MonoMask<'_>,
    dx: i32,
    dy: i32,
) -> Result<bool, WordOverlapError> {
    if dx & 31 != 0 {
        return Err(WordOverlapError::UnalignedOffset(dx));
    }
    validate(target, WordOverlapImage::Target)?;
    validate(shifted_source, WordOverlapImage::ShiftedSource)?;
    let target_layout = target.layout();
    let source_layout = shifted_source.layout();
    let source_right = dx.wrapping_add(i32::from(source_layout.width()));
    let source_bottom = dy.wrapping_add(i32::from(source_layout.height()));
    let target_right = i32::from(target_layout.width());
    let target_bottom = i32::from(target_layout.height());
    if target_right <= dx || source_right <= 0 || target_bottom <= dy || source_bottom <= 0 {
        return Ok(false);
    }
    let left = dx.max(0) & !31;
    let top = dy.max(0);
    let right = source_right.min(target_right).wrapping_add(31) & !31;
    let bottom = source_bottom.min(target_bottom);
    let words_per_row = ((right - left) >> 5) as usize;
    // Width <=65535 gives at most2048 words; height <=65535, so the product
    // fits usize on the supported 32/64-bit architectures before the work cap.
    let words = words_per_row * (bottom - top) as usize;
    if words > MAX_OVERLAP_WORDS {
        return Err(WordOverlapError::TooManyWords {
            words,
            maximum: MAX_OVERLAP_WORDS,
        });
    }
    let target_x = (left >> 3) as usize;
    let source_x = (left.wrapping_sub(dx) >> 3) as usize;
    for row in (top..bottom).rev() {
        let target_start = row as usize * target_layout.stride() + target_x;
        let source_row = row.wrapping_sub(dy) as usize;
        let source_start = source_row * source_layout.stride() + source_x;
        for word in 0..words_per_row {
            let offset = word * 4;
            if read_word(target.rows(), target_start + offset)
                & read_word(shifted_source.rows(), source_start + offset)
                != 0
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn validate(image: MonoMask<'_>, role: WordOverlapImage) -> Result<(), WordOverlapError> {
    let layout = image.layout();
    let clip = layout.clip();
    if clip
        != (ClipRect {
            left: 0,
            top: 0,
            right: i32::from(layout.width()),
            bottom: i32::from(layout.height()),
        })
    {
        return Err(WordOverlapError::NonFullClip { image: role, clip });
    }
    if !layout.stride().is_multiple_of(4) {
        return Err(WordOverlapError::UnalignedStride {
            image: role,
            stride: layout.stride(),
        });
    }
    Ok(())
}

fn read_word(rows: &[u8], start: usize) -> u32 {
    u32::from_le_bytes([
        rows[start],
        rows[start + 1],
        rows[start + 2],
        rows[start + 3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlap::{MonoStamp, nonzero_overlap};
    use crate::terrain::MaskLayout;

    #[test]
    fn ordinary_zero_padded_holders_match_the_normal_contact_kernel_at_all_32_bank_offsets() {
        //45d580 selects (left&31), then45d380 reads complete physical words.
        //Normal MatchContacts and PositionRegistry use nonzero_overlap instead.
        //Their footprint preparation writes logical pixels into zeroed storage
        //(resources::footprint/holder_ring); normal terrain is1920pixels wide,
        //with no partial word. Extra word bits cannot create another hit there.
        for source_width in [1_u16, 9, 32, 37] {
            let source_layout = MaskLayout::aligned(source_width, 3).unwrap();
            let mut source_rows = [0_u8; 128];
            for y in 0..3_usize {
                for x in 0..usize::from(source_width) {
                    if (x * 7 + y * 11) % 5 < 2 {
                        source_rows[y * source_layout.stride() + (x >> 3)] |= 1 << (x & 7);
                    }
                }
            }
            let source =
                MonoMask::new(source_layout, &source_rows[..source_layout.storage_bytes()])
                    .unwrap();
            let stamp = MonoStamp::new(source, i32::from(source_width), 3, 0, 0).unwrap();
            for target_width in [9_u16, 32, 37, 65] {
                let target_layout = MaskLayout::aligned(target_width, 7).unwrap();
                let mut target_rows = [0_u8; 128];
                for y in 0..7_usize {
                    for x in 0..usize::from(target_width) {
                        if (x * 13 + y * 17) % 11 < 3 {
                            target_rows[y * target_layout.stride() + (x >> 3)] |= 1 << (x & 7);
                        }
                    }
                }
                let target =
                    MonoMask::new(target_layout, &target_rows[..target_layout.storage_bytes()])
                        .unwrap();
                let mut hits = 0;
                let mut misses = 0;
                for shift in 0..32_u16 {
                    let bank_layout = MaskLayout::aligned(source_width + shift, 3).unwrap();
                    let mut bank_rows = [0_u8; 128];
                    for y in 0..3_usize {
                        for x in 0..usize::from(source_width) {
                            if source.get(x as i32, y as i32) != 0 {
                                let shifted = x + usize::from(shift);
                                bank_rows[y * bank_layout.stride() + (shifted >> 3)] |=
                                    1 << (shifted & 7);
                            }
                        }
                    }
                    let bank =
                        MonoMask::new(bank_layout, &bank_rows[..bank_layout.storage_bytes()])
                            .unwrap();
                    for aligned_x in [-96_i32, -64, -32, 0, 32, 64, 96, i32::MIN, i32::MAX & !31] {
                        let left = aligned_x.wrapping_add(i32::from(shift));
                        for top in [-4, -1, 0, 1, 5, 7, i32::MIN, i32::MAX] {
                            let physical = overlap_words(target, bank, aligned_x, top).unwrap();
                            let logical = nonzero_overlap(&target, &stamp, left, top);
                            assert_eq!(
                                physical, logical,
                                "source={source_width} target={target_width} bank={shift} at={left},{top}"
                            );
                            hits += usize::from(logical);
                            misses += usize::from(!logical);
                        }
                    }
                }
                assert!(hits > 0 && misses > 0);
                assert_eq!(source.rows(), &source_rows[..source_layout.storage_bytes()]);
                assert_eq!(target.rows(), &target_rows[..target_layout.storage_bytes()]);
            }
        }
    }

    #[test]
    fn arbitrary_nonzero_holder_padding_is_outside_the_normal_contact_replacement() {
        //A legacy raw image can carry bit9 outside its logical width9. The
        //original word kernel observes it; ordinary preparation clears it.
        //Keep this counterexample: do not claim arbitrary raw-holder parity
        //from the zero-padded production constructor profile above.
        let target = MonoMask::new(MaskLayout::aligned(9, 1).unwrap(), &[0, 2, 0, 0]).unwrap();
        let source = MonoMask::new(MaskLayout::aligned(1, 1).unwrap(), &[1, 0, 0, 0]).unwrap();
        let bank = MonoMask::new(MaskLayout::aligned(10, 1).unwrap(), &[0, 2, 0, 0]).unwrap();
        let stamp = MonoStamp::new(source, 1, 1, 0, 0).unwrap();
        assert_eq!(overlap_words(target, bank, 0, 0), Ok(true));
        assert!(!nonzero_overlap(&target, &stamp, 9, 0));
    }

    #[test]
    fn reads_logical_tail_padding_as_part_of_the_intersecting_dword() {
        let layout = MaskLayout::aligned(9, 1).unwrap();
        let rows = [0, 0, 0, 0x80];
        let target = MonoMask::new(layout, &rows).unwrap();
        let source = MonoMask::new(layout, &rows).unwrap();
        assert!((0..9).all(|x| target.get(x, 0) == 0 && source.get(x, 0) == 0));
        assert_eq!(overlap_words(target, source, 0, 0), Ok(true));
        assert_eq!(rows, [0, 0, 0, 0x80]);
    }

    #[test]
    fn ignores_extra_stride_words_beyond_the_rounded_logical_intersection() {
        let layout = MaskLayout::new(9, 1, 8).unwrap();
        let rows = [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        let image = MonoMask::new(layout, &rows).unwrap();
        assert_eq!(overlap_words(image, image, 0, 0), Ok(false));
    }

    #[test]
    fn aligns_source_and_target_words_for_positive_and_negative_translation() {
        let target_rows = [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        let source_rows = [0, 0, 0, 0, 1, 0, 0, 0];
        let target = MonoMask::new(MaskLayout::aligned(96, 1).unwrap(), &target_rows).unwrap();
        let source = MonoMask::new(MaskLayout::aligned(33, 1).unwrap(), &source_rows).unwrap();
        assert_eq!(overlap_words(target, source, 32, 0), Ok(true));
        assert_eq!(overlap_words(target, source, 0, 0), Ok(false));
        let target_rows = [1, 0, 0, 0];
        let target = MonoMask::new(MaskLayout::aligned(1, 1).unwrap(), &target_rows).unwrap();
        assert_eq!(overlap_words(target, source, -32, 0), Ok(true));
        assert_eq!(overlap_words(target, source, 32, 0), Ok(false));
    }

    #[test]
    fn clipping_still_reads_full_words_outside_the_logical_intersection_bits() {
        let target_rows = [0, 0, 0, 0x80];
        let source_rows = [0, 0, 0, 0, 0, 0, 0, 0x80];
        let target = MonoMask::new(MaskLayout::aligned(32, 1).unwrap(), &target_rows).unwrap();
        let source = MonoMask::new(MaskLayout::aligned(33, 1).unwrap(), &source_rows).unwrap();
        // Logical intersection is only[0,1), but its entire dword is ANDed.
        assert_eq!(overlap_words(target, source, -32, 0), Ok(true));
    }

    #[test]
    fn scans_intersecting_bottom_rows_with_the_correct_vertical_source_origin() {
        let target_rows = [0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0];
        let source_rows = [1, 0, 0, 0, 2, 0, 0, 0];
        let target = MonoMask::new(MaskLayout::aligned(32, 3).unwrap(), &target_rows).unwrap();
        let source = MonoMask::new(MaskLayout::aligned(32, 2).unwrap(), &source_rows).unwrap();
        assert_eq!(overlap_words(target, source, 0, 0), Ok(true));
        assert_eq!(overlap_words(target, source, 0, 1), Ok(false));
        assert_eq!(overlap_words(target, source, 0, 2), Ok(true));
        assert_eq!(overlap_words(target, source, 0, -1), Ok(false));
        assert_eq!(overlap_words(target, source, 0, -2), Ok(false));
        assert_eq!(overlap_words(target, source, 0, 3), Ok(false));
        assert_eq!(target.rows(), target_rows);
        assert_eq!(source.rows(), source_rows);
    }

    #[test]
    fn rejects_unaligned_offsets_strides_and_nonfull_clips_before_scanning() {
        let layout = MaskLayout::aligned(9, 1).unwrap();
        let rows = [0xff; 4];
        let full = MonoMask::new(layout, &rows).unwrap();
        for dx in [-1, 1, 31, i32::MAX] {
            assert_eq!(
                overlap_words(full, full, dx, 0),
                Err(WordOverlapError::UnalignedOffset(dx))
            );
        }
        let packed_rows = [0xff; 2];
        let packed = MonoMask::new(MaskLayout::packed(9, 1).unwrap(), &packed_rows).unwrap();
        assert_eq!(
            overlap_words(packed, full, 0, 0),
            Err(WordOverlapError::UnalignedStride {
                image: WordOverlapImage::Target,
                stride: 2,
            })
        );
        assert_eq!(
            overlap_words(full, packed, 0, 0),
            Err(WordOverlapError::UnalignedStride {
                image: WordOverlapImage::ShiftedSource,
                stride: 2,
            })
        );
        let clip = ClipRect {
            left: 1,
            top: 0,
            right: 9,
            bottom: 1,
        };
        let clipped = MonoMask::new(layout.with_clip(clip).unwrap(), &rows).unwrap();
        assert_eq!(
            overlap_words(clipped, full, 0, 0),
            Err(WordOverlapError::NonFullClip {
                image: WordOverlapImage::Target,
                clip,
            })
        );
        assert_eq!(
            overlap_words(full, clipped, 0, 0),
            Err(WordOverlapError::NonFullClip {
                image: WordOverlapImage::ShiftedSource,
                clip,
            })
        );
    }

    #[test]
    fn wrapped_extreme_rectangle_edges_and_touching_edges_are_disjoint() {
        let rows = [0xff; 4];
        let image = MonoMask::new(MaskLayout::aligned(32, 1).unwrap(), &rows).unwrap();
        for (dx, dy) in [
            (i32::MIN, 0),
            (i32::MAX & !31, 0),
            (65536, 0),
            (-65536, 0),
            (0, i32::MIN),
            (0, i32::MAX),
            (32, 0),
            (-32, 0),
            (0, 1),
            (0, -1),
        ] {
            assert_eq!(overlap_words(image, image, dx, dy), Ok(false), "{dx},{dy}");
        }
    }

    #[test]
    fn work_budget_is_checked_before_even_an_immediate_overlap() {
        let width = 32768_u16;
        static ROWS: [u8; 4096 * 1025] = {
            let mut rows = [0; 4096 * 1025];
            rows[4096 * 1023] = 1;
            rows[4096 * 1024] = 1;
            rows
        };
        let rows = &ROWS;
        let at_limit = MonoMask::new(
            MaskLayout::aligned(width, 1024).unwrap(),
            &rows[..4096 * 1024],
        )
        .unwrap();
        assert_eq!(overlap_words(at_limit, at_limit, 0, 0), Ok(true));
        let too_large = MonoMask::new(MaskLayout::aligned(width, 1025).unwrap(), rows).unwrap();
        assert_eq!(
            overlap_words(too_large, too_large, 0, 0),
            Err(WordOverlapError::TooManyWords {
                words: 1024 * 1025,
                maximum: MAX_OVERLAP_WORDS,
            })
        );
        assert_eq!(overlap_words(too_large, too_large, 0, 1024), Ok(false));
        assert_eq!(rows[4096 * 1024], 1);
    }
}
