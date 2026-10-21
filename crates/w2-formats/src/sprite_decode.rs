//! Bounded owned packed SPR groups from original accessor `0x403020`.
//!
//! Auxiliary records store a blob-relative source offset, a runtime cache word,
//! and the decoded byte count. File cache words must be zero; they never become
//! host pointers. Successful groups remain owned by this decoder until drop.
//! Literal palette mapping and already-mapped back-reference copies from
//! `0x401509` are equivalent to decoding raw indices and remapping each byte once.
//! No frame spans, origins, RGB colors, alpha or orientation are assigned here.

use std::fmt;

use crate::palette::{CompactIndexRemap, PaletteRemapError};
use crate::sprite::{CompressionError, MAX_DECODED_BYTES, MAX_SPRITE_BYTES, decode_team17_prefix};
use crate::sprite_layout::SpriteLayout;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteDecodeError {
    RecordTooLarge(usize),
    UnsupportedMarker(u16),
    SizeOverflow,
    TotalDecodedLimitExceeded(usize),
    UnsupportedCacheWord {
        group: usize,
        word: u32,
    },
    InvalidSourceOffset {
        group: usize,
        offset: usize,
        blob_bytes: usize,
    },
    MissingProfileMapping {
        index: u8,
    },
    GroupOutOfRange {
        index: usize,
        groups: usize,
    },
    StoredIndexOutsideProfile {
        offset: usize,
        index: u8,
        maximum: u8,
    },
    Compression(CompressionError),
    Palette(PaletteRemapError),
    AllocationFailed,
}

impl From<CompressionError> for SpriteDecodeError {
    fn from(error: CompressionError) -> Self {
        Self::Compression(error)
    }
}

impl From<PaletteRemapError> for SpriteDecodeError {
    fn from(error: PaletteRemapError) -> Self {
        Self::Palette(error)
    }
}

impl fmt::Display for SpriteDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AllocationFailed | Self::Compression(CompressionError::AllocationFailed) => {
                write!(
                    f,
                    "SPR decoder allocation failed; release other decoded resources and retry"
                )
            }
            _ => write!(f, "invalid or unsupported packed SPR group: {self:?}"),
        }
    }
}

impl std::error::Error for SpriteDecodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Compression(error) => Some(error),
            Self::Palette(error) => Some(error),
            _ => None,
        }
    }
}

/// Decode one terminated stream, mapping stored indices exactly once.
///
/// The caller establishes the expected output extent and supplies explicit global
/// slots. Stored zero stays zero, as in the SPR caller's remap table. This helper
/// does not constrain indices to the 80-entry SPR profile; `SpriteDecoder` does.
/// The codec bounds consumed source bytes and output allocation. An untouched
/// suffix may contain padding or another stream and is never scanned or copied.
pub fn decode_mapped_team17_prefix<'input>(
    input: &'input [u8],
    expected: usize,
    remap: CompactIndexRemap<'_>,
) -> Result<(Vec<u8>, &'input [u8]), SpriteDecodeError> {
    decode_prefix(input, expected, remap, None)
}

fn decode_prefix<'input>(
    input: &'input [u8],
    expected: usize,
    remap: CompactIndexRemap<'_>,
    maximum_index: Option<u8>,
) -> Result<(Vec<u8>, &'input [u8]), SpriteDecodeError> {
    let (mut bytes, suffix) = decode_team17_prefix(input, expected)?;
    if let Some(maximum) = maximum_index {
        for (offset, &index) in bytes.iter().enumerate() {
            if index > maximum {
                return Err(SpriteDecodeError::StoredIndexOutsideProfile {
                    offset,
                    index,
                    maximum,
                });
            }
        }
    }
    remap.remap_in_place(&mut bytes)?;
    Ok((bytes, suffix))
}

#[derive(Debug)]
struct OwnedGroup {
    bytes: Vec<u8>,
    consumed_bytes: usize,
}

#[derive(Debug)]
struct GroupState {
    compressed_offset: usize,
    expected: usize,
    decoded: Option<OwnedGroup>,
}

