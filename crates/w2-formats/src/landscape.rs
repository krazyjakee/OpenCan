//! Borrowed LND containers for the observed original writer profile.
//!
//! The two arrays, scalar, image positions and names remain structurally opaque.
//! Parsing establishes record boundaries, not collision or rendering semantics.

use crate::image::{ImageRecord, ImageRecordError};
use crate::{ReadError, Reader};
use std::fmt;

pub const MAX_LANDSCAPE_BYTES: usize = 64 * 1024 * 1024;
/// Two original caller buffers hold 64 four-byte integers, or 32 eight-byte records.
pub const MAX_OPAQUE_RECORDS: u32 = 32;
/// The captured Landgen writer emits this fixed header profile.
pub const SUPPORTED_LANDSCAPE_WIDTH: u32 = 1920;
pub const SUPPORTED_LANDSCAPE_HEIGHT: u32 = 696;
const FIXED_HEADER_BYTES: usize = 28;
const OPAQUE_RECORD_BYTES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LandscapeError {
    Truncated(ReadError),
    WrongSignature,
    InvalidDeclaredLength(usize),
    RecordTooLarge(usize),
    UnsupportedDimensions {
        width: u32,
        height: u32,
    },
    ExcessiveRecordCount {
        array: usize,
        count: u32,
    },
    ArithmeticOverflow,
    Image {
        index: usize,
        offset: usize,
        error: ImageRecordError,
    },
    LengthMismatch {
        declared: usize,
        parsed: usize,
    },
    TrailingBytes(usize),
}

impl From<ReadError> for LandscapeError {
    fn from(error: ReadError) -> Self {
        Self::Truncated(error)
    }
}

impl fmt::Display for LandscapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid or unsupported LND container: {self:?}")
    }
}

