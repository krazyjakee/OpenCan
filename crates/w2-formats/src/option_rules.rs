//! Immutable option values checked against the recovered frontend controls.
//!
//! Control domains do not establish physics units or gameplay transformations.
//! Unsupported payload profiles remain available through the lossless import.

use crate::schemes::{OptionProfile, OptionScheme, SchemeError};
use std::fmt;

pub const MAX_OPTION_IMPORT_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionControl {
    pub word: usize,
    pub control_id: u16,
    pub minimum: i32,
    pub maximum: i32,
}

/// Original 458e2b ranges, 4593f1 stores, and populated dropdown domains.
/// Checkbox domains describe the supported two-state frontend import policy.
pub const OPTION_CONTROLS: [OptionControl; 32] = [
    control(0, 0x898, 0, 30),
    control(1, 0x89a, 15, 90),
    control(2, 0x89c, 0, 5),
    control(3, 0x89e, 0, 5),
    control(4, 0x8a0, 0, 8),
    control(5, 0x8a2, -1, 3),
    control(6, 0x800, 0, 1),
    control(7, 0x8a4, 0, 100),
    control(8, 0x808, 0, 5),
    control(9, 0x8a6, 1, 10),
    control(10, 0x8a8, 10, 999),
    control(11, 0x80e, 0, 1),
    control(12, 0x8ac, 0, 100),
    control(13, 0x8aa, 0, 9),
    control(14, 0x80b, 0, 1),
    control(15, 0x8ae, 0, 32),
    control(16, 0x80c, 0, 1),
    control(17, 0x819, 0, 1),
    control(18, 0x818, 0, 1),
    control(19, 0x816, 0, 2),
    control(20, 0x822, 0, 1),
    control(21, 0x8b0, 0, 15),
    control(22, 0x827, 0, 1),
    control(23, 0x8b2, 0, 100),
    control(24, 0x8b4, 0, 100),
    control(25, 0x8b6, 10, 100),
    control(26, 0x831, 0, 1),
    control(27, 0x84b, 0, 1),
    control(28, 0x8b8, 1, 200),
    control(29, 0x824, 0, 1),
    control(30, 0x8c6, 0, 1),
    control(31, 0x801, 0, 1),
];

const fn control(word: usize, control_id: u16, minimum: i32, maximum: i32) -> OptionControl {
    OptionControl {
        word,
        control_id,
        minimum,
        maximum,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionRulesError {
    Container(SchemeError),
    ImportTooLarge {
        bytes: usize,
    },
    AllocationFailed,
    ControlRange {
        word: usize,
        control_id: u16,
        value: i32,
        minimum: i32,
        maximum: i32,
    },
}

impl fmt::Display for OptionRulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Container(error) => error.fmt(f),
            Self::ImportTooLarge { bytes } => write!(
                f,
                "Option import has {bytes} bytes; limit is {MAX_OPTION_IMPORT_BYTES}"
            ),
            Self::AllocationFailed => f.write_str("Could not retain option bytes"),
            Self::ControlRange {
                word,
                control_id,
                value,
                minimum,
                maximum,
            } => write!(
                f,
                "Option word {word} (control {control_id:#x}) is {value}; supported frontend range is {minimum}..={maximum}"
            ),
        }
    }
}

impl std::error::Error for OptionRulesError {}

/// Bounded exact bytes, including unclassified payload sizes. No version word
/// is invented: the observed originals have a marker and physical profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedOptions {
    bytes: Vec<u8>,
}

impl ImportedOptions {
    /// Recovered 41d7fe initialization: DAT resource121 supplies the common
    /// settings, then the initializer explicitly overrides the last word to0.
    pub fn frontend_defaults() -> Result<Self, OptionRulesError> {
        let settings: [i32; 32] = [
            10, 60, 4, 3, 8, -1, 1, 50, 0, 3, 250, 1, 20, 3, 0, 16, 1, 0, 0, 2, 0, 10, 0, 15, 25,
            25, 1, 1, 100, 0, 0, 0,
        ];
        let mut bytes = [0; 135];
        bytes[..7].copy_from_slice(b"OPTFILE");
        for (word, value) in settings.into_iter().enumerate() {
            bytes[7 + word * 4..11 + word * 4].copy_from_slice(&value.to_le_bytes());
        }
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, OptionRulesError> {
        if bytes.len() > MAX_OPTION_IMPORT_BYTES {
            return Err(OptionRulesError::ImportTooLarge { bytes: bytes.len() });
        }
        let mut reader = crate::Reader::new(bytes);
        let marker = reader
            .take(7)
            .map_err(|error| OptionRulesError::Container(SchemeError::Truncated(error)))?;
        if marker != b"OPTFILE" {
            return Err(OptionRulesError::Container(SchemeError::WrongSignature));
        }
        let mut retained = Vec::new();
        retained
            .try_reserve_exact(bytes.len())
            .map_err(|_| OptionRulesError::AllocationFailed)?;
        retained.extend_from_slice(bytes);
        Ok(Self { bytes: retained })
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Unknown profiles stay lossless, but cannot enter the checked control view.
    pub fn validated(&self) -> Result<RuleConfiguration<'_>, OptionRulesError> {
        RuleConfiguration::parse(&self.bytes)
    }

    /// Explicit recovered 420b2a migration. The retained original stays intact.
    /// Existing frontend128 input is copied exactly; supplied124 gains zero.
    pub fn frontend_bytes(&self) -> Result<[u8; 135], OptionRulesError> {
        let scheme = OptionScheme::parse(&self.bytes).map_err(OptionRulesError::Container)?;
        let mut bytes = [0; 135];
        bytes[..scheme.raw_bytes().len()].copy_from_slice(scheme.raw_bytes());
        Ok(bytes)
    }
}

/// Borrowed immutable frontend rule values. Missing word31 stays absent in the
/// supplied124 profile; it is never padded with an alleged default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleConfiguration<'a> {
    scheme: OptionScheme<'a>,
}

