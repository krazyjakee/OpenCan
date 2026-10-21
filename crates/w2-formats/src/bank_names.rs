//! Borrowed cue metadata for the supported original `names.wdb` profile.
//!
//! This reader handles one schema/class/tag and short ASCII string profile. It
//! does not implement a general MFC archive or infer sound-bank directories.

use crate::{ReadError, Reader};
use std::fmt;

pub const MAX_BANK_NAMES_BYTES: usize = 64 * 1024;
pub const MAX_CUES: usize = 256;
const NEW_CLASS_TAG: u16 = 0xffff;
const SAMPLE_CLASS_TAG: u16 = 0x8001;
const SAMPLE_SCHEMA: u16 = 1;
const SAMPLE_CLASS: &[u8] = b"Sample";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueField {
    Name,
    WavFilename,
    Description,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BankNamesError {
    Truncated(ReadError),
    LimitExceeded(&'static str),
    UnsupportedObjectTag { cue: usize, tag: u16 },
    UnsupportedSchema(u16),
    UnsupportedClassLength(u16),
    UnsupportedClass,
    UnsupportedStringLength { cue: usize, field: CueField },
    NonAsciiString { cue: usize, field: CueField },
    InvalidWavFilename { cue: usize },
    TrailingBytes(usize),
    AllocationFailed,
}

impl From<ReadError> for BankNamesError {
    fn from(error: ReadError) -> Self {
        Self::Truncated(error)
    }
}

impl fmt::Display for BankNamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid or unsupported cue metadata: {self:?}")
    }
}

impl std::error::Error for BankNamesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Truncated(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cue<'a> {
    pub name: &'a str,
    /// Stored relative filename, with its original casing retained.
    pub wav_filename: &'a str,
    pub description: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankNames<'a> {
    bytes: &'a [u8],
    cues: Vec<Cue<'a>>,
}

impl<'a> BankNames<'a> {
    /// Parse the supported cue class, short ASCII strings and opaque tail word.
    ///
    /// Count zero has no class declaration. Otherwise only a first `Sample`
    /// schema-1 class declaration followed by `0x8001` class tags is accepted;
    /// object references, other classes and extended/unicode strings remain
    /// unsupported. Cue strings and the complete record borrow the input.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, BankNamesError> {
        if bytes.len() > MAX_BANK_NAMES_BYTES {
            return Err(BankNamesError::LimitExceeded("file bytes"));
        }
        let mut reader = Reader::new(bytes);
        let count = usize::from(reader.u16_le()?);
        if count > MAX_CUES {
            return Err(BankNamesError::LimitExceeded("cue count"));
        }
        let mut cues = Vec::new();
        cues.try_reserve_exact(count)
            .map_err(|_| BankNamesError::AllocationFailed)?;
        for cue in 0..count {
            let tag = reader.u16_le()?;
            let expected = if cue == 0 {
                NEW_CLASS_TAG
            } else {
                SAMPLE_CLASS_TAG
            };
            if tag != expected {
                return Err(BankNamesError::UnsupportedObjectTag { cue, tag });
            }
            if cue == 0 {
                let schema = reader.u16_le()?;
                if schema != SAMPLE_SCHEMA {
                    return Err(BankNamesError::UnsupportedSchema(schema));
                }
                let class_length = reader.u16_le()?;
                if usize::from(class_length) != SAMPLE_CLASS.len() {
                    return Err(BankNamesError::UnsupportedClassLength(class_length));
                }
                if reader.take(usize::from(class_length))? != SAMPLE_CLASS {
                    return Err(BankNamesError::UnsupportedClass);
                }
            }
            let name = short_string(&mut reader, cue, CueField::Name)?;
            let wav_filename = short_string(&mut reader, cue, CueField::WavFilename)?;
            let description = short_string(&mut reader, cue, CueField::Description)?;
            if !supported_filename(wav_filename) {
                return Err(BankNamesError::InvalidWavFilename { cue });
            }
            cues.push(Cue {
                name,
                wav_filename,
                description,
            });
        }
        // Uninterpreted final word; no count, version or bank identity is implied.
        reader.u32_le()?;
        if reader.remaining() != 0 {
            return Err(BankNamesError::TrailingBytes(reader.remaining()));
        }
        Ok(Self { bytes, cues })
    }

    pub fn cues(&self) -> &[Cue<'a>] {
        &self.cues
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

fn short_string<'a>(
    reader: &mut Reader<'a>,
    cue: usize,
    field: CueField,
) -> Result<&'a str, BankNamesError> {
    let length = reader.take(1)?[0];
    if length == 0xff {
        return Err(BankNamesError::UnsupportedStringLength { cue, field });
    }
    let bytes = reader.take(usize::from(length))?;
    if !bytes.is_ascii() {
        return Err(BankNamesError::NonAsciiString { cue, field });
    }
    std::str::from_utf8(bytes).map_err(|_| BankNamesError::NonAsciiString { cue, field })
}

