//! Borrowed plain-row SPR class selected by original load flag `0x200000`.
//!
//! Original reader `0x454990` reads tight frame rows after the entire directory.
//! Its remapper touches only complete four-byte groups in each row. This is a
//! separate representation from the ordinary packed `0xc008` sprite profile.

use crate::image::Palette;
use crate::sprite_layout::read_frame;
use crate::{ReadError, Reader};

pub const SUPPORTED_THEME_SPRITE_MARKER: u16 = 0x8008;
pub const MAX_THEME_SPRITE_NAME_BYTES: usize = 31;
pub const MAX_THEME_SPRITE_FRAMES: usize = 256;
pub const MAX_THEME_SPRITE_AXIS: usize = 4096;
pub const MAX_THEME_SPRITE_FRAME_PIXELS: usize = 4 * 1024 * 1024;
pub const MAX_THEME_SPRITE_BYTES: usize = 16 * 1024 * 1024;
const FRAME_RECORD_BYTES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlainThemeSpriteError {
    Truncated(ReadError),
    WrongSignature,
    InvalidDeclaredLength(usize),
    RecordTooLarge(usize),
    TrailingBytes(usize),
    UnterminatedOrExcessiveName,
    UnsupportedMarker(u16),
    ExcessivePaletteCount(u16),
    NegativeFrameCount(i16),
    ExcessiveFrameCount(u16),
    NegativeExtent { frame: usize },
    UnsafeNarrowFrame { frame: usize, width: usize },
    AxisLimit { frame: Option<usize> },
    FramePixelLimit { frame: usize },
    TotalPixelLimit,
    ArithmeticOverflow,
    PixelLengthMismatch { declared: usize, expected: usize },
}

debug_error!(
    PlainThemeSpriteError,
    "invalid or unsupported plain theme SPR",
    Truncated
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlainThemeAggregate {
    pub word: u32,
    pub flags: u16,
    pub width: u16,
    pub height: u16,
    pub frame_count: u16,
}

/// Frame records share the ordinary SPR layout; the original plain reader
/// consumes the word but does not use it as a file offset.
pub use crate::sprite_layout::SpriteFrameRecord as PlainThemeFrameRecord;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainThemeSprite<'a> {
    name: &'a [u8],
    marker: u16,
    palette: Palette<'a>,
    aggregate: PlainThemeAggregate,
    frame_records: &'a [u8],
    blob: &'a [u8],
}

