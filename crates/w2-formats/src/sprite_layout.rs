//! Borrowed SPR metadata established by original reader `0x402c90`.
//!
//! Auxiliary words, aggregate fields and frame words remain uninterpreted.
//! This reader establishes metadata ownership, not packed pixel extents,
//! destination origins, transparency, orientation or animation timing.

use crate::sprite::{MAX_SPRITE_BYTES, MAX_SPRITE_NAME_BYTES, SpriteEnvelope};
use crate::{ReadError, Reader};

const RECORD_BYTES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteLayoutError {
    Truncated(ReadError),
    UnsupportedProfile {
        marker: u16,
        palette_entry_count: u16,
    },
    InconsistentEnvelope,
    RecordTooLarge(usize),
    SizeOverflow,
}

debug_error!(
    SpriteLayoutError,
    "invalid or unsupported SPR metadata",
    Truncated
);

/// Original 12-byte aggregate header, without assigning its unknown fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteAggregate {
    pub word: u32,
    /// Three stored u16 fields in record order, before the frame count.
    pub fields: [u16; 3],
    pub frame_count: u16,
}

/// Original frame record. The word is preserved whole, without a packed split.
/// Signed coordinates, including reversed or degenerate rectangles, stay raw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteFrameRecord {
    pub word: u32,
    pub left: i16,
    pub top: i16,
    pub right: i16,
    pub bottom: i16,
}

impl SpriteFrameRecord {
    /// Signed `(right - left, bottom - top)`; reversed rectangles stay negative.
    pub fn extent(&self) -> (i32, i32) {
        (
            i32::from(self.right) - i32::from(self.left),
            i32::from(self.bottom) - i32::from(self.top),
        )
    }
}

/// Validated borrowed table spans inside the selected SPR envelope profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteLayout<'a> {
    profile: crate::sprite::SpriteProfile,
    aggregate: SpriteAggregate,
    auxiliary_count: u16,
    auxiliary_records: &'a [u8],
    frame_records: &'a [u8],
    blob: &'a [u8],
    blob_offset: usize,
}

impl<'a> SpriteLayout<'a> {
    /// Check the public envelope fields before interpreting its borrowed tail.
    /// Only the established c008 / 80-triplet envelope profile is accepted.
    /// Blob contents may be empty; metadata completeness implies no pixel decoding.
    pub fn parse(envelope: &SpriteEnvelope<'a>) -> Result<Self, SpriteLayoutError> {
        Self::parse_with_profile(envelope, crate::sprite::SpriteProfile::Packed80)
    }

    pub fn parse_with_profile(
        envelope: &SpriteEnvelope<'a>,
        profile: crate::sprite::SpriteProfile,
    ) -> Result<Self, SpriteLayoutError> {
        validate_envelope(envelope, profile)?;
        let mut reader = Reader::new(envelope.opaque_tail);
        let (auxiliary_count, auxiliary_records) = if envelope.marker & 0x4000 != 0 {
            let count = reader.u16_le()?;
            let bytes = usize::from(count)
                .checked_mul(RECORD_BYTES)
                .ok_or(SpriteLayoutError::SizeOverflow)?;
            (count, reader.take(bytes)?)
        } else {
            (0, reader.take(0)?)
        };
        let aggregate = SpriteAggregate {
            word: reader.u32_le()?,
            fields: [reader.u16_le()?, reader.u16_le()?, reader.u16_le()?],
            frame_count: reader.u16_le()?,
        };
        let frame_bytes = usize::from(aggregate.frame_count)
            .checked_mul(RECORD_BYTES)
            .ok_or(SpriteLayoutError::SizeOverflow)?;
        let frame_records = reader.take(frame_bytes)?;
        let blob_offset = envelope
            .opaque_tail_offset
            .checked_add(reader.position())
            .ok_or(SpriteLayoutError::SizeOverflow)?;
        let blob = reader.take(reader.remaining())?;
        Ok(Self {
            profile,
            aggregate,
            auxiliary_count,
            auxiliary_records,
            frame_records,
            blob,
            blob_offset,
        })
    }

