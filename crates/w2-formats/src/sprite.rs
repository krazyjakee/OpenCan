//! The observed named SPR envelope and an independent bounded Team17 byte codec.
//!
//! The codec contract has an independent W2-compatible source. Its application
//! to packed SPR pixels and rendered colors remains unverified. `sprite_layout`
//! reads the recovered metadata and frame records without decoding those pixels.
//! Parsing this envelope does not return decoded frames or transparency.

use crate::{ReadError, Reader};
use std::fmt;

pub const MAX_SPRITE_BYTES: usize = 4 * 1024 * 1024;
/// A conservative supported-profile limit, not a recovered SPR name-buffer size.
pub const MAX_SPRITE_NAME_BYTES: usize = 127;
pub const MAX_COMPRESSED_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_DECODED_BYTES: usize = 16 * 1024 * 1024;
pub const OBSERVED_SPRITE_MARKER: u16 = 0xc008;
pub const OBSERVED_SPRITE_PALETTE_COUNT: u16 = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpriteError {
    Truncated(ReadError),
    WrongSignature,
    InvalidDeclaredLength(usize),
    RecordTooLarge(usize),
    UnterminatedOrExcessiveName,
    UnsupportedMarker(u16),
    UnsupportedPaletteCount(u16),
    EmptyOpaqueTail,
    TrailingBytes(usize),
}

debug_error!(
    SpriteError,
    "invalid or unsupported SPR envelope",
    Truncated
);

/// Borrowed observations from the selected c008 / 80-triplet SPR profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteEnvelope<'a> {
    pub declared_bytes: usize,
    /// Raw embedded name bytes, excluding NUL; no encoding is assigned.
    pub name: &'a [u8],
    /// Preserve the complete marker; layout uses 0x4000 for auxiliary records.
    pub marker: u16,
    pub palette_entry_count: u16,
    /// Raw stored triplets; original registration is one-based, alpha is unknown.
    pub palette_triplets: &'a [u8],
    pub opaque_tail_offset: usize,
    /// Metadata is read by `sprite_layout`; packed buffer ownership is unresolved.
    pub opaque_tail: &'a [u8],
}

/// Explicit observed ordinary-reader profiles; default imports remain packed80.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteProfile {
    Packed80,
    /// Observed c008 / 16-triplet ordinary Gfx blob record.
    Packed16,
    ThemePacked32,
    ThemeUnpacked80,
    /// Observed8008/32 ordinary selected Water records; explicit admission only.
    ThemeUnpacked32,
}
impl SpriteProfile {
    pub const fn marker(self) -> u16 {
        match self {
            Self::Packed80 | Self::Packed16 | Self::ThemePacked32 => 0xc008,
            Self::ThemeUnpacked80 | Self::ThemeUnpacked32 => 0x8008,
        }
    }
    pub const fn palette_count(self) -> u16 {
        match self {
            Self::Packed80 | Self::ThemeUnpacked80 => 80,
            Self::ThemePacked32 | Self::ThemeUnpacked32 => 32,
            Self::Packed16 => 16,
        }
    }
}

