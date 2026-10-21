//! Numeric SPR phase selection and frame outputs recovered from `0x403020`.
//!
//! Phase is a caller-supplied word, with no inferred clock or animation period.
//! This module returns original numeric rectangle/center outputs without reading
//! pixel buffers or assigning orientation, alpha or final world placement.

use crate::sprite_layout::{SpriteAggregate, SpriteFrameRecord, SpriteLayout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteSelectError {
    NoFrames,
    NegativeFrameIndex(i32),
    FrameIndexOutOfRange { index: i32, frame_count: u16 },
}

debug_error!(SpriteSelectError, "unsupported SPR phase selection");

/// Original numeric frame-accessor outputs, independent of pixel availability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteSelection {
    pub index: u16,
    pub frame: SpriteFrameRecord,
    /// Signed differences retain reversed or degenerate source rectangles.
    pub width: i32,
    pub height: i32,
    /// Returned center-base offsets; the drawing caller owns their placement.
    pub offset_x: i32,
    pub offset_y: i32,
    pub extra_outputs: [u32; 2],
}

/// Select a record using original low-word normalization and wrapping arithmetic.
///
/// Aggregate selection bit 0 chooses low-u16 wrap rather than signed clamp.
/// Bit 1 chooses reflected selection. Products retain only their low 32 bits,
/// followed by signed arithmetic shift; widening to unsigned math is different.
/// Invalid original index outcomes reject before reading a frame record.
/// Negative dimensions remain numeric outputs; a pixel-view caller must validate
/// dimensions and spans separately before accessing a decoded buffer.
pub fn select_frame(
    layout: &SpriteLayout<'_>,
    phase: u32,
) -> Result<SpriteSelection, SpriteSelectError> {
    let aggregate = layout.aggregate();
    let index = select_index(aggregate, phase)?;
    let frame =
        layout
            .frame(usize::from(index))
            .ok_or(SpriteSelectError::FrameIndexOutOfRange {
                index: i32::from(index),
                frame_count: aggregate.frame_count,
            })?;
    let (width, height) = frame.extent();
    Ok(SpriteSelection {
        index,
        frame,
        width,
        height,
        offset_x: i32::from(aggregate.fields[1] >> 1) - i32::from(frame.left),
        offset_y: i32::from(aggregate.fields[2] >> 1) - i32::from(frame.top),
        extra_outputs: [0; 2],
    })
}

