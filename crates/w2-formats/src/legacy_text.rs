//! Explicit portable Windows-1252 conversion for original narrow text.
//!
//! This is an encoding choice, not language detection or a platform ACP query.
//! Undefined bytes and unrepresentable characters never become replacement
//! characters. Field owners retain their smaller encoded-byte/NUL limits.

use std::fmt;

pub const MAX_LEGACY_TEXT_BYTES: usize = 64 * 1024;
const SPECIAL: [u16; 32] = [
    0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc,
    0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyTextError {
    TooLong,
    UndefinedByte { byte: u8, offset: usize },
    Unrepresentable { character: char, index: usize },
}

impl fmt::Display for LegacyTextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "Legacy text exceeds the 64 KiB encoded-byte limit."),
            Self::UndefinedByte { byte, offset } => write!(
                f,
                "Original byte 0x{byte:02X} at {offset} is undefined in Windows-1252; original bytes retained."
            ),
            Self::Unrepresentable { character, index } => write!(
                f,
                "Character {character:?} at {index} cannot be represented in Windows-1252; previous text retained."
            ),
        }
    }
}

impl std::error::Error for LegacyTextError {}

pub fn decode_windows1252(bytes: &[u8]) -> Result<String, LegacyTextError> {
    if bytes.len() > MAX_LEGACY_TEXT_BYTES {
        return Err(LegacyTextError::TooLong);
    }
    let mut text = String::with_capacity(bytes.len());
    for (offset, &byte) in bytes.iter().enumerate() {
        text.push(
            decode_windows1252_byte(byte).ok_or(LegacyTextError::UndefinedByte { byte, offset })?,
        );
    }
    Ok(text)
}

/// Decode one byte; `None` for the five bytes Windows-1252 leaves undefined.
pub fn decode_windows1252_byte(byte: u8) -> Option<char> {
    let scalar = if (0x80..=0x9f).contains(&byte) {
        match SPECIAL[usize::from(byte - 0x80)] {
            0 => return None,
            value => u32::from(value),
        }
    } else {
        u32::from(byte)
    };
    Some(char::from_u32(scalar).expect("defined single-byte mapping"))
}

pub fn encode_windows1252(text: &str) -> Result<Vec<u8>, LegacyTextError> {
    let mut bytes = Vec::with_capacity(text.len().min(MAX_LEGACY_TEXT_BYTES));
    for (index, character) in text.chars().enumerate() {
        if bytes.len() == MAX_LEGACY_TEXT_BYTES {
            return Err(LegacyTextError::TooLong);
        }
        let scalar = u32::from(character);
        let byte = match scalar {
            0..=0x7f | 0xa0..=0xff => scalar as u8,
            _ => SPECIAL
                .iter()
                .position(|&value| value != 0 && u32::from(value) == scalar)
                .map(|slot| 0x80 + slot as u8)
                .ok_or(LegacyTextError::Unrepresentable { character, index })?,
        };
        bytes.push(byte);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_defined_original_byte_roundtrips_without_unicode_normalization() {
        for byte in 0..=u8::MAX {
            match decode_windows1252(&[byte]) {
                Ok(text) => assert_eq!(encode_windows1252(&text).unwrap(), [byte]),
                Err(error) => {
                    assert!([0x81, 0x8d, 0x8f, 0x90, 0x9d].contains(&byte));
                    assert_eq!(error, LegacyTextError::UndefinedByte { byte, offset: 0 });
                }
            }
        }
        assert_eq!(
            decode_windows1252(b"Fran\xe7ais \x8c \x80").unwrap(),
            "Français Œ €"
        );
        assert_eq!(
            encode_windows1252("Français Œ €").unwrap(),
            b"Fran\xe7ais \x8c \x80"
        );
    }

    #[test]
    fn unsupported_unicode_and_undefined_bytes_fail_without_substitution() {
        for text in ["漢字", "e\u{0301}", "\u{0081}", "😀"] {
            assert!(matches!(
                encode_windows1252(text),
                Err(LegacyTextError::Unrepresentable { .. })
            ));
        }
        assert_eq!(
            decode_windows1252(&[b'A', 0x81]),
            Err(LegacyTextError::UndefinedByte {
                byte: 0x81,
                offset: 1
            })
        );
    }

    #[test]
    fn bound_counts_encoded_bytes_and_leaves_field_terminator_policy_to_owner() {
        let text = "é".repeat(MAX_LEGACY_TEXT_BYTES);
        assert_eq!(
            encode_windows1252(&text).unwrap().len(),
            MAX_LEGACY_TEXT_BYTES
        );
        assert_eq!(
            decode_windows1252(&vec![0xe9; MAX_LEGACY_TEXT_BYTES]).unwrap(),
            text
        );
        assert_eq!(
            encode_windows1252(&(text + "é")),
            Err(LegacyTextError::TooLong)
        );
        assert_eq!(
            decode_windows1252(&vec![b'a'; MAX_LEGACY_TEXT_BYTES + 1]),
            Err(LegacyTextError::TooLong)
        );
        assert_eq!(encode_windows1252("A\0B").unwrap(), b"A\0B");
    }
}