    pub const fn profile(&self) -> crate::sprite::SpriteProfile {
        self.profile
    }
    pub const fn palette_entry_count(&self) -> u16 {
        self.profile.palette_count()
    }

    pub fn aggregate(&self) -> SpriteAggregate {
        self.aggregate
    }

    pub fn auxiliary_count(&self) -> u16 {
        self.auxiliary_count
    }

    /// Entire count*12-byte auxiliary table; no field meanings are inferred.
    pub fn auxiliary_records(&self) -> &'a [u8] {
        self.auxiliary_records
    }

    pub fn frame_records(&self) -> &'a [u8] {
        self.frame_records
    }

    /// Lazy row-record decoding; this does not allocate or resolve pixel buffers.
    pub fn frames(
        &self,
    ) -> impl ExactSizeIterator<Item = SpriteFrameRecord> + DoubleEndedIterator + '_ {
        self.frame_records
            .as_chunks::<RECORD_BYTES>()
            .0
            .iter()
            .map(|record| read_frame(record))
    }

    pub fn frame(&self, index: usize) -> Option<SpriteFrameRecord> {
        let start = index.checked_mul(RECORD_BYTES)?;
        let end = start.checked_add(RECORD_BYTES)?;
        self.frame_records.get(start..end).map(read_frame)
    }

    /// Opaque remainder owned by this record, without compressed-stream claims.
    pub fn blob(&self) -> &'a [u8] {
        self.blob
    }

    /// Record-relative byte offset of the opaque remainder.
    pub fn blob_offset(&self) -> usize {
        self.blob_offset
    }
}

fn validate_envelope(
    envelope: &SpriteEnvelope<'_>,
    profile: crate::sprite::SpriteProfile,
) -> Result<(), SpriteLayoutError> {
    if envelope.marker != profile.marker()
        || envelope.palette_entry_count != profile.palette_count()
    {
        return Err(SpriteLayoutError::UnsupportedProfile {
            marker: envelope.marker,
            palette_entry_count: envelope.palette_entry_count,
        });
    }
    if envelope.declared_bytes > MAX_SPRITE_BYTES {
        return Err(SpriteLayoutError::RecordTooLarge(envelope.declared_bytes));
    }
    if envelope.name.len() > MAX_SPRITE_NAME_BYTES
        || envelope.name.contains(&0)
        || envelope.opaque_tail.is_empty()
    {
        return Err(SpriteLayoutError::InconsistentEnvelope);
    }
    let palette_bytes = usize::from(envelope.palette_entry_count)
        .checked_mul(3)
        .ok_or(SpriteLayoutError::SizeOverflow)?;
    if envelope.palette_triplets.len() != palette_bytes {
        return Err(SpriteLayoutError::InconsistentEnvelope);
    }
    let expected_tail_offset = 8_usize
        .checked_add(envelope.name.len())
        .and_then(|value| value.checked_add(1 + 2 + 2))
        .and_then(|value| value.checked_add(palette_bytes))
        .ok_or(SpriteLayoutError::SizeOverflow)?;
    if envelope.opaque_tail_offset != expected_tail_offset {
        return Err(SpriteLayoutError::InconsistentEnvelope);
    }
    let expected_declared = expected_tail_offset
        .checked_add(envelope.opaque_tail.len())
        .ok_or(SpriteLayoutError::SizeOverflow)?;
    if expected_declared > MAX_SPRITE_BYTES {
        return Err(SpriteLayoutError::RecordTooLarge(expected_declared));
    }
    if envelope.declared_bytes != expected_declared {
        return Err(SpriteLayoutError::InconsistentEnvelope);
    }
    Ok(())
}

