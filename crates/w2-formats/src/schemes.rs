//! Lossless, opaque option/weapon containers for observed original profiles.
//!
//! These imports establish record boundaries, not validated gameplay rules.
//! Field meanings, defaults, dispatch IDs and version semantics remain unresolved.

use crate::{ReadError, Reader};

pub const WEAPON_COUNT: usize = 38;
pub const WEAPON_RECORD_BYTES: usize = 140;
pub const WEAPON_SCHEME_BYTES: usize = 24 + WEAPON_COUNT * WEAPON_RECORD_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemeError {
    Truncated(ReadError),
    WrongSignature,
    UnsupportedLength { actual: usize },
}

debug_error!(
    SchemeError,
    "invalid or unsupported opaque scheme",
    Truncated
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionProfile {
    /// Supplied installation: 7-byte marker and 124 opaque settings bytes.
    Supplied124,
    /// Selected frontend writer/reader: 7-byte marker and 128 settings bytes.
    Frontend128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionScheme<'a> {
    raw: &'a [u8],
    profile: OptionProfile,
}

impl<'a> OptionScheme<'a> {
    /// Import exactly one observed file, preserving its shorter/longer profile.
    ///
    /// No padding, guessed default, version conversion or rule validation occurs.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, SchemeError> {
        let mut reader = Reader::new(bytes);
        if reader.take(7)? != b"OPTFILE" {
            return Err(SchemeError::WrongSignature);
        }
        let profile = match bytes.len() {
            131 => OptionProfile::Supplied124,
            135 => OptionProfile::Frontend128,
            actual => return Err(SchemeError::UnsupportedLength { actual }),
        };
        Ok(Self {
            raw: bytes,
            profile,
        })
    }

    pub fn profile(&self) -> OptionProfile {
        self.profile
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.raw
    }

    pub fn settings_bytes(&self) -> &'a [u8] {
        &self.raw[7..]
    }

    /// Read four stored bytes as LE bits; a word is not a named rule or version.
    pub fn raw_word_at(&self, index: usize) -> Option<u32> {
        let start = index.checked_mul(4)?;
        let bytes = self.settings_bytes().get(start..start.checked_add(4)?)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponScheme<'a> {
    raw: &'a [u8],
}