impl std::error::Error for LandscapeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Truncated(error) => Some(error),
            Self::Image { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandscapeRecord<'a> {
    /// Entire declared container, excluding a parse-prefix suffix.
    pub bytes: &'a [u8],
    pub declared_length: usize,
    pub width: u32,
    pub height: u32,
    /// Stored bits of the scalar at offset 16; its meaning is unrecovered.
    pub opaque_scalar: u32,
    pub first_count: u32,
    /// Eight bytes per first-array record, unchanged and without integer interpretation.
    pub first_records: &'a [u8],
    pub second_count: u32,
    /// Eight bytes per second-array record, unchanged and without integer interpretation.
    pub second_records: &'a [u8],
    /// Four records in stream order, without assigning visual or collision roles.
    pub images: [ImageRecord<'a>; 4],
    /// Raw bytes of two u8-length-prefixed names; encoding/path semantics are not assumed.
    pub names: [&'a [u8]; 2],
}

impl<'a> LandscapeRecord<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, LandscapeError> {
        if bytes.len() > MAX_LANDSCAPE_BYTES {
            return Err(LandscapeError::RecordTooLarge(bytes.len()));
        }
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(LandscapeError::TrailingBytes(suffix.len()));
        }
        Ok(record)
    }

    /// Parse one declared container, borrowing its untouched outer stream suffix.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), LandscapeError> {
        let mut prefix = Reader::new(bytes);
        if prefix.take(4)? != b"LND\x1a" {
            return Err(LandscapeError::WrongSignature);
        }
        let declared_length =
            usize::try_from(prefix.u32_le()?).map_err(|_| LandscapeError::ArithmeticOverflow)?;
        if declared_length > MAX_LANDSCAPE_BYTES {
            return Err(LandscapeError::RecordTooLarge(declared_length));
        }
        if declared_length < FIXED_HEADER_BYTES {
            return Err(LandscapeError::InvalidDeclaredLength(declared_length));
        }
        let record = bytes
            .get(..declared_length)
            .ok_or(LandscapeError::Truncated(ReadError::Truncated {
                offset: prefix.position(),
                requested: declared_length - prefix.position(),
                remaining: prefix.remaining(),
            }))?;
        let mut reader = Reader::new(record);
        reader.take(8)?;
        let width = reader.u32_le()?;
        let height = reader.u32_le()?;
        if width != SUPPORTED_LANDSCAPE_WIDTH || height != SUPPORTED_LANDSCAPE_HEIGHT {
            return Err(LandscapeError::UnsupportedDimensions { width, height });
        }
        let opaque_scalar = reader.u32_le()?;
        let (first_count, first_records) = Self::read_records(&mut reader, 0)?;
        let (second_count, second_records) = Self::read_records(&mut reader, 1)?;
        let image_0 = Self::read_image(&mut reader, record, 0)?;
        let image_1 = Self::read_image(&mut reader, record, 1)?;
        let image_2 = Self::read_image(&mut reader, record, 2)?;
        let image_3 = Self::read_image(&mut reader, record, 3)?;
        let name_0 = Self::read_name(&mut reader)?;
        let name_1 = Self::read_name(&mut reader)?;
        if reader.remaining() != 0 {
            return Err(LandscapeError::LengthMismatch {
                declared: declared_length,
                parsed: reader.position(),
            });
        }
        Ok((
            Self {
                bytes: record,
                declared_length,
                width,
                height,
                opaque_scalar,
                first_count,
                first_records,
                second_count,
                second_records,
                images: [image_0, image_1, image_2, image_3],
                names: [name_0, name_1],
            },
            &bytes[declared_length..],
        ))
    }

    fn read_records(
        reader: &mut Reader<'a>,
        array: usize,
    ) -> Result<(u32, &'a [u8]), LandscapeError> {
        let count = reader.u32_le()?;
        if count > MAX_OPAQUE_RECORDS {
            return Err(LandscapeError::ExcessiveRecordCount { array, count });
        }
        let length = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(OPAQUE_RECORD_BYTES))
            .ok_or(LandscapeError::ArithmeticOverflow)?;
        Ok((count, reader.take(length)?))
    }

    fn read_image(
        reader: &mut Reader<'a>,
        record: &'a [u8],
        index: usize,
    ) -> Result<ImageRecord<'a>, LandscapeError> {
        let offset = reader.position();
        let (image, suffix) = ImageRecord::parse_prefix(&record[offset..]).map_err(|error| {
            LandscapeError::Image {
                index,
                offset,
                error,
            }
        })?;
        let consumed = reader
            .remaining()
            .checked_sub(suffix.len())
            .ok_or(LandscapeError::ArithmeticOverflow)?;
        reader.take(consumed)?;
        Ok(image)
    }

    fn read_name(reader: &mut Reader<'a>) -> Result<&'a [u8], LandscapeError> {
        let length = usize::from(reader.take(1)?[0]);
        Ok(reader.take(length)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::ImageDepth;

    struct Layout {
        first_records: usize,
        second_count: usize,
        second_records: usize,
        images: [usize; 4],
        names: [usize; 2],
    }

    fn image(name: &[u8], depth: u16, palette: Option<&[[u8; 3]]>, rows: &[u8]) -> Vec<u8> {
        let mut bytes = b"IMG\x1a\0\0\0\0".to_vec();
        bytes.extend_from_slice(name);
        bytes.push(0);
        bytes.extend_from_slice(&depth.to_le_bytes());
        if let Some(palette) = palette {
            bytes.extend_from_slice(&(palette.len() as u16).to_le_bytes());
            for entry in palette {
                bytes.extend_from_slice(entry);
            }
        }
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&(rows.len() as u16).to_le_bytes());
        bytes.extend_from_slice(rows);
        let length = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        bytes
    }

    fn fixture(counts: [u32; 2], names: [&[u8]; 2]) -> (Vec<u8>, Layout) {
        let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
        bytes.extend_from_slice(&SUPPORTED_LANDSCAPE_WIDTH.to_le_bytes());
        bytes.extend_from_slice(&SUPPORTED_LANDSCAPE_HEIGHT.to_le_bytes());
        bytes.extend_from_slice(&0xa5a5_5a5a_u32.to_le_bytes());
        bytes.extend_from_slice(&counts[0].to_le_bytes());
        let first_records = bytes.len();
        for index in 0..counts[0] as usize * OPAQUE_RECORD_BYTES {
            bytes.push(index as u8);
        }
        let second_count = bytes.len();
        bytes.extend_from_slice(&counts[1].to_le_bytes());
        let second_records = bytes.len();
        for index in 0..counts[1] as usize * OPAQUE_RECORD_BYTES {
            bytes.push(255_u8.wrapping_sub(index as u8));
        }
        let images = [
            image(b"a", 1, None, &[1, 0]),
            image(b"\xff", 0x8008, Some(&[[3, 2, 1], [9, 8, 7]]), &[2]),
            image(b"", 0x8001, Some(&[]), &[0x80]),
            image(b"last", 8, None, &[0, 2, 255]),
        ];
        let mut image_offsets = [0; 4];
        for (index, image) in images.iter().enumerate() {
            image_offsets[index] = bytes.len();
            bytes.extend_from_slice(image);
        }
        let mut name_offsets = [0; 2];
        for (index, name) in names.iter().enumerate() {
            name_offsets[index] = bytes.len();
            bytes.push(name.len() as u8);
            bytes.extend_from_slice(name);
        }
        let length = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        (
            bytes,
            Layout {
                first_records,
                second_count,
                second_records,
                images: image_offsets,
                names: name_offsets,
            },
        )
    }

    fn set_declared_length(bytes: &mut [u8], length: usize) {
        bytes[4..8].copy_from_slice(&(length as u32).to_le_bytes());
    }

    #[test]
    fn borrows_opaque_arrays_four_images_and_raw_names_in_stream_order() {
        let (bytes, layout) = fixture([1, 2], [b"raw\0\xff", b""]);
        let parsed = LandscapeRecord::parse(&bytes).unwrap();
        assert_eq!(parsed.bytes.as_ptr(), bytes.as_ptr());
        assert_eq!(parsed.declared_length, bytes.len());
        assert_eq!((parsed.width, parsed.height), (1920, 696));
        assert_eq!(parsed.opaque_scalar, 0xa5a5_5a5a);
        assert_eq!((parsed.first_count, parsed.second_count), (1, 2));
        assert_eq!(parsed.first_records, &[0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(
            parsed.first_records.as_ptr(),
            bytes[layout.first_records..].as_ptr()
        );
        assert_eq!(parsed.second_records.len(), 16);
        assert_eq!(
            parsed.second_records.as_ptr(),
            bytes[layout.second_records..].as_ptr()
        );
        assert_eq!(parsed.images[0].depth, ImageDepth::Mono1);
        assert_eq!(parsed.images[1].depth, ImageDepth::Indexed8);
        assert_eq!(parsed.images[2].palette.as_ref().unwrap().entry_count, 0);
        assert_eq!(parsed.images[3].height, 3);
        for (index, image) in parsed.images.iter().enumerate() {
            assert_eq!(
                image.name.as_ptr(),
                bytes[layout.images[index] + 8..].as_ptr()
            );
            let payload_start = if index == 3 {
                layout.names[0] - image.rows.len()
            } else {
                layout.images[index + 1] - image.rows.len()
            };
            assert_eq!(image.rows.as_ptr(), bytes[payload_start..].as_ptr());
        }
        assert_eq!(
            parsed.images[1]
                .palette
                .as_ref()
                .unwrap()
                .rgb_triplets
                .as_ptr(),
            bytes[layout.images[1] + 14..].as_ptr()
        );
        assert_eq!(parsed.names, [b"raw\0\xff".as_slice(), b"".as_slice()]);
        for (index, name) in parsed.names.iter().enumerate() {
            assert_eq!(name.as_ptr(), bytes[layout.names[index] + 1..].as_ptr());
        }
    }

    #[test]
    fn accepts_zero_and_maximum_array_counts_and_full_byte_length_names() {
        let name = [0xff; 255];
        for counts in [[0, 0], [32, 32], [32, 0], [0, 32]] {
            let (bytes, _) = fixture(counts, [&name, b""]);
            let parsed = LandscapeRecord::parse(&bytes).unwrap();
            assert_eq!(parsed.first_records.len(), counts[0] as usize * 8);
            assert_eq!(parsed.second_records.len(), counts[1] as usize * 8);
            assert_eq!(parsed.names[0], name.as_slice());
            assert!(parsed.names[1].is_empty());
        }
    }

    #[test]
    fn prefix_preserves_outer_suffix_but_exact_parse_rejects_it() {
        let (mut bytes, _) = fixture([0, 0], [b"one", b"two"]);
        let boundary = bytes.len();
        bytes.extend_from_slice(b"untouched outer stream");
        let (parsed, suffix) = LandscapeRecord::parse_prefix(&bytes).unwrap();
        assert_eq!(parsed.bytes.len(), boundary);
        assert_eq!(suffix, b"untouched outer stream");
        assert_eq!(suffix.as_ptr(), bytes[boundary..].as_ptr());
        assert_eq!(
            LandscapeRecord::parse(&bytes),
            Err(LandscapeError::TrailingBytes(suffix.len()))
        );
    }

    #[test]
    fn rejects_every_truncation_and_does_not_read_names_outside_declared_boundary() {
        let (bytes, _) = fixture([2, 1], [b"first", b"second"]);
        for length in 0..bytes.len() {
            assert!(LandscapeRecord::parse(&bytes[..length]).is_err());
        }
        let mut shortened = bytes.clone();
        set_declared_length(&mut shortened, bytes.len() - 1);
        assert!(matches!(
            LandscapeRecord::parse_prefix(&shortened),
            Err(LandscapeError::Truncated(_))
        ));
    }

    #[test]
    fn rejects_bad_signature_lengths_dimensions_and_extreme_counts() {
        let (bytes, layout) = fixture([1, 1], [b"", b""]);
        let mut changed = bytes.clone();
        changed[0] = b'X';
        assert_eq!(
            LandscapeRecord::parse(&changed),
            Err(LandscapeError::WrongSignature)
        );
        for length in [0, 8, FIXED_HEADER_BYTES - 1] {
            let mut changed = bytes.clone();
            set_declared_length(&mut changed, length);
            assert_eq!(
                LandscapeRecord::parse(&changed),
                Err(LandscapeError::InvalidDeclaredLength(length))
            );
        }
        for length in [MAX_LANDSCAPE_BYTES + 1, u32::MAX as usize] {
            let mut changed = bytes.clone();
            set_declared_length(&mut changed, length);
            assert_eq!(
                LandscapeRecord::parse(&changed),
                Err(LandscapeError::RecordTooLarge(length))
            );
        }
        for (offset, value) in [(8, 0_u32), (8, u32::MAX), (12, 0), (12, u32::MAX)] {
            let mut changed = bytes.clone();
            changed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(matches!(
                LandscapeRecord::parse(&changed),
                Err(LandscapeError::UnsupportedDimensions { .. })
            ));
        }
        for (array, offset) in [(0, 20), (1, layout.second_count)] {
            for count in [33_u32, u32::MAX] {
                let mut changed = bytes.clone();
                changed[offset..offset + 4].copy_from_slice(&count.to_le_bytes());
                assert_eq!(
                    LandscapeRecord::parse(&changed),
                    Err(LandscapeError::ExcessiveRecordCount { array, count })
                );
            }
        }
    }

    #[test]
    fn rejects_each_malformed_embedded_image_at_its_own_boundary() {
        let (bytes, layout) = fixture([0, 0], [b"", b""]);
        for index in 0..4 {
            let offset = layout.images[index];
            let mut changed = bytes.clone();
            changed[offset] = b'X';
            assert!(
                matches!(LandscapeRecord::parse(&changed), Err(LandscapeError::Image { index: found, offset: start, error: ImageRecordError::WrongSignature }) if found == index && start == offset)
            );
            let declared = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            for altered in [8, declared - 1, declared + 1, u32::MAX] {
                let mut changed = bytes.clone();
                changed[offset + 4..offset + 8].copy_from_slice(&altered.to_le_bytes());
                assert!(
                    matches!(LandscapeRecord::parse(&changed), Err(LandscapeError::Image { index: found, .. }) if found == index)
                );
            }
        }
    }

    #[test]
    fn rejects_truncated_arrays_names_and_unclaimed_declared_bytes() {
        let (bytes, layout) = fixture([2, 2], [b"first", b"second"]);
        for boundary in [layout.first_records + 15, layout.second_records + 15] {
            let mut changed = bytes[..boundary].to_vec();
            set_declared_length(&mut changed, boundary);
            assert!(matches!(
                LandscapeRecord::parse(&changed),
                Err(LandscapeError::Truncated(_))
            ));
        }
        for offset in layout.names {
            let mut changed = bytes.clone();
            changed[offset] = 255;
            assert!(matches!(
                LandscapeRecord::parse(&changed),
                Err(LandscapeError::Truncated(_))
            ));
        }
        let mut changed = bytes.clone();
        changed.push(0);
        let length = changed.len();
        set_declared_length(&mut changed, length);
        assert_eq!(
            LandscapeRecord::parse(&changed),
            Err(LandscapeError::LengthMismatch {
                declared: length,
                parsed: bytes.len()
            })
        );
    }
}