/// Select the original numeric frame index from an owned aggregate header.
/// Presentation caches can reuse the same wrap/clamp/reflection contract.
pub fn select_index(aggregate: SpriteAggregate, phase: u32) -> Result<u16, SpriteSelectError> {
    let count = i32::from(aggregate.frame_count);
    if count == 0 {
        return Err(SpriteSelectError::NoFrames);
    }
    let normalized = if aggregate.fields[0] & 1 != 0 {
        phase & 0xffff
    } else {
        (phase as i32).clamp(0, 0xffff) as u32
    };
    let reflected = aggregate.fields[0] & 2 != 0;
    let twice_count = count.wrapping_mul(2);
    let multiplier = if reflected {
        twice_count.wrapping_sub(1)
    } else {
        count
    };
    let product = (multiplier as u32).wrapping_mul(normalized);
    let mut index = (product as i32) >> 16;
    if reflected && index >= count {
        index = twice_count.wrapping_sub(index).wrapping_sub(1);
    }
    if index < 0 {
        return Err(SpriteSelectError::NegativeFrameIndex(index));
    }
    if index >= count {
        return Err(SpriteSelectError::FrameIndexOutOfRange {
            index,
            frame_count: aggregate.frame_count,
        });
    }
    Ok(index as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::SpriteEnvelope;
    use crate::test_fixtures::{Spr, frame};

    fn aggregate(flags: u16, count: u16) -> SpriteAggregate {
        SpriteAggregate {
            word: 0x87654321,
            fields: [flags, 61, 59],
            frame_count: count,
        }
    }

    fn fixture(header: SpriteAggregate, frames: &[SpriteFrameRecord]) -> Vec<u8> {
        assert_eq!(usize::from(header.frame_count), frames.len());
        Spr::observed(b"Selection")
            .auxiliary(&[])
            .frames(header.word, header.fields, frames)
            .finish(&[])
    }

    #[test]
    fn public_selection_covers_all_four_modes_at_normalization_boundaries() {
        let records = [
            frame(10, 1, 2, 3, 4),
            frame(20, 1, 2, 3, 4),
            frame(30, 1, 2, 3, 4),
            frame(40, 1, 2, 3, 4),
        ];
        let cases = [
            (0_u32, [0, 0, 0, 0]),
            (1, [0, 0, 0, 0]),
            (0x4000, [1, 1, 1, 1]),
            (0x8000, [2, 2, 3, 3]),
            (0xc000, [3, 3, 2, 2]),
            (0xffff, [3, 3, 1, 1]),
            (0x10000, [3, 0, 1, 0]),
            (0x10001, [3, 0, 1, 0]),
            (0x7fffffff, [3, 3, 1, 1]),
            (0x80000000, [0, 0, 0, 0]),
            (u32::MAX, [0, 3, 0, 1]),
        ];
        for flags in 0_u16..4 {
            let bytes = fixture(aggregate(flags, 4), &records);
            let envelope = SpriteEnvelope::parse(&bytes).unwrap();
            let layout = SpriteLayout::parse(&envelope).unwrap();
            for (phase, expected) in cases {
                let selected = select_frame(&layout, phase).unwrap();
                assert_eq!(
                    selected.index,
                    expected[usize::from(flags)],
                    "flags={flags}, phase={phase:08x}"
                );
                assert_eq!(selected.frame, records[usize::from(selected.index)]);
                assert_eq!(selected.extra_outputs, [0, 0]);
            }
        }
    }

    #[test]
    fn reflected_selection_preserves_exact_transition_and_last_phase_outputs() {
        let header = aggregate(2, 4);
        for (phase, expected) in [
            (9362, 0),
            (9363, 1),
            (18724, 1),
            (18725, 2),
            (28086, 2),
            (28087, 3),
            (37449, 3),
            (37450, 3),
            (46811, 3),
            (46812, 2),
            (56173, 2),
            (56174, 1),
            (65535, 1),
        ] {
            assert_eq!(select_index(header, phase), Ok(expected), "phase={phase}");
        }
    }

    #[test]
    fn wrapping_products_keep_valid_large_count_results_and_reject_negative_indices() {
        assert_eq!(select_index(aggregate(0, 32768), 65535), Ok(32767));
        assert_eq!(
            select_index(aggregate(0, 32769), 65535),
            Err(SpriteSelectError::NegativeFrameIndex(-32768))
        );
        assert_eq!(
            select_index(aggregate(0, u16::MAX), 65535),
            Err(SpriteSelectError::NegativeFrameIndex(-2))
        );
        assert_eq!(
            select_index(aggregate(2, 16385), 65535),
            Err(SpriteSelectError::NegativeFrameIndex(-32768))
        );
        assert_eq!(
            select_index(aggregate(2, u16::MAX), 65535),
            Err(SpriteSelectError::NegativeFrameIndex(-5))
        );
        // A wrap into a nonnegative product remains a valid original outcome.
        assert_eq!(select_index(aggregate(2, u16::MAX), 32769), Ok(0));
        assert_eq!(select_index(aggregate(3, u16::MAX), 0x18001), Ok(0));
    }

    #[test]
    fn unsigned_center_bases_and_signed_extreme_rectangles_return_full_i32_outputs() {
        let mut header = aggregate(0, 1);
        header.fields[1] = u16::MAX;
        header.fields[2] = 3;
        let record = frame(u32::MAX, i16::MIN, i16::MAX, i16::MAX, i16::MIN);
        let bytes = fixture(header, &[record]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert_eq!(
            select_frame(&layout, 0),
            Ok(SpriteSelection {
                index: 0,
                frame: record,
                width: 65535,
                height: -65535,
                offset_x: 65535,
                offset_y: -32766,
                extra_outputs: [0, 0],
            })
        );
    }

    #[test]
    fn odd_center_bases_and_degenerate_rectangles_remain_original_numeric_values() {
        let records = [frame(0x80123456, 18, -3, 38, 47), frame(7, -4, 6, -4, 6)];
        let bytes = fixture(aggregate(0, 2), &records);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        let first = select_frame(&layout, 0).unwrap();
        assert_eq!((first.width, first.height), (20, 50));
        assert_eq!((first.offset_x, first.offset_y), (12, 32));
        assert_eq!(first.frame.word, 0x80123456);
        let second = select_frame(&layout, 65535).unwrap();
        assert_eq!((second.width, second.height), (0, 0));
        assert_eq!((second.offset_x, second.offset_y), (34, 23));
        assert_eq!(second.frame, records[1]);
    }

    #[test]
    fn zero_frame_count_rejects_before_any_record_read_for_all_modes_and_phases() {
        for flags in 0_u16..4 {
            let bytes = fixture(aggregate(flags, 0), &[]);
            let envelope = SpriteEnvelope::parse(&bytes).unwrap();
            let layout = SpriteLayout::parse(&envelope).unwrap();
            for phase in [0, 65535, 65536, 0x80000000, u32::MAX] {
                assert_eq!(
                    select_frame(&layout, phase),
                    Err(SpriteSelectError::NoFrames)
                );
            }
        }
    }

    #[test]
    fn unconsumed_selection_bits_do_not_change_captured_low_bit_behavior() {
        for flags in 0_u16..4 {
            for phase in [0, 9363, 32768, 65535, 65536, u32::MAX] {
                assert_eq!(
                    select_index(aggregate(flags | 0xfffc, 4), phase),
                    select_index(aggregate(flags, 4), phase)
                );
            }
        }
    }
}