// Conservative basename profile: no path resolution or invented WAV extension.
fn supported_filename(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .bytes()
            .any(|byte| !(0x20..=0x7e).contains(&byte) || b"<>:\"/\\|?*".contains(&byte))
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let reserved = ["con", "prn", "aux", "nul"]
        .iter()
        .any(|word| stem.eq_ignore_ascii_case(word))
        || (stem.len() == 4
            && (stem[..3].eq_ignore_ascii_case("com") || stem[..3].eq_ignore_ascii_case("lpt"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    !reserved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(cues: &[(&str, &str, &str)], tail: u32) -> Vec<u8> {
        let mut bytes = (cues.len() as u16).to_le_bytes().to_vec();
        for (index, fields) in cues.iter().enumerate() {
            if index == 0 {
                bytes.extend_from_slice(&NEW_CLASS_TAG.to_le_bytes());
                bytes.extend_from_slice(&SAMPLE_SCHEMA.to_le_bytes());
                bytes.extend_from_slice(&(SAMPLE_CLASS.len() as u16).to_le_bytes());
                bytes.extend_from_slice(SAMPLE_CLASS);
            } else {
                bytes.extend_from_slice(&SAMPLE_CLASS_TAG.to_le_bytes());
            }
            for value in [fields.0, fields.1, fields.2] {
                assert!(value.len() < 0xff);
                bytes.push(value.len() as u8);
                bytes.extend_from_slice(value.as_bytes());
            }
        }
        bytes.extend_from_slice(&tail.to_le_bytes());
        bytes
    }

    #[test]
    fn borrows_all_fields_in_stored_order_and_retains_an_unrelated_tail() {
        let bytes = fixture(
            &[
                ("Cue A", "One.WAV", "first"),
                ("Cue B", "Two.wav", "second"),
            ],
            u32::MAX,
        );
        let names = BankNames::parse(&bytes).unwrap();
        assert_eq!(
            names.cues(),
            &[
                Cue {
                    name: "Cue A",
                    wav_filename: "One.WAV",
                    description: "first"
                },
                Cue {
                    name: "Cue B",
                    wav_filename: "Two.wav",
                    description: "second"
                },
            ]
        );
        assert_eq!(names.cues()[0].name.as_ptr(), bytes[15..].as_ptr());
        assert_eq!(names.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(names.raw_bytes(), bytes);
    }

    #[test]
    fn accepts_empty_arrays_and_the_count_bound_without_inventing_tail_meaning() {
        let bytes = fixture(&[], 0x89ab_cdef);
        let names = BankNames::parse(&bytes).unwrap();
        assert!(names.cues().is_empty());
        let bytes = fixture(&vec![("", "cue", ""); MAX_CUES], 7);
        assert_eq!(BankNames::parse(&bytes).unwrap().cues().len(), MAX_CUES);
        assert_eq!(
            BankNames::parse(&[1, 1]),
            Err(BankNamesError::LimitExceeded("cue count"))
        );
        assert_eq!(
            BankNames::parse(&vec![0; MAX_BANK_NAMES_BYTES + 1]),
            Err(BankNamesError::LimitExceeded("file bytes"))
        );
    }

    #[test]
    fn rejects_every_truncated_prefix_and_unexplained_suffix() {
        let mut bytes = fixture(&[("A", "a.wav", "text"), ("B", "b.wav", "more")], 0);
        for end in 0..bytes.len() {
            assert!(
                matches!(
                    BankNames::parse(&bytes[..end]),
                    Err(BankNamesError::Truncated(_))
                ),
                "prefix {end}"
            );
        }
        bytes.push(0xa5);
        assert_eq!(
            BankNames::parse(&bytes),
            Err(BankNamesError::TrailingBytes(1))
        );
    }

    #[test]
    fn rejects_unrecognized_class_tags_schema_and_class_bytes() {
        let valid = fixture(&[("A", "a.wav", "text")], 0);
        for tag in [0, 1, SAMPLE_CLASS_TAG, 0x7fff] {
            let mut bytes = valid.clone();
            bytes[2..4].copy_from_slice(&tag.to_le_bytes());
            assert_eq!(
                BankNames::parse(&bytes),
                Err(BankNamesError::UnsupportedObjectTag { cue: 0, tag })
            );
        }
        let mut bytes = valid.clone();
        bytes[4..6].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            BankNames::parse(&bytes),
            Err(BankNamesError::UnsupportedSchema(2))
        );
        bytes = valid.clone();
        bytes[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            BankNames::parse(&bytes),
            Err(BankNamesError::UnsupportedClassLength(u16::MAX))
        );
        bytes = valid;
        bytes[8] = b's';
        assert_eq!(
            BankNames::parse(&bytes),
            Err(BankNamesError::UnsupportedClass)
        );
    }

    #[test]
    fn rejects_object_references_and_repeated_new_class_declarations() {
        let first = fixture(&[("A", "a.wav", "text")], 0);
        let offset = first.len() - 4;
        for tag in [0, 1, NEW_CLASS_TAG, 0x8002] {
            let mut bytes = fixture(&[("A", "a.wav", "text"), ("B", "b.wav", "more")], 0);
            bytes[offset..offset + 2].copy_from_slice(&tag.to_le_bytes());
            assert_eq!(
                BankNames::parse(&bytes),
                Err(BankNamesError::UnsupportedObjectTag { cue: 1, tag })
            );
        }
    }

    #[test]
    fn rejects_extended_unicode_and_non_ascii_string_profiles() {
        let first = 14;
        let second = first + 2;
        let third = second + 6;
        for (offset, field) in [
            (first, CueField::Name),
            (second, CueField::WavFilename),
            (third, CueField::Description),
        ] {
            let mut bytes = fixture(&[("A", "a.wav", "text")], 0);
            bytes[offset] = 0xff;
            assert_eq!(
                BankNames::parse(&bytes),
                Err(BankNamesError::UnsupportedStringLength { cue: 0, field })
            );
            let mut bytes = fixture(&[("A", "a.wav", "text")], 0);
            bytes[offset + 1] = 0x80;
            assert_eq!(
                BankNames::parse(&bytes),
                Err(BankNamesError::NonAsciiString { cue: 0, field })
            );
        }
    }

    #[test]
    fn accepts_maximum_short_text_and_reports_overstated_length() {
        let text = "t".repeat(254);
        let bytes = fixture(&[(&text, "name", &text)], 0);
        let names = BankNames::parse(&bytes).unwrap();
        assert_eq!(names.cues()[0].name.len(), 254);
        assert_eq!(names.cues()[0].description.len(), 254);
        let mut bytes = fixture(&[("A", "a.wav", "text")], 0);
        bytes[14] = 254;
        assert!(matches!(
            BankNames::parse(&bytes),
            Err(BankNamesError::Truncated(_))
        ));
    }

    #[test]
    fn rejects_unsafe_filename_components_without_requiring_a_wav_extension() {
        for name in [
            "", ".", "..", "../a.wav", "a/b.wav", "a\\b.wav", "C:a.wav", "NUL.wav", "COM1.wav",
            "CON .wav", "a.", "a ", "a\0.wav",
        ] {
            let bytes = fixture(&[("name", name, "description")], 0);
            assert_eq!(
                BankNames::parse(&bytes),
                Err(BankNamesError::InvalidWavFilename { cue: 0 }),
                "{name:?}"
            );
        }
        let bytes = fixture(&[("name", "relative_name", "description")], 0);
        assert_eq!(
            BankNames::parse(&bytes).unwrap().cues()[0].wav_filename,
            "relative_name"
        );
    }
}
