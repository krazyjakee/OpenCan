//! Checked readers with borrowed payloads for original Worms 2 resources.
//!
//! The caller owns byte access. This crate has no filesystem, rendering,
//! networking, process execution, or clock dependencies.

use std::fmt;

/// Implements `Display` as `"<prefix>: {self:?}"` and an empty `Error`; the
/// `Truncated` form also converts a [`ReadError`] into `Self::Truncated`.
macro_rules! debug_error {
    ($ty:ty, $prefix:literal) => {
        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, concat!($prefix, ": {:?}"), self)
            }
        }

        impl std::error::Error for $ty {}
    };
    ($ty:ty, $prefix:literal, Truncated) => {
        debug_error!($ty, $prefix);

        impl From<$crate::ReadError> for $ty {
            fn from(error: $crate::ReadError) -> Self {
                Self::Truncated(error)
            }
        }
    };
}

pub mod archive;
pub mod bank_names;
pub mod game_config;
pub mod image;
pub mod internet_directory;
pub mod landscape;
pub mod legacy_session;
pub mod legacy_stats;
pub mod legacy_terrain;
pub mod legacy_text;
pub mod mission_descriptor;
pub mod mission_lev;
pub mod mono_bitmap;
pub mod option_projection;
pub mod option_rules;
pub mod ordinary_theme_sprite;
pub mod palette;
pub mod palette_display;
pub mod palette_registry;
pub mod schemes;
pub mod setup_rule_effects;
pub mod sprite;
pub mod sprite_decode;
pub mod sprite_frame;
pub mod sprite_layout;
pub mod sprite_select;
pub mod team;
pub mod theme_sidecar;
pub mod theme_sprite;
pub mod weapon_dispatch;
pub mod weapon_scheme;

#[cfg(test)]
mod test_fixtures;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    Truncated {
        offset: usize,
        requested: usize,
        remaining: usize,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                offset,
                requested,
                remaining,
            } => write!(
                f,
                "at byte {offset}: requested {requested} bytes, only {remaining} remain"
            ),
        }
    }
}

impl std::error::Error for ReadError {}

/// A reader whose cursor only advances after a successful bounds check.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    pub fn position(&self) -> usize {
        self.offset
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.offset
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], ReadError> {
        if count > self.remaining() {
            return Err(ReadError::Truncated {
                offset: self.offset,
                requested: count,
                remaining: self.remaining(),
            });
        }
        let end = self.offset + count;
        let value = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(value)
    }

    pub fn u16_le(&mut self) -> Result<u16, ReadError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn u32_le(&mut self) -> Result<u32, ReadError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// Little-endian word at `offset` of a record whose length is already checked.
pub(crate) fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// Length of the NUL-terminated name at record byte 8, scanning at most
/// `max_name_bytes + 1` bytes. `None` means unterminated or excessive.
pub(crate) fn record_name_length(record: &[u8], max_name_bytes: usize) -> Option<usize> {
    record[8..record.len().min(8 + max_name_bytes + 1)]
        .iter()
        .position(|byte| *byte == 0)
}

/// Observed signatures identify an investigation target, not a decoded schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Directory,
    Sprite,
    Image,
    Landscape,
    Game,
    Statistics,
    Options,
    Weapons,
    Gzip,
    Unknown,
}

pub fn identify(bytes: &[u8]) -> FileKind {
    // WEPFILE occurs after a 16-byte prefix in the supplied weapon schemes.
    // The prefix's meaning and allowed versions remain separate obligations.
    if bytes.get(16..23) == Some(b"WEPFILE".as_slice()) {
        return FileKind::Weapons;
    }
    for (magic, kind) in [
        (b"DIR\x1a".as_slice(), FileKind::Directory),
        (b"SPR\x1a".as_slice(), FileKind::Sprite),
        (b"IMG\x1a".as_slice(), FileKind::Image),
        (b"LND\x1a".as_slice(), FileKind::Landscape),
        (b"GAME".as_slice(), FileKind::Game),
        (b"STAT".as_slice(), FileKind::Statistics),
        (b"OPTFILE".as_slice(), FileKind::Options),
        (b"\x1f\x8b\x08".as_slice(), FileKind::Gzip),
    ] {
        if bytes.starts_with(magic) {
            return kind;
        }
    }
    FileKind::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_truncated_numbers_without_advancing() {
        let mut reader = Reader::new(&[1, 2, 3]);
        assert_eq!(reader.u16_le(), Ok(513));
        assert_eq!(
            reader.u32_le(),
            Err(ReadError::Truncated {
                offset: 2,
                requested: 4,
                remaining: 1
            })
        );
        assert_eq!(reader.position(), 2);
        assert_eq!(reader.take(1), Ok([3].as_slice()));
    }

    #[test]
    fn rejects_overflow_sized_requests() {
        let mut reader = Reader::new(&[1, 2]);
        assert!(reader.take(usize::MAX).is_err());
        assert_eq!(reader.position(), 0);
    }

    #[test]
    fn reads_little_endian_values_and_exact_end() {
        let mut reader = Reader::new(&[0x78, 0x56, 0x34, 0x12]);
        assert_eq!(reader.u32_le(), Ok(0x12345678));
        assert_eq!(reader.remaining(), 0);
        assert_eq!(reader.take(0), Ok([].as_slice()));
        assert!(reader.u16_le().is_err());
    }

    #[test]
    fn distinguishes_independent_dat_signatures() {
        assert_eq!(identify(b"GAME\0"), FileKind::Game);
        assert_eq!(identify(b"LND\x1a\0"), FileKind::Landscape);
        assert_eq!(identify(b"IMG\x1a\0"), FileKind::Image);
        assert_eq!(identify(b"STAT\0"), FileKind::Statistics);
        assert_eq!(identify(b"unknown.dat"), FileKind::Unknown);
    }

    #[test]
    fn recognizes_weapon_signature_only_at_observed_offset() {
        let mut data = vec![0; 16];
        data.extend_from_slice(b"WEPFILE");
        assert_eq!(identify(&data), FileKind::Weapons);
        assert_eq!(identify(b"WEPFILE"), FileKind::Unknown);
        assert_eq!(identify(&data[..22]), FileKind::Unknown);
    }

    #[test]
    fn short_inputs_are_not_mistaken_for_resources() {
        for length in 0..4 {
            assert_eq!(identify(&b"DIR\x1a"[..length]), FileKind::Unknown);
        }
        assert_eq!(identify(b"\x1f\x8b"), FileKind::Unknown);
        assert_eq!(identify(b"\x1f\x8b\x08"), FileKind::Gzip);
    }
}

pub mod game_weapon_dispatch;
pub mod game_weapon_settings;
pub mod weapon_projection;
