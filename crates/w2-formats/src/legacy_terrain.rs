//! Frontend serialized terrain records, distinct from gameplay LND containers
//! and standalone IMG files. Embedded strings are narrow bytes, never paths.

use crate::{ReadError, Reader};

pub const MAX_TERRAIN_RECORD_BYTES: usize = 256 * 1024;
pub const MASK_WIDTH: u16 = 1920;
pub const MASK_HEIGHT: u16 = 696;
pub const MASK_BYTES: usize = 167_040;
pub const THUMBNAIL_BYTES: usize = 1160;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerrainImportError {
    Truncated(ReadError),
    Size,
    UnsupportedStringLength,
    UnsupportedMode(u8),
    UnsupportedMaskFlag(u8),
    UnsupportedDimensions { width: u16, height: u16 },
    ThumbnailLength,
    InvalidRun,
    TrailingBytes,
    StartHeader,
}

debug_error!(
    TerrainImportError,
    "invalid or unsupported legacy terrain import",
    Truncated
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RleThumbnail<'a> {
    bytes: &'a [u8],
    runs: &'a [u8],
}

impl<'a> RleThumbnail<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, TerrainImportError> {
        let mut reader = Reader::new(bytes);
        let encoded = reader.u32_le()? as usize;
        let decoded = reader.u32_le()? as usize;
        if decoded != THUMBNAIL_BYTES || encoded != reader.remaining() {
            return Err(TerrainImportError::ThumbnailLength);
        }
        let runs = reader.take(encoded)?;
        let result = Self { bytes, runs };
        result.visit(|_, _| {})?;
        Ok(result)
    }

    fn visit(&self, mut emit: impl FnMut(u8, usize)) -> Result<(), TerrainImportError> {
        let mut reader = Reader::new(self.runs);
        let mut output = 0;
        while reader.remaining() != 0 {
            let tag = reader.take(1)?[0];
            let count = usize::from(tag & 0x7f);
            if count == 0 || output + count > THUMBNAIL_BYTES {
                return Err(TerrainImportError::InvalidRun);
            }
            if tag & 0x80 != 0 {
                let value = reader.take(1)?[0];
                for _ in 0..count {
                    emit(value, output);
                    output += 1;
                }
            } else {
                for value in reader.take(count)? {
                    emit(*value, output);
                    output += 1;
                }
            }
        }
        if output != THUMBNAIL_BYTES {
            return Err(TerrainImportError::ThumbnailLength);
        }
        Ok(())
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
    /// Exactly 160×58 packed bits; retains the original stored byte order.
    pub fn decode(&self) -> [u8; THUMBNAIL_BYTES] {
        let mut output = [0; THUMBNAIL_BYTES];
        self.visit(|value, index| output[index] = value)
            .expect("validated immutable RLE");
        output
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerrainGraphic<'a> {
    SeededThumbnail(RleThumbnail<'a>),
    /// The frontend's archived in-memory mono bitmap; no IMG header or palette.
    EmbeddedMask {
        width: u16,
        height: u16,
        packed: &'a [u8],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyTerrainRecord<'a> {
    bytes: &'a [u8],
    pub modes: [u8; 2],
    /// In wire order: object +0x1c, +0x20, +0x28, +0x24, +0x08.
    /// Consumers must supply the recovered generation/rule semantics.
    pub generator_words: [u32; 5],
    /// MFC narrow strings +0x3c, +0x40, +0x0c, theme and water selection.
    pub names: [&'a [u8]; 5],
    pub graphic: TerrainGraphic<'a>,
}

fn short_string<'a>(reader: &mut Reader<'a>) -> Result<&'a [u8], TerrainImportError> {
    let count = usize::from(reader.take(1)?[0]);
    // Native MFC also supports long and UTF-16 strings; this explicit narrow
    // profile never guesses an encoding or allocates from an extended length.
    if count == 255 {
        return Err(TerrainImportError::UnsupportedStringLength);
    }
    reader.take(count).map_err(Into::into)
}

impl<'a> LegacyTerrainRecord<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TerrainImportError> {
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(TerrainImportError::TrailingBytes);
        }
        Ok(record)
    }

    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), TerrainImportError> {
        let mut reader = Reader::new(&bytes[..bytes.len().min(MAX_TERRAIN_RECORD_BYTES)]);
        let modes = [reader.take(1)?[0], reader.take(1)?[0]];
        for mode in modes {
            if mode > 2 {
                return Err(TerrainImportError::UnsupportedMode(mode));
            }
        }
        let mut generator_words = [0; 5];
        for word in &mut generator_words {
            *word = reader.u32_le()?;
        }
        let mut names = [&[][..]; 5];
        for name in &mut names[..3] {
            *name = short_string(&mut reader)?;
        }
        let flag = reader.take(1)?[0];
        for name in &mut names[3..] {
            *name = short_string(&mut reader)?;
        }
        let graphic = match flag {
            0 => {
                let length = reader.u32_le()? as usize;
                if length > MAX_TERRAIN_RECORD_BYTES {
                    return Err(TerrainImportError::Size);
                }
                TerrainGraphic::SeededThumbnail(RleThumbnail::parse(reader.take(length)?)?)
            }
            1 => {
                let width = reader.u16_le()?;
                let height = reader.u16_le()?;
                if width != MASK_WIDTH || height != MASK_HEIGHT {
                    return Err(TerrainImportError::UnsupportedDimensions { width, height });
                }
                TerrainGraphic::EmbeddedMask {
                    width,
                    height,
                    packed: reader.take(MASK_BYTES)?,
                }
            }
            flag => return Err(TerrainImportError::UnsupportedMaskFlag(flag)),
        };
        let end = reader.position();
        Ok((
            Self {
                bytes: &bytes[..end],
                modes,
                generator_words,
                names,
                graphic,
            },
            &bytes[end..],
        ))
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartTerrainLibrary<'a> {
    pub records: [LegacyTerrainRecord<'a>; 5],
}

impl<'a> StartTerrainLibrary<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TerrainImportError> {
        if bytes.len() > 5 * MAX_TERRAIN_RECORD_BYTES + 6 {
            return Err(TerrainImportError::Size);
        }
        let mut reader = Reader::new(bytes);
        if reader.u16_le()? != 0x154 || reader.u32_le()? as usize != bytes.len() {
            return Err(TerrainImportError::StartHeader);
        }
        let mut suffix = reader.take(reader.remaining())?;
        let mut records = Vec::with_capacity(5);
        for _ in 0..5 {
            let (record, remaining) = LegacyTerrainRecord::parse_prefix(suffix)?;
            records.push(record);
            suffix = remaining;
        }
        if !suffix.is_empty() {
            return Err(TerrainImportError::TrailingBytes);
        }
        Ok(Self {
            records: records.try_into().expect("exactly five records"),
        })
    }
}

#[cfg(test)]
mod tests;