impl<'a> PlainThemeSprite<'a> {
    /// Accept one exactly owned record; no allocation or pixel remapping.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, PlainThemeSpriteError> {
        let (sprite, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(PlainThemeSpriteError::TrailingBytes(suffix.len()));
        }
        Ok(sprite)
    }

    /// Accept the declared record and return the caller's untouched suffix.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), PlainThemeSpriteError> {
        let mut header = Reader::new(bytes);
        if header.take(4)? != b"SPR\x1a" {
            return Err(PlainThemeSpriteError::WrongSignature);
        }
        let declared = header.u32_le()? as usize;
        if declared < 8 {
            return Err(PlainThemeSpriteError::InvalidDeclaredLength(declared));
        }
        if declared > MAX_THEME_SPRITE_BYTES {
            return Err(PlainThemeSpriteError::RecordTooLarge(declared));
        }
        let mut outer = Reader::new(bytes);
        let record = outer.take(declared)?;
        let suffix = outer.take(outer.remaining())?;
        let mut reader = Reader::new(record);
        reader.take(8)?;
        let name_length = crate::record_name_length(record, MAX_THEME_SPRITE_NAME_BYTES)
            .ok_or(PlainThemeSpriteError::UnterminatedOrExcessiveName)?;
        let name = reader.take(name_length)?;
        reader.take(1)?;
        let marker = reader.u16_le()?;
        if marker != SUPPORTED_THEME_SPRITE_MARKER {
            return Err(PlainThemeSpriteError::UnsupportedMarker(marker));
        }
        let palette_entries = reader.u16_le()?;
        if palette_entries > 255 {
            return Err(PlainThemeSpriteError::ExcessivePaletteCount(
                palette_entries,
            ));
        }
        let palette = Palette {
            entry_count: palette_entries,
            rgb_triplets: reader.take(usize::from(palette_entries) * 3)?,
        };
        let aggregate = PlainThemeAggregate {
            word: reader.u32_le()?,
            flags: reader.u16_le()?,
            width: reader.u16_le()?,
            height: reader.u16_le()?,
            frame_count: reader.u16_le()?,
        };
        let signed_count = aggregate.frame_count as i16;
        if signed_count < 0 {
            return Err(PlainThemeSpriteError::NegativeFrameCount(signed_count));
        }
        if usize::from(aggregate.frame_count) > MAX_THEME_SPRITE_FRAMES {
            return Err(PlainThemeSpriteError::ExcessiveFrameCount(
                aggregate.frame_count,
            ));
        }
        if usize::from(aggregate.width) > MAX_THEME_SPRITE_AXIS
            || usize::from(aggregate.height) > MAX_THEME_SPRITE_AXIS
        {
            return Err(PlainThemeSpriteError::AxisLimit { frame: None });
        }
        let frame_records = reader.take(usize::from(aggregate.frame_count) * FRAME_RECORD_BYTES)?;
        let mut total = 0_usize;
        for (index, raw) in frame_records
            .as_chunks::<FRAME_RECORD_BYTES>()
            .0
            .iter()
            .enumerate()
        {
            let frame = read_frame(raw);
            let (width, height) = checked_extent(frame, index)?;
            let area = width
                .checked_mul(height)
                .ok_or(PlainThemeSpriteError::ArithmeticOverflow)?;
            if area > MAX_THEME_SPRITE_FRAME_PIXELS {
                return Err(PlainThemeSpriteError::FramePixelLimit { frame: index });
            }
            total = total
                .checked_add(area)
                .ok_or(PlainThemeSpriteError::ArithmeticOverflow)?;
            if total > MAX_THEME_SPRITE_BYTES {
                return Err(PlainThemeSpriteError::TotalPixelLimit);
            }
        }
        let expected = reader
            .position()
            .checked_add(total)
            .ok_or(PlainThemeSpriteError::ArithmeticOverflow)?;
        if expected != declared {
            return Err(PlainThemeSpriteError::PixelLengthMismatch { declared, expected });
        }
        let blob = reader.take(total)?;
        Ok((
            Self {
                name,
                marker,
                palette,
                aggregate,
                frame_records,
                blob,
            },
            suffix,
        ))
    }

    pub fn name(&self) -> &'a [u8] {
        self.name
    }

    pub fn marker(&self) -> u16 {
        self.marker
    }

    pub fn palette(&self) -> &Palette<'a> {
        &self.palette
    }

    pub fn aggregate(&self) -> PlainThemeAggregate {
        self.aggregate
    }

    pub fn frame_records(&self) -> &'a [u8] {
        self.frame_records
    }

    pub fn blob(&self) -> &'a [u8] {
        self.blob
    }

    /// Borrow tight rows in directory order. Zero-area frames consume no bytes.
    pub fn frames(&self) -> impl ExactSizeIterator<Item = PlainThemeFrame<'a>> + '_ {
        let mut remaining = self.blob;
        self.frame_records
            .as_chunks::<FRAME_RECORD_BYTES>()
            .0
            .iter()
            .map(move |raw| {
                let record = read_frame(raw);
                let (width, height) = record.extent();
                let (width, height) = (width as u16, height as u16);
                let length = usize::from(width) * usize::from(height);
                let (rows, rest) = remaining.split_at(length);
                remaining = rest;
                PlainThemeFrame {
                    record,
                    width,
                    height,
                    rows,
                }
            })
    }

    /// Bounded scan of at most 256 records; no heap cache or external pointer.
    pub fn frame(&self, index: usize) -> Option<PlainThemeFrame<'a>> {
        if index >= usize::from(self.aggregate.frame_count) {
            return None;
        }
        self.frames().nth(index)
    }
}