/// Borrowed mapped bytes whose allocation belongs to a `SpriteDecoder`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodedSpriteGroup<'a> {
    pub bytes: &'a [u8],
    /// Blob-relative start, rather than a record-relative or host address.
    pub compressed_offset: usize,
    /// Exact compressed prefix including the two-byte terminator.
    pub consumed_bytes: usize,
}

/// Per-sprite lazy ownership of packed groups; no shared eviction ring.
///
/// Construction validates every declaration before cache metadata allocation.
/// The record is at most 4 MiB and the sum of all declared decoded extents is at
/// most 16 MiB, including duplicate source starts. Input and remap stay borrowed.
/// Failed decoding does not populate a cache entry or modify other groups.
#[derive(Debug)]
pub struct SpriteDecoder<'layout, 'data, 'map> {
    layout: &'layout SpriteLayout<'data>,
    remap: CompactIndexRemap<'map>,
    groups: Vec<GroupState>,
}

impl<'layout, 'data, 'map> SpriteDecoder<'layout, 'data, 'map> {
    pub fn new(
        layout: &'layout SpriteLayout<'data>,
        remap: CompactIndexRemap<'map>,
    ) -> Result<Self, SpriteDecodeError> {
        if layout.profile().marker() & 0x4000 == 0 {
            return Err(SpriteDecodeError::UnsupportedMarker(
                layout.profile().marker(),
            ));
        }
        let record_bytes = layout
            .blob_offset()
            .checked_add(layout.blob().len())
            .ok_or(SpriteDecodeError::SizeOverflow)?;
        if record_bytes > MAX_SPRITE_BYTES {
            return Err(SpriteDecodeError::RecordTooLarge(record_bytes));
        }
        let mut total = 0_usize;
        for (group, record) in layout
            .auxiliary_records()
            .as_chunks::<12>()
            .0
            .iter()
            .enumerate()
        {
            let (offset, cache_word, expected) = auxiliary(record);
            if cache_word != 0 {
                return Err(SpriteDecodeError::UnsupportedCacheWord {
                    group,
                    word: cache_word,
                });
            }
            // Even empty output needs a terminator inside the owned blob.
            if offset >= layout.blob().len() {
                return Err(SpriteDecodeError::InvalidSourceOffset {
                    group,
                    offset,
                    blob_bytes: layout.blob().len(),
                });
            }
            total = total
                .checked_add(expected)
                .ok_or(SpriteDecodeError::SizeOverflow)?;
            if total > MAX_DECODED_BYTES {
                return Err(SpriteDecodeError::TotalDecodedLimitExceeded(total));
            }
        }
        let maximum = layout.palette_entry_count() as u8;
        if remap.mapped_index(maximum).is_none() {
            return Err(SpriteDecodeError::MissingProfileMapping { index: maximum });
        }
        let mut groups = Vec::new();
        groups
            .try_reserve_exact(usize::from(layout.auxiliary_count()))
            .map_err(|_| SpriteDecodeError::AllocationFailed)?;
        for record in layout.auxiliary_records().as_chunks::<12>().0 {
            let (compressed_offset, _, expected) = auxiliary(record);
            groups.push(GroupState {
                compressed_offset,
                expected,
                decoded: None,
            });
        }
        Ok(Self {
            layout,
            remap,
            groups,
        })
    }

    pub fn layout(&self) -> &'layout SpriteLayout<'data> {
        self.layout
    }

