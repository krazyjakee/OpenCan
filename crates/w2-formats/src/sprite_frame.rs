//! Checked borrowed packed SPR frame spans from original accessor `0x403020`.
//!
//! Numeric selection and mapped group decoding retain their separate contracts.
//! This composition validates image extents before requesting a decoded group.
//! Returned indices have no assigned RGB, alpha, orientation or world placement.

use std::fmt;

use crate::sprite_decode::{SpriteDecodeError, SpriteDecoder};
use crate::sprite_select::{SpriteSelectError, SpriteSelection, select_frame};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteFrameError {
    Selection(SpriteSelectError),
    Decode(SpriteDecodeError),
    NegativeGroupSelector(i32),
    GroupOutOfRange {
        group: usize,
        groups: u16,
    },
    NonPositiveDimensions {
        width: i32,
        height: i32,
    },
    SizeOverflow,
    FrameOutsideGroup {
        offset: usize,
        bytes: usize,
        group_bytes: usize,
    },
}

impl From<SpriteSelectError> for SpriteFrameError {
    fn from(error: SpriteSelectError) -> Self {
        Self::Selection(error)
    }
}

impl From<SpriteDecodeError> for SpriteFrameError {
    fn from(error: SpriteDecodeError) -> Self {
        Self::Decode(error)
    }
}

impl fmt::Display for SpriteFrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Selection(error) => fmt::Display::fmt(error, f),
            Self::Decode(error) => fmt::Display::fmt(error, f),
            _ => write!(f, "invalid or unsupported packed SPR frame: {self:?}"),
        }
    }
}

impl std::error::Error for SpriteFrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Selection(error) => Some(error),
            Self::Decode(error) => Some(error),
            _ => None,
        }
    }
}

/// Exact mapped frame bytes borrowed from a per-sprite decoded-group owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteFrameView<'owner> {
    /// Original numeric outputs, including signed center-relative offsets.
    pub selection: SpriteSelection,
    pub group_index: usize,
    /// Low 24 bits of the frame word, relative to the decoded group.
    pub decoded_offset: usize,
    /// Original supplied stride equals the validated positive width.
    pub stride: usize,
    /// Exactly width*height mapped indices; no group prefix or suffix is exposed.
    pub bytes: &'owner [u8],
}

