//! Borrowed IMG records and the existing standalone, unpaletted mono API.
//!
//! Field locations and row lengths come from Landgen's image writer at
//! 0x4023c0 and controlled /preview outputs. The original reader at 0x43e2a0
//! identifies byte 8 as an empty embedded-name terminator. Its 1-bit accessor
//! at 0x416a60 establishes least-significant-bit-first storage within bytes.
//! The general reader accepts exactly the observed 1/8-bit depths and optional
//! compact palette flag; pixel orientation and palette remapping remain separate.

use crate::{ReadError, Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    Truncated(ReadError),
    WrongSignature,
    UnsupportedVariant {
        byte_8: u8,
        depth_field: u16,
    },
    ZeroDimension,
    RecordTooLarge(usize),
    LengthMismatch {
        declared: usize,
        expected: usize,
        actual: usize,
    },
}

debug_error!(
    ImageError,
    "invalid or unsupported monochrome IMG",
    Truncated
);

pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
/// The original reader has a 128-byte name buffer, including the terminator.
pub const MAX_IMAGE_NAME_BYTES: usize = 127;
/// Compact palettes exclude the reserved stored index zero in the writer.
pub const MAX_PALETTE_ENTRIES: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRecordError {
    Truncated(ReadError),
    WrongSignature,
    InvalidDeclaredLength(usize),
    RecordTooLarge(usize),
    UnterminatedOrExcessiveName,
    UnsupportedDepthField(u16),
    ExcessivePaletteCount(u16),
    ZeroDimension,
    ArithmeticOverflow,
    LengthMismatch { declared: usize, expected: usize },
    TrailingBytes(usize),
}