impl<'a> SpriteEnvelope<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, SpriteError> {
        Self::parse_with_profile(bytes, SpriteProfile::Packed80)
    }

    pub fn parse_with_profile(
        bytes: &'a [u8],
        profile: SpriteProfile,
    ) -> Result<Self, SpriteError> {
        if bytes.len() > MAX_SPRITE_BYTES {
            return Err(SpriteError::RecordTooLarge(bytes.len()));
        }
        let (envelope, suffix) = Self::parse_prefix_with_profile(bytes, profile)?;
        if !suffix.is_empty() {
            return Err(SpriteError::TrailingBytes(suffix.len()));
        }
        Ok(envelope)
    }

    /// Consume exactly one declared SPR envelope, preserving the borrowed suffix.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), SpriteError> {
        Self::parse_prefix_with_profile(bytes, SpriteProfile::Packed80)
    }

    pub fn parse_prefix_with_profile(
        bytes: &'a [u8],
        profile: SpriteProfile,
    ) -> Result<(Self, &'a [u8]), SpriteError> {
        let mut prefix = Reader::new(bytes);
        if prefix.take(4)? != b"SPR\x1a" {
            return Err(SpriteError::WrongSignature);
        }
        let declared = prefix.u32_le()? as usize;
        if declared > MAX_SPRITE_BYTES {
            return Err(SpriteError::RecordTooLarge(declared));
        }
        // Eight prefix bytes, NUL, marker/count and at least one opaque byte.
        if declared < 14 {
            return Err(SpriteError::InvalidDeclaredLength(declared));
        }
        let record = bytes.get(..declared).ok_or_else(|| {
            SpriteError::Truncated(ReadError::Truncated {
                offset: 8,
                requested: declared - 8,
                remaining: bytes.len() - 8,
            })
        })?;
        let mut reader = Reader::new(record);
        reader.take(8)?;
        let name_bytes = crate::record_name_length(record, MAX_SPRITE_NAME_BYTES)
            .ok_or(SpriteError::UnterminatedOrExcessiveName)?;
        let name = reader.take(name_bytes)?;
        reader.take(1)?;
        let marker = reader.u16_le()?;
        if marker != profile.marker() {
            return Err(SpriteError::UnsupportedMarker(marker));
        }
        let palette_entry_count = reader.u16_le()?;
        if palette_entry_count != profile.palette_count() {
            return Err(SpriteError::UnsupportedPaletteCount(palette_entry_count));
        }
        // The supported fixed count makes this product bounded on all hosts.
        let palette_triplets = reader.take(usize::from(palette_entry_count) * 3)?;
        let opaque_tail_offset = reader.position();
        let opaque_tail = reader.take(reader.remaining())?;
        if opaque_tail.is_empty() {
            return Err(SpriteError::EmptyOpaqueTail);
        }
        Ok((
            Self {
                declared_bytes: declared,
                name,
                marker,
                palette_entry_count,
                palette_triplets,
                opaque_tail_offset,
                opaque_tail,
            },
            &bytes[declared..],
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressionError {
    CompressedLimitExceeded,
    DecodedLimitExceeded(usize),
    MissingTerminator,
    TruncatedCommand(usize),
    InvalidBackReference {
        offset: usize,
        distance: usize,
        produced: usize,
    },
    OutputOverrun {
        offset: usize,
        expected: usize,
        attempted: usize,
    },
    OutputLengthMismatch {
        expected: usize,
        actual: usize,
    },
    TrailingBytes(usize),
    ArithmeticOverflow,
    AllocationFailed,
}

impl fmt::Display for CompressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid or unsupported Team17 compressed stream: {self:?}"
        )
    }
}

impl std::error::Error for CompressionError {}

fn compressed_byte(input: &[u8], position: &mut usize) -> Result<u8, CompressionError> {
    if *position >= MAX_COMPRESSED_BYTES {
        return Err(CompressionError::CompressedLimitExceeded);
    }
    let byte = input
        .get(*position)
        .copied()
        .ok_or(CompressionError::TruncatedCommand(*position))?;
    *position += 1;
    Ok(byte)
}

/// Scan first without allocating; then repeat the same bounded walk to emit.
fn walk_team17(
    input: &[u8],
    expected: usize,
    mut output: Option<&mut Vec<u8>>,
) -> Result<usize, CompressionError> {
    let mut position = 0;
    let mut produced = 0_usize;
    loop {
        if position == input.len() {
            return Err(CompressionError::MissingTerminator);
        }
        let command_offset = position;
        let command = compressed_byte(input, &mut position)?;
        let (distance, count) = if command & 0x80 == 0 {
            (0, 1)
        } else {
            let low = compressed_byte(input, &mut position)?;
            let count_bits = usize::from((command >> 3) & 0x0f);
            let packed_distance = (usize::from(command & 7) << 8) | usize::from(low);
            if count_bits == 0 {
                if packed_distance == 0 {
                    if produced != expected {
                        return Err(CompressionError::OutputLengthMismatch {
                            expected,
                            actual: produced,
                        });
                    }
                    return Ok(position);
                }
                let extra = compressed_byte(input, &mut position)?;
                (packed_distance, usize::from(extra) + 18)
            } else {
                (packed_distance + 1, count_bits + 2)
            }
        };
        let attempted = produced
            .checked_add(count)
            .ok_or(CompressionError::ArithmeticOverflow)?;
        if attempted > expected {
            return Err(CompressionError::OutputOverrun {
                offset: command_offset,
                expected,
                attempted,
            });
        }
        if command & 0x80 != 0 && (distance == 0 || distance > produced) {
            return Err(CompressionError::InvalidBackReference {
                offset: command_offset,
                distance,
                produced,
            });
        }
        if let Some(buffer) = output.as_deref_mut() {
            if command & 0x80 == 0 {
                buffer.push(command);
            } else {
                // Copy forward one byte at a time so overlapping references
                // can reproduce bytes written earlier in this same command.
                for _ in 0..count {
                    let byte = buffer[buffer.len() - distance];
                    buffer.push(byte);
                }
            }
        }
        produced = attempted;
    }
}

