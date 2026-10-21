//! The fixed GAME configuration record shared by the original frontend/game.
//!
//! The signature, length, layout tag and initial game random seed are recovered.
//! Other fields remain opaque and are not validated simulation configuration.

use crate::{ReadError, Reader};

pub const RECORD_BYTES: usize = 0xcd4;
pub const LAYOUT_TAG: u32 = 0x500;
/// Word copied to the engine and used to initialize its three random streams.
pub const SEED_OFFSET: usize = 0xc58;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameConfigError {
    Truncated(ReadError),
    WrongSignature,
    UnsupportedLength(u32),
    UnsupportedLayout(u32),
    TrailingBytes(usize),
}

debug_error!(
    GameConfigError,
    "invalid or unsupported GAME configuration",
    Truncated
);

/// Header-checked original bytes with a recovered initial random seed word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameConfigRecord<'a> {
    bytes: &'a [u8],
}

impl<'a> GameConfigRecord<'a> {
    /// Parse one record, exposing the suffix ignored by the original file loader.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), GameConfigError> {
        let mut header = Reader::new(bytes);
        if header.take(4)? != b"GAME" {
            return Err(GameConfigError::WrongSignature);
        }
        let declared = header.u32_le()?;
        if declared != RECORD_BYTES as u32 {
            return Err(GameConfigError::UnsupportedLength(declared));
        }
        let layout = header.u32_le()?;
        if layout != LAYOUT_TAG {
            return Err(GameConfigError::UnsupportedLayout(layout));
        }
        let mut reader = Reader::new(bytes);
        let record = reader.take(RECORD_BYTES)?;
        let suffix = reader.take(reader.remaining())?;
        Ok((Self { bytes: record }, suffix))
    }

    /// Require a standalone configuration with no unexplained suffix.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, GameConfigError> {
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(GameConfigError::TrailingBytes(suffix.len()));
        }
        Ok(record)
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Initial word shared by the three original game random streams.
    ///
    /// The engine copies this fixed record to `+0x90e8`, then initializes its
    /// separate random fields from `+0x9d40`. No clock or fallback is read here.
    pub fn seed_word(&self) -> u32 {
        crate::le_u32(self.bytes, SEED_OFFSET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_record() -> Vec<u8> {
        crate::test_fixtures::game_record(0xa5)
    }

    #[test]
    fn borrows_the_opaque_record_without_interpreting_fields() {
        let bytes = synthetic_record();
        let record = GameConfigRecord::parse(&bytes).unwrap();
        assert_eq!(record.raw_bytes(), bytes);
        assert_eq!(record.raw_bytes().as_ptr(), bytes.as_ptr());
    }

    #[test]
    fn reads_little_endian_seed_from_checked_record_without_consuming_suffix() {
        let mut bytes = synthetic_record();
        bytes[SEED_OFFSET - 1] = 0x7e;
        bytes[SEED_OFFSET..SEED_OFFSET + 4].copy_from_slice(&0x89ab_cdef_u32.to_le_bytes());
        bytes[SEED_OFFSET + 4] = 0x6d;
        bytes.extend_from_slice(&0x0123_4567_u32.to_le_bytes());
        let (record, suffix) = GameConfigRecord::parse_prefix(&bytes).unwrap();
        assert_eq!(record.seed_word(), 0x89ab_cdef);
        assert_eq!(suffix, &0x0123_4567_u32.to_le_bytes());
        assert_eq!(record.raw_bytes()[SEED_OFFSET - 1], 0x7e);
        assert_eq!(record.raw_bytes()[SEED_OFFSET + 4], 0x6d);
    }

    #[test]
    fn rejects_every_truncated_record() {
        let bytes = synthetic_record();
        for length in 0..RECORD_BYTES {
            assert!(matches!(
                GameConfigRecord::parse(&bytes[..length]),
                Err(GameConfigError::Truncated(_))
            ));
        }
    }

    #[test]
    fn rejects_wrong_signature_length_and_layout() {
        let mut bytes = synthetic_record();
        bytes[..4].copy_from_slice(b"STAT");
        assert_eq!(
            GameConfigRecord::parse(&bytes),
            Err(GameConfigError::WrongSignature)
        );
        bytes[..4].copy_from_slice(b"GAME");
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            GameConfigRecord::parse(&bytes),
            Err(GameConfigError::UnsupportedLength(u32::MAX))
        );
        bytes[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_le_bytes());
        bytes[8..12].copy_from_slice(&0x501_u32.to_le_bytes());
        assert_eq!(
            GameConfigRecord::parse(&bytes),
            Err(GameConfigError::UnsupportedLayout(0x501))
        );
    }

    #[test]
    fn distinguishes_original_prefix_loading_from_strict_standalone_loading() {
        let mut bytes = synthetic_record();
        bytes.extend_from_slice(b"unexplained");
        let (record, suffix) = GameConfigRecord::parse_prefix(&bytes).unwrap();
        assert_eq!(record.raw_bytes().len(), RECORD_BYTES);
        assert_eq!(suffix, b"unexplained");
        assert_eq!(
            GameConfigRecord::parse(&bytes),
            Err(GameConfigError::TrailingBytes(11))
        );
    }
}