debug_error!(
    ImageRecordError,
    "invalid or unsupported IMG record",
    Truncated
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageDepth {
    Mono1,
    Indexed8,
}

impl ImageDepth {
    pub fn bits(self) -> u16 {
        match self {
            Self::Mono1 => 1,
            Self::Indexed8 => 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette<'a> {
    pub entry_count: u16,
    /// Compact palette triplets in stored order, without renderer remapping.
    pub rgb_triplets: &'a [u8],
}

impl Palette<'_> {
    pub fn len(&self) -> usize {
        usize::from(self.entry_count)
    }

    pub fn is_empty(&self) -> bool {
        self.entry_count == 0
    }

    fn metadata_is_valid(&self) -> bool {
        self.len() <= MAX_PALETTE_ENTRIES
            && self.len().checked_mul(3) == Some(self.rgb_triplets.len())
    }

    /// Read a zero-based raw triplet ordinal, not a stored pixel index.
    pub fn rgb_at(&self, ordinal: usize) -> Option<[u8; 3]> {
        if !self.metadata_is_valid() || ordinal >= self.len() {
            return None;
        }
        let offset = ordinal.checked_mul(3)?;
        let triplet = self.rgb_triplets.get(offset..offset.checked_add(3)?)?;
        Some([triplet[0], triplet[1], triplet[2]])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRecord<'a> {
    /// Raw embedded name bytes, excluding NUL; encoding is not assumed.
    pub name: &'a [u8],
    pub depth: ImageDepth,
    pub depth_field: u16,
    /// None means no palette flag; Some(empty) preserves a flagged zero count.
    pub palette: Option<Palette<'a>>,
    pub width: u16,
    pub height: u16,
    /// Packed on-disk row width; original in-memory alignment is not inserted.
    pub row_bytes: usize,
    pub rows: &'a [u8],
}

impl<'a> ImageRecord<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ImageRecordError> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(ImageRecordError::RecordTooLarge(bytes.len()));
        }
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(ImageRecordError::TrailingBytes(suffix.len()));
        }
        Ok(record)
    }

    /// Parse one bounded declared record, borrowing the untouched stream suffix.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), ImageRecordError> {
        let mut prefix = Reader::new(bytes);
        if prefix.take(4)? != b"IMG\x1a" {
            return Err(ImageRecordError::WrongSignature);
        }
        let declared = prefix.u32_le()? as usize;
        if declared > MAX_IMAGE_BYTES {
            return Err(ImageRecordError::RecordTooLarge(declared));
        }
        if declared < 15 {
            return Err(ImageRecordError::InvalidDeclaredLength(declared));
        }
        let record =
            bytes
                .get(..declared)
                .ok_or(ImageRecordError::Truncated(ReadError::Truncated {
                    offset: 8,
                    requested: declared - 8,
                    remaining: bytes.len() - 8,
                }))?;
        let mut reader = Reader::new(record);
        reader.take(8)?;
        let name_length = crate::record_name_length(record, MAX_IMAGE_NAME_BYTES)
            .ok_or(ImageRecordError::UnterminatedOrExcessiveName)?;
        let name = reader.take(name_length)?;
        reader.take(1)?;
        let depth_field = reader.u16_le()?;
        let depth = match depth_field {
            0x0001 | 0x8001 => ImageDepth::Mono1,
            0x0008 | 0x8008 => ImageDepth::Indexed8,
            _ => return Err(ImageRecordError::UnsupportedDepthField(depth_field)),
        };
        let palette = if depth_field & 0x8000 != 0 {
            let entry_count = reader.u16_le()?;
            if usize::from(entry_count) > MAX_PALETTE_ENTRIES {
                return Err(ImageRecordError::ExcessivePaletteCount(entry_count));
            }
            let bytes = usize::from(entry_count)
                .checked_mul(3)
                .ok_or(ImageRecordError::ArithmeticOverflow)?;
            Some(Palette {
                entry_count,
                rgb_triplets: reader.take(bytes)?,
            })
        } else {
            None
        };
        let width = reader.u16_le()?;
        let height = reader.u16_le()?;
        if width == 0 || height == 0 {
            return Err(ImageRecordError::ZeroDimension);
        }
        let row_bytes = usize::from(width)
            .checked_mul(usize::from(depth.bits()))
            .and_then(|bits| bits.checked_add(7))
            .ok_or(ImageRecordError::ArithmeticOverflow)?
            / 8;
        let payload = row_bytes
            .checked_mul(usize::from(height))
            .ok_or(ImageRecordError::ArithmeticOverflow)?;
        let expected = reader
            .position()
            .checked_add(payload)
            .ok_or(ImageRecordError::ArithmeticOverflow)?;
        if expected > MAX_IMAGE_BYTES {
            return Err(ImageRecordError::RecordTooLarge(expected));
        }
        if declared != expected {
            return Err(ImageRecordError::LengthMismatch { declared, expected });
        }
        let rows = reader.take(payload)?;
        Ok((
            Self {
                name,
                depth,
                depth_field,
                palette,
                width,
                height,
                row_bytes,
                rows,
            },
            &bytes[declared..],
        ))
    }

    fn metadata_is_valid(&self) -> bool {
        let expected_field = self.depth.bits() | if self.palette.is_some() { 0x8000 } else { 0 };
        let expected_row = usize::from(self.width)
            .checked_mul(usize::from(self.depth.bits()))
            .and_then(|bits| bits.checked_add(7))
            .map(|bits| bits / 8);
        let expected_payload = self.row_bytes.checked_mul(usize::from(self.height));
        let header_bytes = 15_usize.checked_add(self.name.len()).and_then(|bytes| {
            let palette_bytes = self.palette.as_ref().map_or(Some(0), |palette| {
                palette
                    .len()
                    .checked_mul(3)
                    .and_then(|bytes| bytes.checked_add(2))
            })?;
            bytes.checked_add(palette_bytes)
        });
        let record_bytes = header_bytes.and_then(|header| expected_payload?.checked_add(header));
        self.width != 0
            && self.height != 0
            && self.name.len() <= MAX_IMAGE_NAME_BYTES
            && !self.name.contains(&0)
            && self.depth_field == expected_field
            && self.palette.as_ref().is_none_or(Palette::metadata_is_valid)
            && expected_row == Some(self.row_bytes)
            && expected_payload == Some(self.rows.len())
            && record_bytes.is_some_and(|bytes| bytes <= MAX_IMAGE_BYTES)
    }

    pub fn row_at(&self, y: u16) -> Option<&'a [u8]> {
        if !self.metadata_is_valid() || y >= self.height {
            return None;
        }
        let start = usize::from(y).checked_mul(self.row_bytes)?;
        self.rows.get(start..start.checked_add(self.row_bytes)?)
    }

    /// Read a stored 1-bit value; screen orientation and color are not inferred.
    pub fn bit_at(&self, x: u16, y: u16) -> Option<bool> {
        if self.depth != ImageDepth::Mono1 || x >= self.width {
            return None;
        }
        let byte = *self.row_at(y)?.get(usize::from(x) / 8)?;
        Some((byte >> (x & 7)) & 1 != 0)
    }

    /// Read a stored 8-bit index; it is not an RGB color or global palette slot.
    pub fn index_at(&self, x: u16, y: u16) -> Option<u8> {
        if self.depth != ImageDepth::Indexed8 || x >= self.width {
            return None;
        }
        self.row_at(y)?.get(usize::from(x)).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoImage<'a> {
    pub width: u16,
    pub height: u16,
    pub row_bytes: usize,
    /// Original packed rows; screen orientation and color interpretation remain unverified.
    pub rows: &'a [u8],
}