/// Decode one explicitly delimited Team17 stream to an exact caller-owned size.
///
/// The expected size must come from a separately established container contract.
/// Stops only on the 80 00 terminator and returns the untouched stream suffix.
/// No palettes, frame origins, transparency or row orientation are inferred.
pub fn decode_team17_prefix(
    input: &[u8],
    expected: usize,
) -> Result<(Vec<u8>, &[u8]), CompressionError> {
    if expected > MAX_DECODED_BYTES {
        return Err(CompressionError::DecodedLimitExceeded(expected));
    }
    let consumed = walk_team17(input, expected, None)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(expected)
        .map_err(|_| CompressionError::AllocationFailed)?;
    walk_team17(&input[..consumed], expected, Some(&mut output))?;
    Ok((output, &input[consumed..]))
}

pub fn decode_team17(input: &[u8], expected: usize) -> Result<Vec<u8>, CompressionError> {
    if input.len() > MAX_COMPRESSED_BYTES {
        return Err(CompressionError::CompressedLimitExceeded);
    }
    let (output, suffix) = decode_team17_prefix(input, expected)?;
    if !suffix.is_empty() {
        return Err(CompressionError::TrailingBytes(suffix.len()));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(name: &[u8], tail: &[u8]) -> Vec<u8> {
        crate::test_fixtures::Spr::observed(name).finish(tail)
    }

    #[test]
    fn borrows_observed_envelope_without_decoding_opaque_frames() {
        let bytes = envelope(b"Synthetic", &[0xde, 0xad, 0xbe, 0xef]);
        let sprite = SpriteEnvelope::parse(&bytes).unwrap();
        assert_eq!(sprite.name, b"Synthetic");
        assert_eq!(sprite.marker, 0xc008);
        assert_eq!(sprite.palette_entry_count, 80);
        assert_eq!(sprite.palette_triplets, &[0x42; 240]);
        assert_eq!(sprite.opaque_tail, &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(
            sprite.opaque_tail.as_ptr(),
            bytes[sprite.opaque_tail_offset..].as_ptr()
        );
        assert_eq!(sprite.declared_bytes, bytes.len());
    }

    #[test]
    fn exact_and_prefix_ownership_do_not_merge_adjacent_records() {
        let first = envelope(b"A", &[1]);
        let second = envelope(b"B", &[2]);
        let mut both = first.clone();
        both.extend_from_slice(&second);
        let (sprite, suffix) = SpriteEnvelope::parse_prefix(&both).unwrap();
        assert_eq!(sprite.opaque_tail, &[1]);
        assert_eq!(suffix, second);
        assert_eq!(
            SpriteEnvelope::parse(&both),
            Err(SpriteError::TrailingBytes(second.len()))
        );
    }

    #[test]
    fn rejects_every_truncation_before_the_declared_record_end() {
        let bytes = envelope(b"Synthetic", &[1, 2, 3]);
        for end in 0..bytes.len() {
            assert!(SpriteEnvelope::parse(&bytes[..end]).is_err());
        }
        // A declared envelope cannot establish completeness inside an opaque tail.
        let mut shortened = bytes[..bytes.len() - 1].to_vec();
        let declared = shortened.len() as u32;
        shortened[4..8].copy_from_slice(&declared.to_le_bytes());
        assert!(SpriteEnvelope::parse(&shortened).is_ok());
    }

    #[test]
    fn rejects_unobserved_flags_palette_counts_and_empty_opaque_tail() {
        let bytes = envelope(b"A", &[1]);
        for marker in [0x0008_u16, 0x8008, 0xc001, 0xffff] {
            let mut changed = bytes.clone();
            changed[10..12].copy_from_slice(&marker.to_le_bytes());
            assert_eq!(
                SpriteEnvelope::parse(&changed),
                Err(SpriteError::UnsupportedMarker(marker))
            );
        }
        for count in [0_u16, 16, 79, 81, u16::MAX] {
            let mut changed = bytes.clone();
            changed[12..14].copy_from_slice(&count.to_le_bytes());
            assert_eq!(
                SpriteEnvelope::parse(&changed),
                Err(SpriteError::UnsupportedPaletteCount(count))
            );
        }
        assert_eq!(
            SpriteEnvelope::parse(&envelope(b"A", &[])),
            Err(SpriteError::EmptyOpaqueTail)
        );
    }

    #[test]
    fn bounded_names_are_raw_and_oversized_declarations_fail_before_reads() {
        assert_eq!(
            SpriteEnvelope::parse(&envelope(&[0xff], &[1]))
                .unwrap()
                .name,
            &[0xff]
        );
        let longest = envelope(&[b'x'; MAX_SPRITE_NAME_BYTES], &[1]);
        assert!(SpriteEnvelope::parse(&longest).is_ok());
        assert_eq!(
            SpriteEnvelope::parse(&envelope(&[b'x'; MAX_SPRITE_NAME_BYTES + 1], &[1])),
            Err(SpriteError::UnterminatedOrExcessiveName)
        );
        let mut bytes = envelope(b"A", &[1]);
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            SpriteEnvelope::parse(&bytes),
            Err(SpriteError::RecordTooLarge(u32::MAX as usize))
        );
        bytes[4..8].copy_from_slice(&0_u32.to_le_bytes());
        assert_eq!(
            SpriteEnvelope::parse(&bytes),
            Err(SpriteError::InvalidDeclaredLength(0))
        );
        bytes[0] = b'I';
        assert_eq!(
            SpriteEnvelope::parse(&bytes),
            Err(SpriteError::WrongSignature)
        );
    }

    #[test]
    fn decodes_literals_and_preserves_prefix_suffix_ownership() {
        let input = [0, 0x7f, 3, 0x80, 0, 0xab];
        let (output, suffix) = decode_team17_prefix(&input, 3).unwrap();
        assert_eq!(output, [0, 0x7f, 3]);
        assert_eq!(suffix, &[0xab]);
        assert_eq!(
            decode_team17(&input, 3),
            Err(CompressionError::TrailingBytes(1))
        );
        assert_eq!(decode_team17(&[0x80, 0], 0).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn short_back_references_copy_forward_with_overlap() {
        // Short distance field is stored distance minus one; length bits + 2.
        assert_eq!(decode_team17(&[7, 0xa8, 0, 0x80, 0], 8).unwrap(), [7; 8]);
        assert_eq!(
            decode_team17(&[1, 2, 3, 0x88, 2, 0x80, 0], 6).unwrap(),
            [1, 2, 3, 1, 2, 3]
        );
    }

    #[test]
    fn extended_back_references_use_raw_distance_and_length_plus_eighteen() {
        assert_eq!(
            decode_team17(&[5, 0x80, 1, 0, 0x80, 0], 19).unwrap(),
            [5; 19]
        );
        assert_eq!(
            decode_team17(&[5, 0x80, 1, 255, 0x80, 0], 274).unwrap(),
            [5; 274]
        );
        let mut short = vec![0x2a; 258];
        short.extend_from_slice(&[0x89, 1, 0x80, 0]);
        assert_eq!(decode_team17(&short, 261).unwrap(), [0x2a; 261]);
        let mut extended = vec![0x2a; 257];
        extended.extend_from_slice(&[0x81, 1, 0, 0x80, 0]);
        assert_eq!(decode_team17(&extended, 275).unwrap(), [0x2a; 275]);
    }

    #[test]
    fn rejects_truncated_commands_missing_terminators_and_invalid_history() {
        for input in [&[][..], &[1][..], &[1, 0x88][..], &[1, 0x80, 1][..]] {
            assert!(decode_team17(input, 1).is_err());
        }
        assert_eq!(
            decode_team17(&[1], 1),
            Err(CompressionError::MissingTerminator)
        );
        for input in [
            &[0x88, 0, 0x80, 0][..],
            &[1, 0x88, 1, 0x80, 0][..],
            &[1, 0x80, 2, 0, 0x80, 0][..],
        ] {
            assert!(matches!(
                decode_team17(input, 32),
                Err(CompressionError::InvalidBackReference { .. })
            ));
        }
    }

    #[test]
    fn rejects_early_terminators_expansion_overruns_and_resource_extremes() {
        assert_eq!(
            decode_team17(&[1, 0x80, 0], 2),
            Err(CompressionError::OutputLengthMismatch {
                expected: 2,
                actual: 1
            })
        );
        assert!(matches!(
            decode_team17(&[1, 0xa8, 0, 0x80, 0], 7),
            Err(CompressionError::OutputOverrun { .. })
        ));
        assert_eq!(
            decode_team17_prefix(&[], usize::MAX),
            Err(CompressionError::DecodedLimitExceeded(usize::MAX))
        );
        // No multi-megabyte fixture allocation: exercise the consumed-byte gate.
        let mut position = MAX_COMPRESSED_BYTES;
        assert_eq!(
            compressed_byte(&[], &mut position),
            Err(CompressionError::CompressedLimitExceeded)
        );
        assert_eq!(position, MAX_COMPRESSED_BYTES);
    }
}