fn checked_extent(
    record: PlainThemeFrameRecord,
    frame: usize,
) -> Result<(usize, usize), PlainThemeSpriteError> {
    let (width, height) = record.extent();
    if width < 0 || height < 0 {
        return Err(PlainThemeSpriteError::NegativeExtent { frame });
    }
    let (width, height) = (width as usize, height as usize);
    if height != 0 && (1..4).contains(&width) {
        return Err(PlainThemeSpriteError::UnsafeNarrowFrame { frame, width });
    }
    if width > MAX_THEME_SPRITE_AXIS || height > MAX_THEME_SPRITE_AXIS {
        return Err(PlainThemeSpriteError::AxisLimit { frame: Some(frame) });
    }
    Ok((width, height))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlainThemeFrame<'a> {
    record: PlainThemeFrameRecord,
    width: u16,
    height: u16,
    rows: &'a [u8],
}

impl<'a> PlainThemeFrame<'a> {
    pub fn record(&self) -> PlainThemeFrameRecord {
        self.record
    }

    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    pub fn row_bytes(&self) -> usize {
        usize::from(self.width)
    }

    pub fn rows(&self) -> &'a [u8] {
        self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::Spr;

    fn rectangle(word: u32, left: i16, top: i16, width: i16, height: i16) -> PlainThemeFrameRecord {
        PlainThemeFrameRecord {
            word,
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn fixture(
        name: &[u8],
        palette_entries: u16,
        frames: &[PlainThemeFrameRecord],
        rows: &[u8],
    ) -> Vec<u8> {
        let palette: Vec<u8> = (0..palette_entries)
            .flat_map(|entry| [entry as u8, 0x12, 0x34])
            .collect();
        Spr::new(name, SUPPORTED_THEME_SPRITE_MARKER, &palette)
            .frames(0xdeadbeef, [0x1234, 61, 59], frames)
            .finish(rows)
    }

    fn aggregate_offset(name: &[u8], palette_entries: u16) -> usize {
        8 + name.len() + 1 + 2 + 2 + usize::from(palette_entries) * 3
    }

    #[test]
    fn borrows_directory_and_tight_rows_without_seeking_ignored_words() {
        let first = rectangle(u32::MAX, -7, -3, 4, 2);
        let empty = rectangle(0x87654321, 10, 20, 0, 3);
        let rows = [0, 1, 2, 1, 2, 1, 0, 2];
        let bytes = fixture(b"Plain", 2, &[first, empty], &rows);
        let sprite = PlainThemeSprite::parse(&bytes).unwrap();
        assert_eq!(sprite.name(), b"Plain");
        assert_eq!(sprite.marker(), 0x8008);
        assert_eq!(sprite.palette().entry_count, 2);
        assert_eq!(
            sprite.aggregate(),
            PlainThemeAggregate {
                word: 0xdeadbeef,
                flags: 0x1234,
                width: 61,
                height: 59,
                frame_count: 2,
            }
        );
        assert_eq!(sprite.frame_records().len(), 24);
        assert_eq!(sprite.frames().len(), 2);
        let frame = sprite.frame(0).unwrap();
        assert_eq!(frame.record(), first);
        assert_eq!(
            (frame.width(), frame.height(), frame.row_bytes()),
            (4, 2, 4)
        );
        assert_eq!(frame.rows(), rows);
        assert_eq!(
            frame.rows().as_ptr(),
            bytes[bytes.len() - rows.len()..].as_ptr()
        );
        let zero = sprite.frame(1).unwrap();
        assert_eq!(zero.record(), empty);
        assert!(zero.rows().is_empty());
        assert!(sprite.frame(2).is_none());
    }

    #[test]
    fn prefix_returns_untouched_suffix_and_exact_parse_rejects_it() {
        let mut bytes = fixture(b"P", 0, &[], &[]);
        let record_length = bytes.len();
        bytes.extend_from_slice(b"suffix");
        let (sprite, suffix) = PlainThemeSprite::parse_prefix(&bytes).unwrap();
        assert_eq!(sprite.aggregate().frame_count, 0);
        assert_eq!(suffix, b"suffix");
        assert_eq!(suffix.as_ptr(), bytes[record_length..].as_ptr());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::TrailingBytes(6))
        );
    }