impl<'a> MonoImage<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ImageError> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(ImageError::RecordTooLarge(bytes.len()));
        }
        let mut reader = Reader::new(bytes);
        if reader.take(4)? != b"IMG\x1a" {
            return Err(ImageError::WrongSignature);
        }
        let declared = reader.u32_le()? as usize;
        let byte_8 = reader.take(1)?[0];
        let depth_field = reader.u16_le()?;
        if byte_8 != 0 || depth_field != 1 {
            return Err(ImageError::UnsupportedVariant {
                byte_8,
                depth_field,
            });
        }
        let width = reader.u16_le()?;
        let height = reader.u16_le()?;
        if width == 0 || height == 0 {
            return Err(ImageError::ZeroDimension);
        }
        // u16 dimensions bound this arithmetic below 2^30 on 32/64-bit hosts.
        let row_bytes = usize::from(width).div_ceil(8);
        let payload_bytes = row_bytes * usize::from(height);
        let expected = 15 + payload_bytes;
        if expected > MAX_IMAGE_BYTES {
            return Err(ImageError::RecordTooLarge(expected));
        }
        if declared != expected || bytes.len() != expected {
            return Err(ImageError::LengthMismatch {
                declared,
                expected,
                actual: bytes.len(),
            });
        }
        let rows = reader.take(payload_bytes)?;
        Ok(Self {
            width,
            height,
            row_bytes,
            rows,
        })
    }

    /// Read one stored bit using the original accessor's byte/bit indexing.
    ///
    /// The original accessor returns zero outside its clipping rectangle. This
    /// safe import API returns `None` outside the parsed dimensions instead.
    /// Storage coordinates do not imply screen orientation or collision meaning.
    pub fn bit_at(&self, x: u16, y: u16) -> Option<bool> {
        let expected_row = usize::from(self.width).div_ceil(8);
        let payload = expected_row.checked_mul(usize::from(self.height));
        if self.width == 0
            || self.height == 0
            || self.row_bytes != expected_row
            || payload != Some(self.rows.len())
            || payload
                .and_then(|bytes| bytes.checked_add(15))
                .is_none_or(|bytes| bytes > MAX_IMAGE_BYTES)
            || x >= self.width
            || y >= self.height
        {
            return None;
        }
        let row = usize::from(y).checked_mul(self.row_bytes)?;
        let offset = row.checked_add(usize::from(x) / 8)?;
        let byte = *self.rows.get(offset)?;
        Some((byte >> (x & 7)) & 1 != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u16, height: u16) -> Vec<u8> {
        let size = 15 + usize::from(width).div_ceil(8) * usize::from(height);
        let mut bytes = b"IMG\x1a".to_vec();
        bytes.extend_from_slice(&(size as u32).to_le_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&width.to_le_bytes());
        bytes.extend_from_slice(&height.to_le_bytes());
        bytes.resize(size, 0xA5);
        bytes
    }

    #[test]
    fn handles_non_byte_aligned_rows_without_repacking() {
        let bytes = image(9, 3);
        let parsed = MonoImage::parse(&bytes).unwrap();
        assert_eq!((parsed.width, parsed.height, parsed.row_bytes), (9, 3, 2));
        assert_eq!(parsed.rows, &[0xA5; 6]);
        assert_eq!(parsed.rows.as_ptr(), bytes[15..].as_ptr());
    }

    #[test]
    fn reads_lsb_first_bits_without_crossing_packed_row_boundaries() {
        let mut bytes = image(9, 2);
        bytes[15..].copy_from_slice(&[0x01, 0x01, 0x80, 0x00]);
        let parsed = MonoImage::parse(&bytes).unwrap();
        assert_eq!(parsed.bit_at(0, 0), Some(true));
        assert_eq!(parsed.bit_at(7, 0), Some(false));
        assert_eq!(parsed.bit_at(8, 0), Some(true));
        assert_eq!(parsed.bit_at(0, 1), Some(false));
        assert_eq!(parsed.bit_at(7, 1), Some(true));
        assert_eq!(parsed.bit_at(8, 1), Some(false));
        assert_eq!(parsed.bit_at(9, 0), None);
        assert_eq!(parsed.bit_at(0, 2), None);
        assert_eq!(parsed.bit_at(u16::MAX, u16::MAX), None);
    }

    #[test]
    fn rejects_inconsistent_public_row_metadata_without_panicking() {
        let image = MonoImage {
            width: 16,
            height: 3,
            row_bytes: usize::MAX,
            rows: &[],
        };
        assert_eq!(image.bit_at(0, 0), None);
        assert_eq!(image.bit_at(8, 1), None);
        assert_eq!(image.bit_at(0, 2), None);
    }

    #[test]
    fn rejects_every_truncated_header() {
        let bytes = image(8, 1);
        for length in 0..15 {
            assert!(matches!(
                MonoImage::parse(&bytes[..length]),
                Err(ImageError::Truncated(_))
            ));
        }
    }

    #[test]
    fn rejects_truncated_and_trailing_payloads() {
        let mut bytes = image(8, 1);
        assert!(matches!(
            MonoImage::parse(&bytes[..15]),
            Err(ImageError::LengthMismatch { .. })
        ));
        bytes.push(0);
        assert!(matches!(
            MonoImage::parse(&bytes),
            Err(ImageError::LengthMismatch { .. })
        ));
    }

    #[test]
    fn rejects_inconsistent_declared_size() {
        let mut bytes = image(8, 1);
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            MonoImage::parse(&bytes),
            Err(ImageError::LengthMismatch { .. })
        ));
    }

    #[test]
    fn rejects_unrecovered_palette_and_flag_variants() {
        let mut bytes = image(8, 1);
        bytes[9..11].copy_from_slice(&0x8008_u16.to_le_bytes());
        assert!(matches!(
            MonoImage::parse(&bytes),
            Err(ImageError::UnsupportedVariant { .. })
        ));
        bytes[9..11].copy_from_slice(&1_u16.to_le_bytes());
        bytes[8] = 1;
        assert!(matches!(
            MonoImage::parse(&bytes),
            Err(ImageError::UnsupportedVariant { .. })
        ));
    }

    #[test]
    fn rejects_zero_and_impossible_large_dimensions() {
        assert_eq!(
            MonoImage::parse(&image(0, 1)),
            Err(ImageError::ZeroDimension)
        );
        let mut bytes = image(8, 1);
        bytes[11..15].fill(0xFF);
        assert_eq!(
            MonoImage::parse(&bytes),
            Err(ImageError::RecordTooLarge(
                15 + 8192 * usize::from(u16::MAX)
            ))
        );
    }
}