pub(crate) fn read_frame(bytes: &[u8]) -> SpriteFrameRecord {
    // Called only for validated exact 12-byte slices.
    SpriteFrameRecord {
        word: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        left: i16::from_le_bytes([bytes[4], bytes[5]]),
        top: i16::from_le_bytes([bytes[6], bytes[7]]),
        right: i16::from_le_bytes([bytes[8], bytes[9]]),
        bottom: i16::from_le_bytes([bytes[10], bytes[11]]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{Spr, frame};

    fn fixture(auxiliary: &[[u32; 3]], frames: &[SpriteFrameRecord], blob: &[u8]) -> Vec<u8> {
        Spr::observed(b"Synthetic")
            .auxiliary(auxiliary)
            .frames(0x89abcdef, [7, 256, u16::MAX], frames)
            .finish(blob)
    }

    #[test]
    fn borrows_two_auxiliary_records_and_preserves_unknown_header_and_frame_fields() {
        let frames = [
            frame(0xff12_3456, -12, 3, 4, 18),
            frame(u32::MAX, i16::MIN, i16::MAX, -1, 0),
        ];
        let bytes = fixture(
            &[[0x1111_1111; 3], [0x2222_2222; 3]],
            &frames,
            &[0x80, 0, 0xee],
        );
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert_eq!(layout.auxiliary_count(), 2);
        assert_eq!(
            layout.auxiliary_records(),
            &[[0x11; 12], [0x22; 12]].concat()
        );
        assert_eq!(
            layout.aggregate(),
            SpriteAggregate {
                word: 0x89abcdef,
                fields: [7, 256, u16::MAX],
                frame_count: 2,
            }
        );
        assert_eq!(layout.frames().len(), 2);
        assert_eq!(layout.frames().collect::<Vec<_>>(), frames);
        assert_eq!(layout.frames().next_back(), Some(frames[1]));
        assert_eq!(layout.frame(0), Some(frames[0]));
        assert_eq!(layout.frame(1), Some(frames[1]));
        assert_eq!(layout.frame(2), None);
        assert_eq!(layout.frame(usize::MAX), None);
        assert_eq!(layout.blob(), &[0x80, 0, 0xee]);
        assert_eq!(
            layout.auxiliary_records().as_ptr(),
            envelope.opaque_tail[2..].as_ptr()
        );
        assert_eq!(
            layout.frame_records().as_ptr(),
            envelope.opaque_tail[38..].as_ptr()
        );
        assert_eq!(
            layout.blob().as_ptr(),
            bytes[layout.blob_offset()..].as_ptr()
        );
        assert_eq!(layout.blob_offset(), envelope.opaque_tail_offset + 62);
    }

    #[test]
    fn zero_counts_and_empty_blob_are_structurally_valid_without_declaring_pixels() {
        let bytes = fixture(&[], &[], &[]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert_eq!(layout.auxiliary_count(), 0);
        assert!(layout.auxiliary_records().is_empty());
        assert_eq!(layout.frames().len(), 0);
        assert_eq!(layout.frame(0), None);
        assert_eq!(layout.blob(), &[]);
        assert_eq!(layout.blob_offset(), envelope.declared_bytes);
    }

    #[test]
    fn retains_degenerate_and_reversed_signed_rectangles_as_raw_metadata() {
        let frames = [
            frame(7, -2, -3, -2, 8),
            frame(0x8000_0000, 20, 30, 10, 5),
            frame(0, 0, 0, 0, 0),
        ];
        let bytes = fixture(&[], &frames, &[1]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert_eq!(layout.frames().collect::<Vec<_>>(), frames);
    }

    #[test]
    fn rejects_every_incomplete_auxiliary_header_and_frame_span() {
        let bytes = fixture(
            &[[0x1111_1111; 3], [0x2222_2222; 3]],
            &[frame(1, -1, -2, 3, 4)],
            &[9],
        );
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let metadata_bytes = 2 + 24 + 12 + 12;
        for end in 0..metadata_bytes {
            let mut shortened = envelope.clone();
            shortened.opaque_tail = &envelope.opaque_tail[..end];
            shortened.declared_bytes = shortened.opaque_tail_offset + end;
            assert!(
                SpriteLayout::parse(&shortened).is_err(),
                "tail prefix {end}"
            );
        }
        let mut metadata_only = envelope.clone();
        metadata_only.opaque_tail = &envelope.opaque_tail[..metadata_bytes];
        metadata_only.declared_bytes = metadata_only.opaque_tail_offset + metadata_bytes;
        assert!(
            SpriteLayout::parse(&metadata_only)
                .unwrap()
                .blob()
                .is_empty()
        );
    }

    #[test]
    fn rejects_maximum_count_claims_without_allocating_or_reading_past_tail() {
        let bytes = fixture(&[], &[], &[]);
        let offset = SpriteEnvelope::parse(&bytes).unwrap().opaque_tail_offset;
        // Claim u16::MAX auxiliary records, then u16::MAX frame records.
        for (field, read_offset, remaining) in [(0, 2, 12), (12, 14, 0)] {
            let mut claim = bytes.clone();
            claim[offset + field..offset + field + 2].copy_from_slice(&u16::MAX.to_le_bytes());
            let envelope = SpriteEnvelope::parse(&claim).unwrap();
            assert_eq!(
                SpriteLayout::parse(&envelope),
                Err(SpriteLayoutError::Truncated(ReadError::Truncated {
                    offset: read_offset,
                    requested: 786420,
                    remaining,
                }))
            );
        }
    }

    #[test]
    fn public_envelope_profile_and_lengths_are_checked_before_tail_reads() {
        let bytes = fixture(&[], &[], &[1]);
        let original = SpriteEnvelope::parse(&bytes).unwrap();
        for marker in [0x0008, 0x8008, 0xc001, 0xffff] {
            let mut forged = original.clone();
            forged.marker = marker;
            assert!(matches!(
                SpriteLayout::parse(&forged),
                Err(SpriteLayoutError::UnsupportedProfile { .. })
            ));
        }
        for count in [0, 79, 81, u16::MAX] {
            let mut forged = original.clone();
            forged.palette_entry_count = count;
            assert!(matches!(
                SpriteLayout::parse(&forged),
                Err(SpriteLayoutError::UnsupportedProfile { .. })
            ));
        }
        let mut forged = original.clone();
        forged.declared_bytes = usize::MAX;
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::RecordTooLarge(usize::MAX))
        );
        let mut forged = original.clone();
        forged.opaque_tail_offset = usize::MAX;
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::InconsistentEnvelope)
        );
        let mut forged = original.clone();
        forged.declared_bytes -= 1;
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::InconsistentEnvelope)
        );
        let mut forged = original.clone();
        forged.palette_triplets = &[0; 239];
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::InconsistentEnvelope)
        );
        let mut forged = original.clone();
        forged.name = b"forged\0name";
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::InconsistentEnvelope)
        );
        let mut forged = original.clone();
        forged.name = &[b'x'; MAX_SPRITE_NAME_BYTES + 1];
        assert_eq!(
            SpriteLayout::parse(&forged),
            Err(SpriteLayoutError::InconsistentEnvelope)
        );
    }

    #[test]
    fn adjacent_record_suffix_is_never_borrowed_as_this_layout_blob() {
        let first = fixture(&[], &[frame(0xffff_ffff, -1, 0, 5, 7)], &[1, 2]);
        let second = fixture(&[], &[], &[3, 4, 5]);
        let mut both = first.clone();
        both.extend_from_slice(&second);
        let (envelope, suffix) = SpriteEnvelope::parse_prefix(&both).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert_eq!(layout.blob(), &[1, 2]);
        assert_eq!(suffix, second);
        assert_eq!(layout.blob_offset() + layout.blob().len(), first.len());
    }
}
