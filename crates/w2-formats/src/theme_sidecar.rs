//! Bounded frontend consumers of terrain friction and water colour text.
//!
//! Original frontend `0x448875` initializes its friction result to 96, scans
//! one signed decimal `%d` if the file opens, then returns that raw word.
//! Original `0x488f6d` scans three signed decimals and retains their low bytes
//! as RGB and `0x02000000 | R | G << 8 | B << 16`. Its colour locals are not
//! initialized before scanning; missing/partial colour results have no recovered
//! default. These APIs provide no gameplay friction units, range or coefficient.

use core::fmt;

/// Import policy shared with the bounded theme catalogue, not an original limit.
pub const MAX_THEME_SIDECAR_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontendFriction {
    /// Raw signed frontend result, without simulation-unit interpretation.
    pub raw: i32,
    pub used_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontendWaterColour {
    pub rgb: [u8; 3],
    /// Original palette-selection word; its high byte is 0x02, not alpha.
    pub selection: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSidecarError {
    TooLarge {
        bytes: usize,
        maximum: usize,
    },
    /// Outside signed i32; no original CRT overflow/wrapping behavior is claimed.
    DecimalOverflow {
        offset: usize,
    },
    /// Zero-based RGB component whose signed-decimal conversion did not complete.
    MissingColourComponent {
        component: u8,
        offset: usize,
    },
}

impl fmt::Display for ThemeSidecarError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes, maximum } => {
                write!(
                    formatter,
                    "theme sidecar has {bytes} bytes; limit is {maximum}"
                )
            }
            Self::DecimalOverflow { offset } => {
                write!(
                    formatter,
                    "theme decimal at byte {offset} exceeds signed 32-bit range"
                )
            }
            Self::MissingColourComponent { component, offset } => write!(
                formatter,
                "water colour component {component} has no signed decimal at byte {offset}"
            ),
        }
    }
}

impl std::error::Error for ThemeSidecarError {}

/// Exact raw result when original frontend friction input is unavailable.
pub const fn missing_friction() -> FrontendFriction {
    FrontendFriction {
        raw: 96,
        used_default: true,
    }
}

/// Consume one ASCII signed-decimal prefix, as the selected `%d` conversion.
///
/// Leading ASCII whitespace and one optional sign are accepted. A missing
/// conversion retains the initialized raw value 96. Completed conversions ignore
/// unconsumed trailing input, including nondecimal suffixes. Oversized input and
/// signed overflow are explicit checked-policy errors. No source bytes change.
pub fn parse_friction(bytes: &[u8]) -> Result<FrontendFriction, ThemeSidecarError> {
    check_length(bytes)?;
    let mut cursor = 0;
    Ok(match decimal_prefix(bytes, &mut cursor)? {
        Some(raw) => FrontendFriction {
            raw,
            used_default: false,
        },
        None => missing_friction(),
    })
}

/// Consume three ASCII signed-decimal prefixes and reproduce the low-byte words.
///
/// Each conversion skips ASCII whitespace; separators are not required before
/// an adjacent sign. All three conversions must complete. Trailing unconsumed
/// input is ignored after the third conversion, matching the completed scan.
/// Missing, partial and overflowing colour input receives a diagnostic rather
/// than an invented value from the original's uninitialized/retained locals.
pub fn parse_water_colour(bytes: &[u8]) -> Result<FrontendWaterColour, ThemeSidecarError> {
    check_length(bytes)?;
    let mut cursor = 0;
    let mut rgb = [0; 3];
    for (component, channel) in rgb.iter_mut().enumerate() {
        let offset = cursor;
        let raw = decimal_prefix(bytes, &mut cursor)?.ok_or(
            ThemeSidecarError::MissingColourComponent {
                component: component as u8,
                offset,
            },
        )?;
        *channel = raw as u8;
    }
    Ok(FrontendWaterColour {
        rgb,
        selection: 0x0200_0000
            | u32::from(rgb[0])
            | (u32::from(rgb[1]) << 8)
            | (u32::from(rgb[2]) << 16),
    })
}

fn check_length(bytes: &[u8]) -> Result<(), ThemeSidecarError> {
    if bytes.len() > MAX_THEME_SIDECAR_BYTES {
        Err(ThemeSidecarError::TooLarge {
            bytes: bytes.len(),
            maximum: MAX_THEME_SIDECAR_BYTES,
        })
    } else {
        Ok(())
    }
}