#[cfg(test)]
mod record_tests {
    use super::*;

    fn record(
        name: &[u8],
        depth: u16,
        palette: Option<&[[u8; 3]]>,
        width: u16,
        height: u16,
        rows: &[u8],
    ) -> Vec<u8> {
        let mut bytes = b"IMG\x1a\0\0\0\0".to_vec();
        bytes.extend_from_slice(name);
        bytes.push(0);
        bytes.extend_from_slice(&depth.to_le_bytes());
        if let Some(palette) = palette {
            bytes.extend_from_slice(&(palette.len() as u16).to_le_bytes());
            for triplet in palette {
                bytes.extend_from_slice(triplet);
            }
        }
        bytes.extend_from_slice(&width.to_le_bytes());
        bytes.extend_from_slice(&height.to_le_bytes());
        bytes.extend_from_slice(rows);
        let length = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        bytes
    }

    #[test]
    fn borrows_raw_named_indexed_rows_and_compact_palette() {
        let palette = [[10, 20, 30], [40, 50, 60]];
        let bytes = record(b"raw\xff", 0x8008, Some(&palette), 2, 2, &[0, 1, 2, 255]);
        let image = ImageRecord::parse(&bytes).unwrap();
        assert_eq!(image.name, b"raw\xff");
        assert_eq!(image.name.as_ptr(), bytes[8..].as_ptr());
        assert_eq!(image.depth, ImageDepth::Indexed8);
        assert_eq!((image.width, image.height, image.row_bytes), (2, 2, 2));
        assert_eq!(image.rows, &[0, 1, 2, 255]);
        assert_eq!(image.rows.as_ptr(), bytes[bytes.len() - 4..].as_ptr());
        let palette = image.palette.as_ref().unwrap();
        assert_eq!(palette.rgb_triplets.as_ptr(), bytes[17..].as_ptr());
        assert_eq!(palette.len(), 2);
        assert_eq!(image.index_at(0, 0), Some(0));
        assert_eq!(image.index_at(1, 1), Some(255));
        assert_eq!(image.index_at(2, 0), None);
        assert_eq!(image.index_at(0, 2), None);
        assert_eq!(image.bit_at(0, 0), None);
        assert_eq!(palette.rgb_at(0), Some([10, 20, 30]));
        assert_eq!(palette.rgb_at(1), Some([40, 50, 60]));
        assert_eq!(palette.rgb_at(2), None);
        assert_eq!(palette.rgb_at(usize::MAX), None);
    }