    #[test]
    fn rejects_all_truncations_and_unexplained_pixel_bytes() {
        let bytes = fixture(b"P", 2, &[rectangle(0, 0, 0, 4, 1)], &[0, 1, 2, 0]);
        for end in 0..bytes.len() {
            assert!(
                PlainThemeSprite::parse(&bytes[..end]).is_err(),
                "prefix {end}"
            );
        }
        let bytes = fixture(b"P", 2, &[rectangle(0, 0, 0, 4, 1)], &[0, 1, 2]);
        assert!(matches!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::PixelLengthMismatch { .. })
        ));
        let bytes = fixture(b"P", 0, &[], &[0]);
        assert!(matches!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::PixelLengthMismatch { .. })
        ));
    }

    #[test]
    fn rejects_unsupported_headers_and_signed_or_excessive_counts() {
        assert!(PlainThemeSprite::parse(&fixture(&[b'a'; 31], 0, &[], &[])).is_ok());
        assert_eq!(
            PlainThemeSprite::parse(&fixture(&[b'a'; 32], 0, &[], &[])),
            Err(PlainThemeSpriteError::UnterminatedOrExcessiveName)
        );
        let mut bytes = fixture(b"P", 0, &[], &[]);
        bytes[10..12].copy_from_slice(&0xc008_u16.to_le_bytes());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::UnsupportedMarker(0xc008))
        );
        let bytes = fixture(b"P", 256, &[], &[]);
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::ExcessivePaletteCount(256))
        );
        let mut bytes = fixture(b"P", 0, &[], &[]);
        let count = aggregate_offset(b"P", 0) + 10;
        bytes[count..count + 2].copy_from_slice(&0xffff_u16.to_le_bytes());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::NegativeFrameCount(-1))
        );
        bytes[count..count + 2].copy_from_slice(&257_u16.to_le_bytes());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::ExcessiveFrameCount(257))
        );
    }

    #[test]
    fn rejects_negative_extents_and_defensive_geometry_budgets_without_pixel_allocation() {
        let bytes = fixture(b"P", 0, &[rectangle(0, 0, 0, -1, 0)], &[]);
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::NegativeExtent { frame: 0 })
        );
        let wide = PlainThemeFrameRecord {
            word: 0,
            left: i16::MIN,
            top: 0,
            right: i16::MAX,
            bottom: 1,
        };
        let bytes = fixture(b"P", 0, &[wide], &[]);
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::AxisLimit { frame: Some(0) })
        );
        let bytes = fixture(b"P", 0, &[rectangle(0, 0, 0, 4096, 1025)], &[]);
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::FramePixelLimit { frame: 0 })
        );
        let bytes = fixture(b"P", 0, &[rectangle(0, 0, 0, 4096, 1024); 5], &[]);
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::TotalPixelLimit)
        );
        let mut bytes = fixture(b"P", 0, &[], &[]);
        let width = aggregate_offset(b"P", 0) + 6;
        bytes[width..width + 2].copy_from_slice(&4097_u16.to_le_bytes());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::AxisLimit { frame: None })
        );
        bytes[4..8].copy_from_slice(&(MAX_THEME_SPRITE_BYTES as u32 + 1).to_le_bytes());
        assert_eq!(
            PlainThemeSprite::parse(&bytes),
            Err(PlainThemeSpriteError::RecordTooLarge(
                MAX_THEME_SPRITE_BYTES + 1
            ))
        );
    }

    #[test]
    fn rejects_unsafe_narrow_frames() {
        for width in 1..=3 {
            let rows = [255, 254, 253];
            let bytes = fixture(
                b"P",
                0,
                &[rectangle(0, 0, 0, width, 1)],
                &rows[..width as usize],
            );
            assert_eq!(
                PlainThemeSprite::parse(&bytes),
                Err(PlainThemeSpriteError::UnsafeNarrowFrame {
                    frame: 0,
                    width: width as usize
                })
            );
            let empty = fixture(b"P", 0, &[rectangle(0, 0, 0, width, 0)], &[]);
            assert!(
                PlainThemeSprite::parse(&empty)
                    .unwrap()
                    .frame(0)
                    .unwrap()
                    .rows()
                    .is_empty()
            );
        }
    }
}