    /// Decode on first request and return a borrow of the owned mapped buffer.
    ///
    /// Source starts may overlap or repeat. Each prefix may consume the remaining
    /// blob, rather than being cut at another group's start. A frame consumer must
    /// separately check its signed selector and decoded span before indexing here.
    pub fn group(&mut self, index: usize) -> Result<DecodedSpriteGroup<'_>, SpriteDecodeError> {
        let groups = self.groups.len();
        let group = self
            .groups
            .get_mut(index)
            .ok_or(SpriteDecodeError::GroupOutOfRange { index, groups })?;
        if group.decoded.is_none() {
            let input = &self.layout.blob()[group.compressed_offset..];
            let (bytes, suffix) = decode_prefix(
                input,
                group.expected,
                self.remap,
                Some(self.layout.palette_entry_count() as u8),
            )?;
            group.decoded = Some(OwnedGroup {
                bytes,
                consumed_bytes: input.len() - suffix.len(),
            });
        }
        let decoded = group
            .decoded
            .as_ref()
            .expect("successful decode populates cache");
        Ok(DecodedSpriteGroup {
            bytes: &decoded.bytes,
            compressed_offset: group.compressed_offset,
            consumed_bytes: decoded.consumed_bytes,
        })
    }
}

fn auxiliary(record: &[u8; 12]) -> (usize, u32, usize) {
    (
        crate::le_u32(record, 0) as usize,
        crate::le_u32(record, 4),
        crate::le_u32(record, 8) as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::SpriteEnvelope;

    fn fixture(auxiliary: &[[u32; 3]], blob: &[u8]) -> Vec<u8> {
        // Synthetic aggregate with no frames: the decoder owns groups only.
        crate::test_fixtures::Spr::observed(b"Synthetic")
            .auxiliary(auxiliary)
            .frames(0, [0; 3], &[])
            .finish(blob)
    }

    fn layout(bytes: &[u8]) -> SpriteLayout<'_> {
        SpriteLayout::parse(&SpriteEnvelope::parse(bytes).unwrap()).unwrap()
    }

    #[test]
    fn maps_overlapping_back_references_once_and_preserves_suffix() {
        let remap = CompactIndexRemap::new(&[2, 3]).unwrap();
        let input = [1, 0xa8, 0, 0x80, 0, 0xee];
        let (bytes, suffix) = decode_mapped_team17_prefix(&input, 8, remap).unwrap();
        assert_eq!(bytes, [2; 8]);
        assert_eq!(suffix, &[0xee]);
        assert_eq!(suffix.as_ptr(), input[5..].as_ptr());
    }

    #[test]
    fn maps_extended_back_references_zero_and_duplicate_slots() {
        let remap = CompactIndexRemap::new(&[255, 255]).unwrap();
        let (bytes, suffix) =
            decode_mapped_team17_prefix(&[0, 1, 2, 0x80, 1, 0, 0x80, 0], 21, remap).unwrap();
        assert_eq!(bytes[0], 0);
        assert_eq!(bytes[1..], [255; 20]);
        assert!(suffix.is_empty());
    }

    #[test]
    fn standalone_mapping_reports_unmapped_index_without_touching_input() {
        let input = [1, 2, 0x80, 0];
        let remap = CompactIndexRemap::new(&[99]).unwrap();
        assert_eq!(
            decode_mapped_team17_prefix(&input, 2, remap),
            Err(SpriteDecodeError::Palette(
                PaletteRemapError::UnmappedIndex {
                    offset: 1,
                    index: 2,
                    entries: 1,
                }
            ))
        );
        assert_eq!(input, [1, 2, 0x80, 0]);
    }

    #[test]
    fn standalone_rejects_output_budget_before_scanning_or_allocating() {
        let remap = CompactIndexRemap::new(&[]).unwrap();
        assert_eq!(
            decode_mapped_team17_prefix(&[], MAX_DECODED_BYTES + 1, remap),
            Err(SpriteDecodeError::Compression(
                CompressionError::DecodedLimitExceeded(MAX_DECODED_BYTES + 1)
            ))
        );
        assert_eq!(
            decode_mapped_team17_prefix(&[0x80, 0], 0, remap).unwrap().0,
            Vec::<u8>::new()
        );
    }

    #[test]
    fn caches_owned_mapped_buffers_without_remapping_on_repeat_requests() {
        let bytes = fixture(&[[0, 0, 1], [4, 0, 1]], &[1, 0x80, 0, 0xee, 2, 0x80, 0]);
        let layout = layout(&bytes);
        let mut slots = [9; 80];
        slots[0] = 2;
        slots[1] = 3;
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        assert!(decoder.groups.iter().all(|group| group.decoded.is_none()));
        assert!(std::ptr::eq(decoder.layout(), &layout));
        let pointer = {
            let group = decoder.group(0).unwrap();
            assert_eq!(group.bytes, &[2]);
            assert_eq!((group.compressed_offset, group.consumed_bytes), (0, 3));
            assert_ne!(group.bytes.as_ptr(), layout.blob().as_ptr());
            group.bytes.as_ptr()
        };
        assert!(decoder.groups[1].decoded.is_none());
        assert_eq!(decoder.group(1).unwrap().bytes, &[3]);
        let again = decoder.group(0).unwrap();
        assert_eq!(again.bytes, &[2]);
        assert_eq!(again.bytes.as_ptr(), pointer);
        assert_eq!(layout.blob(), &[1, 0x80, 0, 0xee, 2, 0x80, 0]);
    }

    #[test]
    fn permits_overlapping_and_duplicate_encoded_starts() {
        // Group 1 starts inside group 0's literal prefix. Both share a terminator.
        let bytes = fixture(&[[0, 0, 2], [1, 0, 1], [0, 0, 2]], &[1, 2, 0x80, 0, 0xee]);
        let layout = layout(&bytes);
        let slots = [17; 80];
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        let first = decoder.group(0).unwrap();
        assert_eq!(first.bytes, &[17, 17]);
        assert_eq!(first.consumed_bytes, 4);
        let first_pointer = first.bytes.as_ptr();
        let overlap = decoder.group(1).unwrap();
        assert_eq!(overlap.bytes, &[17]);
        assert_eq!((overlap.compressed_offset, overlap.consumed_bytes), (1, 3));
        let duplicate = decoder.group(2).unwrap();
        assert_eq!(duplicate.bytes, &[17, 17]);
        assert_ne!(duplicate.bytes.as_ptr(), first_pointer);
    }

    #[test]
    fn permits_empty_output_only_with_a_valid_terminator() {
        let bytes = fixture(&[[0, 0, 0]], &[0x80, 0, 0xee]);
        let layout = layout(&bytes);
        let slots = [17; 80];
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        let group = decoder.group(0).unwrap();
        assert!(group.bytes.is_empty());
        assert_eq!(group.consumed_bytes, 2);
        let malformed = fixture(&[[0, 0, 0]], &[0x80]);
        let malformed_layout = self::layout(&malformed);
        let mut malformed_decoder = SpriteDecoder::new(&malformed_layout, remap).unwrap();
        assert!(matches!(
            malformed_decoder.group(0),
            Err(SpriteDecodeError::Compression(_))
        ));
        assert!(malformed_decoder.groups[0].decoded.is_none());
    }

    #[test]
    fn validates_all_declarations_and_palette_before_allocating_cache_entries() {
        let slots = [17; 80];
        let remap = CompactIndexRemap::new(&slots).unwrap();
        for word in [1, 0x1234_5678, u32::MAX] {
            let bytes = fixture(&[[0, 0, 0], [0, word, 0]], &[0x80, 0]);
            let layout = layout(&bytes);
            assert!(matches!(
                SpriteDecoder::new(&layout, remap),
                Err(SpriteDecodeError::UnsupportedCacheWord { group: 1, word: actual }) if actual == word
            ));
        }
        for offset in [2, u32::MAX] {
            let bytes = fixture(&[[offset, 0, 0]], &[0x80, 0]);
            let layout = layout(&bytes);
            assert!(matches!(
                SpriteDecoder::new(&layout, remap),
                Err(SpriteDecodeError::InvalidSourceOffset { group: 0, offset: actual, blob_bytes: 2 })
                    if actual == offset as usize
            ));
        }
        let bytes = fixture(&[[0, 0, 0]], &[0x80, 0]);
        let layout = layout(&bytes);
        let short = CompactIndexRemap::new(&slots[..79]).unwrap();
        assert!(matches!(
            SpriteDecoder::new(&layout, short),
            Err(SpriteDecodeError::MissingProfileMapping { index: 80 })
        ));
    }

    #[test]
    fn bounds_total_declared_output_including_aliases_without_large_fixtures() {
        let slots = [17; 80];
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let bytes = fixture(&[[0, 0, MAX_DECODED_BYTES as u32], [0, 0, 1]], &[0x80, 0]);
        let layout = layout(&bytes);
        assert!(matches!(
            SpriteDecoder::new(&layout, remap),
            Err(SpriteDecodeError::TotalDecodedLimitExceeded(total)) if total == MAX_DECODED_BYTES + 1
        ));
        let oversized = fixture(&[[0, 0, u32::MAX]], &[0x80, 0]);
        let oversized_layout = self::layout(&oversized);
        assert!(matches!(
            SpriteDecoder::new(&oversized_layout, remap),
            Err(SpriteDecodeError::TotalDecodedLimitExceeded(_))
        ));
        let exact = fixture(&[[0, 0, MAX_DECODED_BYTES as u32]], &[0x80, 0]);
        let exact_layout = self::layout(&exact);
        let decoder = SpriteDecoder::new(&exact_layout, remap).unwrap();
        assert!(decoder.groups[0].decoded.is_none());
    }

    #[test]
    fn rejects_indices_outside_sprite_palette_before_applying_larger_remap() {
        let bytes = fixture(&[[0, 0, 1], [3, 0, 1]], &[80, 0x80, 0, 81, 0x80, 0]);
        let layout = layout(&bytes);
        let slots = [231; 127];
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        let valid_pointer = decoder.group(0).unwrap().bytes.as_ptr();
        assert_eq!(
            decoder.group(1),
            Err(SpriteDecodeError::StoredIndexOutsideProfile {
                offset: 0,
                index: 81,
                maximum: 80,
            })
        );
        assert!(decoder.groups[1].decoded.is_none());
        assert_eq!(decoder.group(0).unwrap().bytes.as_ptr(), valid_pointer);
        // Standalone helper intentionally has no SPR envelope palette constraint.
        assert_eq!(
            decode_mapped_team17_prefix(&[81, 0x80, 0], 1, remap)
                .unwrap()
                .0,
            [231]
        );
    }

    #[test]
    fn propagates_history_size_and_terminator_errors_without_caching_failures() {
        let slots = [17; 80];
        let remap = CompactIndexRemap::new(&slots).unwrap();
        for (blob, expected) in [
            (&[0x88, 0, 0x80, 0][..], 3),
            (&[1, 0x80, 0][..], 2),
            (&[1, 2, 0x80, 0][..], 1),
            (&[1][..], 1),
        ] {
            let bytes = fixture(&[[0, 0, expected]], blob);
            let layout = layout(&bytes);
            let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
            assert!(matches!(
                decoder.group(0),
                Err(SpriteDecodeError::Compression(_))
            ));
            assert!(decoder.groups[0].decoded.is_none());
            assert!(matches!(
                decoder.group(0),
                Err(SpriteDecodeError::Compression(_))
            ));
        }
    }

    #[test]
    fn rejects_out_of_range_requests_and_keeps_zero_group_layout_valid() {
        let bytes = fixture(&[], &[]);
        let layout = layout(&bytes);
        let slots = [17; 80];
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        for index in [0, usize::MAX] {
            assert_eq!(
                decoder.group(index),
                Err(SpriteDecodeError::GroupOutOfRange { index, groups: 0 })
            );
        }
    }

    #[test]
    fn never_consumes_an_adjacent_sprite_record_as_a_missing_terminator() {
        let first = fixture(&[[0, 0, 1]], &[1]);
        let second = fixture(&[[0, 0, 0]], &[0x80, 0]);
        let mut both = first.clone();
        both.extend_from_slice(&second);
        let (envelope, suffix) = SpriteEnvelope::parse_prefix(&both).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        let slots = [17; 80];
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        assert_eq!(
            decoder.group(0),
            Err(SpriteDecodeError::Compression(
                CompressionError::MissingTerminator
            ))
        );
        assert_eq!(suffix, second);
    }
}