    #[test]
    fn distinguishes_absent_and_explicit_empty_palettes() {
        let absent = record(b"", 8, None, 1, 1, &[200]);
        let empty = record(b"", 0x8008, Some(&[]), 1, 1, &[200]);
        let absent = ImageRecord::parse(&absent).unwrap();
        let empty = ImageRecord::parse(&empty).unwrap();
        assert!(absent.palette.is_none());
        assert!(empty.palette.as_ref().unwrap().is_empty());
        assert_eq!(empty.palette.as_ref().unwrap().rgb_at(0), None);
        assert_eq!(absent.index_at(0, 0), Some(200));
        assert_eq!(empty.index_at(0, 0), Some(200));
    }

    #[test]
    fn reads_packed_mono_rows_without_memory_stride_padding() {
        for field in [1, 0x8001] {
            let palette: Option<&[[u8; 3]]> = if field == 1 { None } else { Some(&[]) };
            let bytes = record(b"mask", field, palette, 9, 2, &[1, 1, 128, 0]);
            let image = ImageRecord::parse(&bytes).unwrap();
            assert_eq!(image.row_bytes, 2);
            assert_eq!(image.row_at(0), Some([1, 1].as_slice()));
            assert_eq!(image.row_at(1), Some([128, 0].as_slice()));
            assert_eq!(image.bit_at(0, 0), Some(true));
            assert_eq!(image.bit_at(8, 0), Some(true));
            assert_eq!(image.bit_at(7, 1), Some(true));
            assert_eq!(image.bit_at(8, 1), Some(false));
            assert_eq!(image.bit_at(9, 0), None);
            assert_eq!(image.index_at(0, 0), None);
        }
    }

    #[test]
    fn parses_sequential_records_and_leaves_suffix_untouched() {
        let first = record(b"one", 1, None, 8, 1, &[1]);
        let second = record(b"two", 8, None, 1, 1, &[17]);
        let mut stream = first.clone();
        stream.extend_from_slice(&second);
        stream.extend_from_slice(b"tail");
        let (image, suffix) = ImageRecord::parse_prefix(&stream).unwrap();
        assert_eq!(image.name, b"one");
        assert_eq!(suffix.as_ptr(), stream[first.len()..].as_ptr());
        let (image, suffix) = ImageRecord::parse_prefix(suffix).unwrap();
        assert_eq!(image.index_at(0, 0), Some(17));
        assert_eq!(suffix, b"tail");
        assert!(matches!(
            ImageRecord::parse(&stream),
            Err(ImageRecordError::TrailingBytes(_))
        ));
        let mut short_record = first.clone();
        short_record[4..8].copy_from_slice(&15_u32.to_le_bytes());
        short_record.extend_from_slice(&second);
        assert!(ImageRecord::parse_prefix(&short_record).is_err());
    }