/// Select and validate a packed frame before allocating or decoding its group.
///
/// The high-byte selector is signed, matching the original arithmetic shift.
/// Nonpositive dimensions and spans outside the declared decoded extent reject
/// before `group()` is called. Successful views borrow its cached mapped buffer,
/// so requesting another frame requires releasing this borrow first.
pub fn decode_frame<'owner>(
    decoder: &'owner mut SpriteDecoder<'_, '_, '_>,
    phase: u32,
) -> Result<SpriteFrameView<'owner>, SpriteFrameError> {
    let layout = decoder.layout();
    let selection = select_frame(layout, phase)?;
    let selector = (selection.frame.word as i32) >> 24;
    if selector < 0 {
        return Err(SpriteFrameError::NegativeGroupSelector(selector));
    }
    let group_index = selector as usize;
    let groups = layout.auxiliary_count();
    let record = layout
        .auxiliary_records()
        .as_chunks::<12>()
        .0
        .get(group_index)
        .ok_or(SpriteFrameError::GroupOutOfRange {
            group: group_index,
            groups,
        })?;
    if selection.width <= 0 || selection.height <= 0 {
        return Err(SpriteFrameError::NonPositiveDimensions {
            width: selection.width,
            height: selection.height,
        });
    }
    let stride = usize::try_from(selection.width).map_err(|_| SpriteFrameError::SizeOverflow)?;
    let height = usize::try_from(selection.height).map_err(|_| SpriteFrameError::SizeOverflow)?;
    let bytes = stride
        .checked_mul(height)
        .ok_or(SpriteFrameError::SizeOverflow)?;
    let decoded_offset = (selection.frame.word & 0x00ff_ffff) as usize;
    let end = decoded_offset
        .checked_add(bytes)
        .ok_or(SpriteFrameError::SizeOverflow)?;
    let declared = crate::le_u32(record, 8) as usize;
    if end > declared {
        return Err(SpriteFrameError::FrameOutsideGroup {
            offset: decoded_offset,
            bytes,
            group_bytes: declared,
        });
    }

    let group = decoder.group(group_index)?;
    let frame_bytes =
        group
            .bytes
            .get(decoded_offset..end)
            .ok_or(SpriteFrameError::FrameOutsideGroup {
                offset: decoded_offset,
                bytes,
                group_bytes: group.bytes.len(),
            })?;
    Ok(SpriteFrameView {
        selection,
        group_index,
        decoded_offset,
        stride,
        bytes: frame_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::CompactIndexRemap;
    use crate::sprite::{CompressionError, OBSERVED_SPRITE_MARKER, SpriteEnvelope};
    use crate::sprite_layout::{SpriteFrameRecord, SpriteLayout};
    use crate::test_fixtures::{Spr, frame};

    const SLOTS: [u8; 80] = [17; 80];

    fn fixture(
        flags: u16,
        auxiliary: &[[u32; 3]],
        frames: &[SpriteFrameRecord],
        blob: &[u8],
    ) -> Vec<u8> {
        Spr::new(b"FrameCases", OBSERVED_SPRITE_MARKER, &[0; 240])
            .auxiliary(auxiliary)
            .frames(0, [flags, 61, 59], frames)
            .finish(blob)
    }

    fn layout(bytes: &[u8]) -> SpriteLayout<'_> {
        SpriteLayout::parse(&SpriteEnvelope::parse(bytes).unwrap()).unwrap()
    }

    #[test]
    fn returns_exact_borrowed_subspan_with_original_selection_outputs() {
        let frames = [frame(2, -7, -11, -5, -8)];
        let bytes = fixture(
            0,
            &[[0, 0, 9]],
            &frames,
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 0x80, 0],
        );
        let layout = layout(&bytes);
        let mut slots = SLOTS;
        for (index, slot) in slots.iter_mut().enumerate() {
            *slot = 255 - (index + 1) as u8;
        }
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        let group_pointer = decoder.group(0).unwrap().bytes.as_ptr();
        let view = decode_frame(&mut decoder, 0).unwrap();
        assert_eq!(view.selection, select_frame(&layout, 0).unwrap());
        assert_eq!(
            (view.group_index, view.decoded_offset, view.stride),
            (0, 2, 2)
        );
        assert_eq!(view.bytes, &[253, 252, 251, 250, 249, 248]);
        assert_eq!(view.bytes.as_ptr(), group_pointer.wrapping_add(2));
        assert_eq!((view.selection.offset_x, view.selection.offset_y), (37, 40));
        assert_eq!(view.selection.extra_outputs, [0, 0]);
    }

    #[test]
    fn phase_routes_distinct_groups_and_reuses_buffers_without_remapping() {
        let frames = [frame(0, 0, 0, 2, 1), frame(0x0100_0001, 0, 0, 2, 1)];
        let bytes = fixture(
            0,
            &[[0, 0, 3], [5, 0, 3]],
            &frames,
            &[1, 1, 1, 0x80, 0, 2, 2, 2, 0x80, 0],
        );
        let layout = layout(&bytes);
        let mut slots = SLOTS;
        slots[0] = 2;
        slots[1] = 3;
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        let first_pointer = {
            let first = decode_frame(&mut decoder, 0).unwrap();
            assert_eq!(first.selection.index, 0);
            assert_eq!(first.bytes, &[2, 2]);
            first.bytes.as_ptr()
        };
        let second = decode_frame(&mut decoder, 0xffff).unwrap();
        assert_eq!(
            (
                second.selection.index,
                second.group_index,
                second.decoded_offset
            ),
            (1, 1, 1)
        );
        assert_eq!(second.bytes, &[3, 3]);
        let repeated = decode_frame(&mut decoder, 0).unwrap();
        assert_eq!(repeated.bytes, &[2, 2]);
        assert_eq!(repeated.bytes.as_ptr(), first_pointer);
    }

    #[test]
    fn rejects_every_negative_high_byte_before_requesting_decode() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        for high in 0x80_u32..=0xff {
            let bytes = fixture(0, &[[0, 0, 1]], &[frame(high << 24, 0, 0, 1, 1)], &[0x88]);
            let layout = layout(&bytes);
            let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
            assert_eq!(
                decode_frame(&mut decoder, 0),
                Err(SpriteFrameError::NegativeGroupSelector((high as i32) - 256))
            );
        }
    }

    #[test]
    fn rejects_unavailable_groups_before_requesting_decode() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        for group in [1_u32, 127] {
            let bytes = fixture(0, &[[0, 0, 1]], &[frame(group << 24, 0, 0, 1, 1)], &[0x88]);
            let layout = layout(&bytes);
            let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
            assert_eq!(
                decode_frame(&mut decoder, 0),
                Err(SpriteFrameError::GroupOutOfRange {
                    group: group as usize,
                    groups: 1
                })
            );
        }
        let bytes = fixture(0, &[], &[frame(0, 0, 0, 1, 1)], &[]);
        let layout = layout(&bytes);
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        assert_eq!(
            decode_frame(&mut decoder, 0),
            Err(SpriteFrameError::GroupOutOfRange {
                group: 0,
                groups: 0
            })
        );
    }

    #[test]
    fn rejects_zero_and_reversed_dimensions_before_requesting_decode() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        for (right, bottom) in [(0, 1), (1, 0), (-1, 1), (1, -1), (-1, -1)] {
            let bytes = fixture(0, &[[0, 0, 1]], &[frame(0, 0, 0, right, bottom)], &[0x88]);
            let layout = layout(&bytes);
            let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
            assert_eq!(
                decode_frame(&mut decoder, 0),
                Err(SpriteFrameError::NonPositiveDimensions {
                    width: i32::from(right),
                    height: i32::from(bottom),
                })
            );
        }
    }

    #[test]
    fn checks_offset_plus_area_against_declared_group_before_decode() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        for (offset, width, height) in [(4_u32, 1, 1), (3, 2, 1), (0x00ff_ffff, 1, 1), (0, 3, 2)] {
            let bytes = fixture(
                0,
                &[[0, 0, 4]],
                &[frame(offset, 0, 0, width, height)],
                &[0x88],
            );
            let layout = layout(&bytes);
            let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
            assert_eq!(
                decode_frame(&mut decoder, 0),
                Err(SpriteFrameError::FrameOutsideGroup {
                    offset: offset as usize,
                    bytes: width as usize * height as usize,
                    group_bytes: 4,
                })
            );
        }
    }

    #[test]
    fn handles_maximum_coordinate_area_without_allocating_pixels() {
        let bytes = fixture(
            0,
            &[[0, 0, 1]],
            &[frame(0x00ff_ffff, i16::MIN, i16::MIN, i16::MAX, i16::MAX)],
            &[0x88],
        );
        let layout = layout(&bytes);
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&SLOTS).unwrap()).unwrap();
        let result = decode_frame(&mut decoder, 0);
        if usize::BITS >= 64 {
            assert_eq!(
                result,
                Err(SpriteFrameError::FrameOutsideGroup {
                    offset: 0x00ff_ffff,
                    bytes: 65535_usize * 65535,
                    group_bytes: 1,
                })
            );
        } else {
            assert_eq!(result, Err(SpriteFrameError::SizeOverflow));
        }
    }

    #[test]
    fn allows_exact_end_but_positive_frames_cannot_use_empty_groups() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        let bytes = fixture(
            0,
            &[[0, 0, 4]],
            &[frame(2, 0, 0, 2, 1)],
            &[1, 2, 3, 4, 0x80, 0],
        );
        let layout = layout(&bytes);
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        assert_eq!(decode_frame(&mut decoder, 0).unwrap().bytes, &[17, 17]);
        let empty = fixture(0, &[[0, 0, 0]], &[frame(0, 0, 0, 1, 1)], &[0x80, 0]);
        let empty_layout = self::layout(&empty);
        let mut empty_decoder = SpriteDecoder::new(&empty_layout, remap).unwrap();
        assert_eq!(
            decode_frame(&mut empty_decoder, 0),
            Err(SpriteFrameError::FrameOutsideGroup {
                offset: 0,
                bytes: 1,
                group_bytes: 0
            })
        );
    }

    #[test]
    fn valid_metadata_propagates_group_failures_and_preserves_other_cached_frames() {
        let frames = [frame(0, 0, 0, 1, 1), frame(0x0100_0000, 0, 0, 1, 1)];
        let bytes = fixture(0, &[[0, 0, 1], [3, 0, 1]], &frames, &[1, 0x80, 0, 0x88]);
        let layout = layout(&bytes);
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&SLOTS).unwrap()).unwrap();
        let pointer = decode_frame(&mut decoder, 0).unwrap().bytes.as_ptr();
        assert_eq!(
            decode_frame(&mut decoder, 0xffff),
            Err(SpriteFrameError::Decode(SpriteDecodeError::Compression(
                CompressionError::TruncatedCommand(1)
            )))
        );
        assert_eq!(
            decode_frame(&mut decoder, 0).unwrap().bytes.as_ptr(),
            pointer
        );
    }

    #[test]
    fn preserves_stored_zero_and_reports_profile_index_errors() {
        let remap = CompactIndexRemap::new(&SLOTS).unwrap();
        let bytes = fixture(0, &[[0, 0, 2]], &[frame(0, 0, 0, 2, 1)], &[0, 80, 0x80, 0]);
        let layout = layout(&bytes);
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        assert_eq!(decode_frame(&mut decoder, 0).unwrap().bytes, &[0, 17]);
        let invalid = fixture(0, &[[0, 0, 1]], &[frame(0, 0, 0, 1, 1)], &[81, 0x80, 0]);
        let invalid_layout = self::layout(&invalid);
        let mut invalid_decoder = SpriteDecoder::new(&invalid_layout, remap).unwrap();
        assert_eq!(
            decode_frame(&mut invalid_decoder, 0),
            Err(SpriteFrameError::Decode(
                SpriteDecodeError::StoredIndexOutsideProfile {
                    offset: 0,
                    index: 81,
                    maximum: 80,
                }
            ))
        );
    }

    #[test]
    fn numeric_selection_failure_precedes_any_group_decode() {
        let bytes = fixture(0, &[[0, 0, 1]], &[], &[0x88]);
        let layout = layout(&bytes);
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&SLOTS).unwrap()).unwrap();
        assert_eq!(
            decode_frame(&mut decoder, 0),
            Err(SpriteFrameError::Selection(SpriteSelectError::NoFrames))
        );
    }
}