impl<'a> RuleConfiguration<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, OptionRulesError> {
        let scheme = OptionScheme::parse(bytes).map_err(OptionRulesError::Container)?;
        for descriptor in OPTION_CONTROLS {
            let Some(bits) = scheme.raw_word_at(descriptor.word) else {
                continue;
            };
            let value = bits as i32;
            if !(descriptor.minimum..=descriptor.maximum).contains(&value) {
                return Err(OptionRulesError::ControlRange {
                    word: descriptor.word,
                    control_id: descriptor.control_id,
                    value,
                    minimum: descriptor.minimum,
                    maximum: descriptor.maximum,
                });
            }
        }
        Ok(Self { scheme })
    }

    pub fn profile(&self) -> OptionProfile {
        self.scheme.profile()
    }
    pub fn raw_bytes(&self) -> &'a [u8] {
        self.scheme.raw_bytes()
    }
    pub fn value(&self, word: usize) -> Option<i32> {
        self.scheme.raw_word_at(word).map(|value| value as i32)
    }
    /// Explicit legacy migration supplies exactly word31=0; raw value remains
    /// absent and raw bytes keep their original profile.
    pub fn effective_value(&self, word: usize) -> Option<i32> {
        self.value(word).or_else(|| (word == 31).then_some(0))
    }
    pub fn round_time(&self) -> i32 {
        self.value(0).expect("checked common field")
    }
    pub fn turn_time(&self) -> i32 {
        self.value(1).expect("checked common field")
    }
    pub fn worm_retreat(&self) -> i32 {
        self.value(2).expect("checked common field")
    }
    pub fn rope_retreat(&self) -> i32 {
        self.value(3).expect("checked common field")
    }
    pub fn wind_strength(&self) -> i32 {
        self.value(7).expect("checked common field")
    }
    /// Dropdown index, not an invented friction coefficient.
    pub fn friction_selection(&self) -> i32 {
        self.value(8).expect("checked common field")
    }
    pub fn fall_damage(&self) -> i32 {
        self.value(12).expect("checked common field")
    }
    /// Original42bb04 multiplies the round setting by60 into a16-bit field.
    pub fn round_seconds(&self) -> u16 {
        (self.round_time() * 60) as u16
    }
    pub fn turn_seconds(&self) -> u16 {
        self.turn_time() as u16
    }
    /// Original42bd87 conditionally resolves a terrain service for selection0,
    /// otherwise retaining96. Caller supplies that resolved/retained value.
    /// Selections1..5
    /// produce101-2*index. The result is a frontend GAME byte, not a guessed
    /// simulation friction coefficient.
    pub fn game_friction_byte(&self, terrain_friction: i32) -> u8 {
        let selection = self.friction_selection();
        if selection == 0 {
            terrain_friction as u8
        } else {
            (101 - 2 * selection) as u8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(words: usize) -> Vec<u8> {
        let mut bytes = b"OPTFILE".to_vec();
        for descriptor in OPTION_CONTROLS.into_iter().take(words) {
            bytes.extend_from_slice(&descriptor.minimum.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn each_actual_control_domain_rejects_neighbors_and_accepts_both_boundaries() {
        for descriptor in OPTION_CONTROLS {
            for value in [
                descriptor.minimum - 1,
                descriptor.minimum,
                descriptor.maximum,
                descriptor.maximum + 1,
                i32::MIN,
                i32::MAX,
            ] {
                let mut bytes = fixture(32);
                let start = 7 + descriptor.word * 4;
                bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
                let original = bytes.clone();
                let result = RuleConfiguration::parse(&bytes);
                if (descriptor.minimum..=descriptor.maximum).contains(&value) {
                    let config = result.unwrap();
                    assert_eq!(config.value(descriptor.word), Some(value));
                    assert_eq!(config.raw_bytes().as_ptr(), bytes.as_ptr());
                } else {
                    assert_eq!(
                        result,
                        Err(OptionRulesError::ControlRange {
                            word: descriptor.word,
                            control_id: descriptor.control_id,
                            value,
                            minimum: descriptor.minimum,
                            maximum: descriptor.maximum
                        })
                    );
                }
                assert_eq!(bytes, original);
            }
        }
    }

    #[test]
    fn shorter_profile_retains_absence_and_named_fields_read_exact_words() {
        let mut bytes = fixture(31);
        for (word, value) in [
            (0, 27_i32),
            (1, 66),
            (2, 3),
            (3, 4),
            (7, 83),
            (8, 5),
            (12, 72),
        ] {
            bytes[7 + word * 4..11 + word * 4].copy_from_slice(&value.to_le_bytes());
        }
        let config = RuleConfiguration::parse(&bytes).unwrap();
        assert_eq!(config.profile(), OptionProfile::Supplied124);
        assert_eq!(
            (
                config.round_time(),
                config.turn_time(),
                config.worm_retreat(),
                config.rope_retreat()
            ),
            (27, 66, 3, 4)
        );
        assert_eq!(
            (
                config.wind_strength(),
                config.friction_selection(),
                config.fall_damage()
            ),
            (83, 5, 72)
        );
        assert_eq!(config.value(31), None);
        assert_eq!(config.value(usize::MAX), None);
        assert_eq!(config.raw_bytes(), bytes);
    }

    #[test]
    fn unknown_profile_and_outside_domain_values_remain_lossless_and_unusable() {
        let mut unknown = b"OPTFILE".to_vec();
        unknown.extend_from_slice(&[0x81, 0xfe, 0x43, 0x92, 0x01]);
        let imported = ImportedOptions::parse(&unknown).unwrap();
        assert_eq!(imported.raw_bytes(), unknown);
        assert!(matches!(
            imported.validated(),
            Err(OptionRulesError::Container(
                SchemeError::UnsupportedLength { actual: 12 }
            ))
        ));
        unknown.fill(0);
        assert_eq!(imported.raw_bytes()[7..], [0x81, 0xfe, 0x43, 0x92, 0x01]);
        let mut invalid = fixture(32);
        invalid[7..11].copy_from_slice(&u32::MAX.to_le_bytes());
        let imported = ImportedOptions::parse(&invalid).unwrap();
        assert_eq!(imported.raw_bytes(), invalid);
        assert!(matches!(
            imported.validated(),
            Err(OptionRulesError::ControlRange {
                word: 0,
                value: -1,
                ..
            })
        ));
    }

    #[test]
    fn explicit_legacy_migration_preserves_common_bytes_and_only_adds_proven_zero() {
        let legacy = fixture(31);
        let imported = ImportedOptions::parse(&legacy).unwrap();
        let migrated = imported.frontend_bytes().unwrap();
        assert_eq!(&migrated[..131], legacy);
        assert_eq!(&migrated[131..], &[0; 4]);
        assert_eq!(imported.raw_bytes(), legacy);
        assert_eq!(imported.validated().unwrap().value(31), None);
        assert_eq!(imported.validated().unwrap().effective_value(31), Some(0));
        let mut frontend = fixture(32);
        frontend[131..135].copy_from_slice(&1_i32.to_le_bytes());
        let imported = ImportedOptions::parse(&frontend).unwrap();
        assert_eq!(imported.frontend_bytes().unwrap().as_slice(), frontend);
        assert_eq!(imported.validated().unwrap().effective_value(31), Some(1));
    }

    #[test]
    fn marker_size_and_complete_profile_are_checked_before_any_rule_access() {
        let bytes = fixture(32);
        for end in 0..bytes.len() {
            if end != 131 {
                assert!(RuleConfiguration::parse(&bytes[..end]).is_err());
            }
        }
        let mut bad = bytes;
        bad[0] = b'x';
        assert_eq!(
            ImportedOptions::parse(&bad),
            Err(OptionRulesError::Container(SchemeError::WrongSignature))
        );
        assert!(matches!(
            ImportedOptions::parse(&vec![0; MAX_OPTION_IMPORT_BYTES + 1]),
            Err(OptionRulesError::ImportTooLarge { .. })
        ));
    }

    #[test]
    fn recovered_defaults_and_game_conversions_use_real_control_values() {
        let imported = ImportedOptions::frontend_defaults().unwrap();
        let rules = imported.validated().unwrap();
        assert_eq!(
            (
                rules.round_time(),
                rules.round_seconds(),
                rules.turn_seconds()
            ),
            (10, 600, 60)
        );
        assert_eq!(
            (
                rules.worm_retreat(),
                rules.rope_retreat(),
                rules.wind_strength(),
                rules.fall_damage()
            ),
            (4, 3, 50, 20)
        );
        assert_eq!(rules.value(31), Some(0));
        assert_eq!(rules.game_friction_byte(93), 93);
        assert_eq!(rules.game_friction_byte(-1), 255);
        for (selection, expected) in [(1_i32, 99_u8), (2, 97), (3, 95), (4, 93), (5, 91)] {
            let mut bytes = imported.raw_bytes().to_vec();
            bytes[39..43].copy_from_slice(&selection.to_le_bytes());
            let rules = RuleConfiguration::parse(&bytes).unwrap();
            assert_eq!(rules.game_friction_byte(i32::MIN), expected);
        }
    }
}