    #[test]
    fn rejects_every_truncated_record_and_unexplained_record_padding() {
        let bytes = record(b"named", 0x8008, Some(&[[1, 2, 3]]), 2, 2, &[1; 4]);
        for end in 0..bytes.len() {
            assert!(
                ImageRecord::parse_prefix(&bytes[..end]).is_err(),
                "prefix {end}"
            );
        }
        let mut padded = bytes;
        padded.push(0);
        let length = padded.len() as u32;
        padded[4..8].copy_from_slice(&length.to_le_bytes());
        assert!(matches!(
            ImageRecord::parse(&padded),
            Err(ImageRecordError::LengthMismatch { .. })
        ));
    }

    #[test]
    fn enforces_name_palette_and_declared_size_limits() {
        let longest = vec![b'n'; MAX_IMAGE_NAME_BYTES];
        assert!(ImageRecord::parse(&record(&longest, 8, None, 1, 1, &[1])).is_ok());
        let excessive = vec![b'n'; MAX_IMAGE_NAME_BYTES + 1];
        assert_eq!(
            ImageRecord::parse(&record(&excessive, 8, None, 1, 1, &[1])),
            Err(ImageRecordError::UnterminatedOrExcessiveName)
        );
        let palette = vec![[1, 2, 3]; MAX_PALETTE_ENTRIES + 1];
        assert_eq!(
            ImageRecord::parse(&record(b"", 0x8008, Some(&palette), 1, 1, &[1])),
            Err(ImageRecordError::ExcessivePaletteCount(256))
        );
        let mut bytes = record(b"", 8, None, 1, 1, &[1]);
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            ImageRecord::parse_prefix(&bytes),
            Err(ImageRecordError::RecordTooLarge(_))
        ));
        bytes[4..8].copy_from_slice(&14_u32.to_le_bytes());
        assert_eq!(
            ImageRecord::parse_prefix(&bytes),
            Err(ImageRecordError::InvalidDeclaredLength(14))
        );
    }

    #[test]
    fn rejects_unobserved_flags_zero_dimensions_and_oversized_geometry() {
        for field in [0, 2, 4, 16, 0x0108, 0x4008, 0x8108] {
            assert!(matches!(
                ImageRecord::parse(&record(b"", field, None, 1, 1, &[1])),
                Err(ImageRecordError::UnsupportedDepthField(_))
            ));
        }
        assert_eq!(
            ImageRecord::parse(&record(b"", 8, None, 0, 1, &[])),
            Err(ImageRecordError::ZeroDimension)
        );
        assert!(matches!(
            ImageRecord::parse(&record(b"", 8, None, u16::MAX, u16::MAX, &[])),
            Err(ImageRecordError::RecordTooLarge(_)) | Err(ImageRecordError::ArithmeticOverflow)
        ));
    }

    #[test]
    fn malformed_public_metadata_never_wraps_or_crosses_rows() {
        let bytes = record(b"", 0x8008, Some(&[[1, 2, 3]]), 2, 1, &[1, 0]);
        let valid = ImageRecord::parse(&bytes).unwrap();
        let mut invalid = valid.clone();
        invalid.row_bytes = usize::MAX;
        assert_eq!(invalid.index_at(0, 0), None);
        assert_eq!(invalid.row_at(0), None);
        let mut invalid = valid.clone();
        invalid.rows = &[1];
        assert_eq!(invalid.index_at(0, 0), None);
        let mut invalid = valid.clone();
        invalid.depth_field = 8;
        assert_eq!(invalid.index_at(0, 0), None);
        let mut invalid = valid;
        invalid.palette.as_mut().unwrap().rgb_triplets = &[1, 2];
        assert_eq!(invalid.palette.as_ref().unwrap().rgb_at(0), None);
        assert_eq!(invalid.palette.as_ref().unwrap().rgb_at(usize::MAX), None);
        let palette = Palette {
            entry_count: u16::MAX,
            rgb_triplets: &[],
        };
        assert_eq!(palette.rgb_at(0), None);
    }
}