impl<'a> WeaponScheme<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, SchemeError> {
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(SchemeError::UnsupportedLength {
                actual: bytes.len(),
            });
        }
        Ok(record)
    }

    /// Consume the fixed original record and borrow the untouched stream suffix.
    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), SchemeError> {
        let mut reader = Reader::new(bytes);
        reader.take(16)?;
        if reader.take(8)? != b"WEPFILE\0" {
            return Err(SchemeError::WrongSignature);
        }
        reader.take(WEAPON_COUNT * WEAPON_RECORD_BYTES)?;
        let raw = &bytes[..reader.position()];
        Ok((Self { raw }, &bytes[reader.position()..]))
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.raw
    }

    /// Windows GUID bytes written by the frontend, retained without reinterpretation.
    pub fn guid_prefix(&self) -> &'a [u8] {
        &self.raw[..16]
    }

    pub fn record(&self, index: usize) -> Option<&'a [u8]> {
        if index >= WEAPON_COUNT {
            return None;
        }
        let start = 24 + index * WEAPON_RECORD_BYTES;
        Some(&self.raw[start..start + WEAPON_RECORD_BYTES])
    }

    /// Raw words do not assign weapon IDs, ammunition, power or other meanings.
    pub fn raw_word_at(&self, record: usize, word: usize) -> Option<u32> {
        let row = self.record(record)?;
        let start = word.checked_mul(4)?;
        let bytes = row.get(start..start.checked_add(4)?)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weapon() -> Vec<u8> {
        crate::test_fixtures::wep(0xa5)
    }

    #[test]
    fn imports_both_option_lengths_without_padding_or_losing_unknown_words() {
        for (size, profile) in [
            (131, OptionProfile::Supplied124),
            (135, OptionProfile::Frontend128),
        ] {
            let mut data = vec![0xe7; size];
            data[..7].copy_from_slice(b"OPTFILE");
            data[7..11].copy_from_slice(&0x87654321_u32.to_le_bytes());
            let parsed = OptionScheme::parse(&data).unwrap();
            assert_eq!(parsed.profile(), profile);
            assert_eq!(parsed.raw_bytes().as_ptr(), data.as_ptr());
            assert_eq!(parsed.settings_bytes(), &data[7..]);
            assert_eq!(parsed.raw_word_at(0), Some(0x87654321));
            let words = (size - 7) / 4;
            assert_eq!(parsed.raw_word_at(words - 1), Some(0xe7e7e7e7));
            assert_eq!(parsed.raw_word_at(words), None);
            assert_eq!(parsed.raw_word_at(usize::MAX), None);
        }
    }

    #[test]
    fn rejects_option_header_truncation_and_unknown_lengths_or_markers() {
        let mut data = b"OPTFILE".to_vec();
        data.resize(135, 0);
        for length in 0..7 {
            assert!(matches!(
                OptionScheme::parse(&data[..length]),
                Err(SchemeError::Truncated(_))
            ));
        }
        for length in 7..135 {
            if length != 131 {
                assert!(matches!(
                    OptionScheme::parse(&data[..length]),
                    Err(SchemeError::UnsupportedLength { .. })
                ));
            }
        }
        data.push(0);
        assert!(matches!(
            OptionScheme::parse(&data),
            Err(SchemeError::UnsupportedLength { .. })
        ));
        data[0] = 0;
        assert_eq!(OptionScheme::parse(&data), Err(SchemeError::WrongSignature));
    }

    #[test]
    fn borrows_guid_and_every_weapon_record_without_assuming_dispatch_ids() {
        let mut data = weapon();
        data[24..28].copy_from_slice(&0x10203040_u32.to_le_bytes());
        let parsed = WeaponScheme::parse(&data).unwrap();
        assert_eq!(parsed.raw_bytes().as_ptr(), data.as_ptr());
        assert_eq!(parsed.guid_prefix(), &[0xa5; 16]);
        for index in 0..WEAPON_COUNT {
            assert_eq!(
                parsed.record(index).unwrap(),
                &data[24 + index * WEAPON_RECORD_BYTES..24 + (index + 1) * WEAPON_RECORD_BYTES]
            );
        }
        assert_eq!(parsed.raw_word_at(0, 0), Some(0x10203040));
        assert_eq!(parsed.raw_word_at(37, 34), Some(0xa5a5a5a5));
        for (row, word) in [(38, 0), (0, 35), (usize::MAX, 0), (0, usize::MAX)] {
            assert_eq!(parsed.raw_word_at(row, word), None);
        }
    }

    #[test]
    fn rejects_truncated_weapons_and_preserves_complete_record_suffixes() {
        let data = weapon();
        for length in 0..data.len() {
            assert!(WeaponScheme::parse(&data[..length]).is_err());
        }
        let mut joined = data.clone();
        joined.extend_from_slice(&data);
        let (first, rest) = WeaponScheme::parse_prefix(&joined).unwrap();
        let (second, end) = WeaponScheme::parse_prefix(rest).unwrap();
        assert_eq!(first.raw_bytes(), second.raw_bytes());
        assert_eq!(rest.as_ptr(), joined[WEAPON_SCHEME_BYTES..].as_ptr());
        assert!(end.is_empty());
        assert!(matches!(
            WeaponScheme::parse(&joined),
            Err(SchemeError::UnsupportedLength { .. })
        ));
    }

    #[test]
    fn weapon_marker_includes_nul_and_cannot_be_moved_into_the_guid() {
        let mut data = weapon();
        data[23] = 1;
        assert_eq!(WeaponScheme::parse(&data), Err(SchemeError::WrongSignature));
        data[16..24].fill(0);
        data[..8].copy_from_slice(b"WEPFILE\0");
        assert_eq!(WeaponScheme::parse(&data), Err(SchemeError::WrongSignature));
    }
}