fn decimal_prefix(bytes: &[u8], cursor: &mut usize) -> Result<Option<i32>, ThemeSidecarError> {
    while bytes
        .get(*cursor)
        .copied()
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
    {
        *cursor += 1;
    }
    let offset = *cursor;
    let negative = match bytes.get(*cursor).copied() {
        Some(b'-') => {
            *cursor += 1;
            true
        }
        Some(b'+') => {
            *cursor += 1;
            false
        }
        _ => false,
    };
    let digits = *cursor;
    let limit = if negative { 0x8000_0000 } else { 0x7fff_ffff };
    let mut magnitude = 0_u32;
    while let Some(byte @ b'0'..=b'9') = bytes.get(*cursor).copied() {
        magnitude = magnitude
            .checked_mul(10)
            .and_then(|value| value.checked_add(u32::from(byte - b'0')))
            .filter(|value| *value <= limit)
            .ok_or(ThemeSidecarError::DecimalOverflow { offset })?;
        *cursor += 1;
    }
    if *cursor == digits {
        return Ok(None);
    }
    let raw = if negative {
        if magnitude == 0x8000_0000 {
            i32::MIN
        } else {
            -(magnitude as i32)
        }
    } else {
        magnitude as i32
    };
    Ok(Some(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friction_uses_signed_decimal_prefix_without_reinterpreting_suffixes() {
        for (bytes, raw) in [
            (b" \t\r\n\x0b\x0c+96text".as_slice(), 96),
            (b"-007rest".as_slice(), -7),
            (b"0x20".as_slice(), 0),
            (b"12.5".as_slice(), 12),
            (b"0000000000000000000000001".as_slice(), 1),
        ] {
            assert_eq!(
                parse_friction(bytes),
                Ok(FrontendFriction {
                    raw,
                    used_default: false
                })
            );
        }
    }

    #[test]
    fn unavailable_or_unconverted_friction_retains_the_original_default() {
        assert_eq!(
            missing_friction(),
            FrontendFriction {
                raw: 96,
                used_default: true
            }
        );
        for bytes in [
            b"".as_slice(),
            b" \r\n",
            b"+",
            b"-",
            b"--1",
            b"text 42",
            b"\0",
        ] {
            assert_eq!(parse_friction(bytes), Ok(missing_friction()));
        }
        assert!(!parse_friction(b"96").unwrap().used_default);
    }

    #[test]
    fn full_signed_boundaries_are_accepted_and_overflow_is_diagnostic() {
        for (bytes, raw) in [
            (b"2147483647".as_slice(), i32::MAX),
            (b"-2147483648".as_slice(), i32::MIN),
        ] {
            assert_eq!(parse_friction(bytes).unwrap().raw, raw);
        }
        for bytes in [
            b"2147483648".as_slice(),
            b"-2147483649",
            b"999999999999999999999",
        ] {
            assert_eq!(
                parse_friction(bytes),
                Err(ThemeSidecarError::DecimalOverflow { offset: 0 })
            );
        }
        assert_eq!(
            parse_friction(b"  +2147483648"),
            Err(ThemeSidecarError::DecimalOverflow { offset: 2 })
        );
        for (bytes, offset) in [
            (b"2147483648 0 0".as_slice(), 0),
            (b"0 2147483648 0".as_slice(), 2),
            (b"0 0 -2147483649".as_slice(), 4),
        ] {
            assert_eq!(
                parse_water_colour(bytes),
                Err(ThemeSidecarError::DecimalOverflow { offset })
            );
        }
    }

    #[test]
    fn colour_keeps_low_bytes_and_the_original_selection_tag() {
        assert_eq!(
            parse_water_colour(b"-1 256 511 ignored"),
            Ok(FrontendWaterColour {
                rgb: [255, 0, 255],
                selection: 0x02ff_00ff,
            })
        );
        assert_eq!(
            parse_water_colour(b"1+2-3"),
            Ok(FrontendWaterColour {
                rgb: [1, 2, 253],
                selection: 0x02fd_0201,
            })
        );
        assert_eq!(
            parse_water_colour(b"-2147483648 2147483647 0\0tail"),
            Ok(FrontendWaterColour {
                rgb: [0, 255, 0],
                selection: 0x0200_ff00,
            })
        );
    }

    #[test]
    fn colour_never_invents_missing_or_partial_component_defaults() {
        for (bytes, component, offset) in [
            (b"".as_slice(), 0, 0),
            (b"1".as_slice(), 1, 1),
            (b"1 2".as_slice(), 2, 3),
            (b"1 x 3".as_slice(), 1, 1),
            (b"1 2 +".as_slice(), 2, 3),
            (b"1 2\0 3".as_slice(), 2, 3),
        ] {
            assert_eq!(
                parse_water_colour(bytes),
                Err(ThemeSidecarError::MissingColourComponent { component, offset })
            );
        }
    }

    #[test]
    fn bounded_imports_preserve_the_entire_supplied_storage() {
        let mut bytes = [b' '; MAX_THEME_SIDECAR_BYTES];
        bytes[..6].copy_from_slice(b"1 2 3 ");
        let before = bytes;
        assert_eq!(parse_water_colour(&bytes).unwrap().rgb, [1, 2, 3]);
        assert_eq!(parse_friction(&bytes).unwrap().raw, 1);
        assert_eq!(bytes, before);
        let oversized = [b' '; MAX_THEME_SIDECAR_BYTES + 1];
        let error = ThemeSidecarError::TooLarge {
            bytes: oversized.len(),
            maximum: MAX_THEME_SIDECAR_BYTES,
        };
        assert_eq!(parse_friction(&oversized), Err(error));
        assert_eq!(parse_water_colour(&oversized), Err(error));
    }
}
