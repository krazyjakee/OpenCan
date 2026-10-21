//! Checked word access and lossless edits for the observed WEP container.
//!
//! Row and word IDs identify positions in a file, not gameplay dispatch IDs or
//! gameplay behavior. Frontend control descriptors name verified stored positions;
//! every stored `u32` bit pattern remains importable without editor-range checks.

use crate::schemes::{
    SchemeError, WEAPON_COUNT, WEAPON_RECORD_BYTES, WEAPON_SCHEME_BYTES, WeaponScheme,
};
use std::fmt;

pub const WEAPON_WORD_COUNT: usize = WEAPON_RECORD_BYTES / 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeaponSchemeError {
    Container(SchemeError),
    RowIndex {
        index: usize,
    },
    WordIndex {
        index: usize,
    },
    UnknownControl {
        input_id: u16,
    },
    NotSlider {
        input_id: u16,
    },
    EditorRange {
        input_id: u16,
        value: i32,
        minimum: i32,
        maximum: i32,
    },
}

impl From<SchemeError> for WeaponSchemeError {
    fn from(error: SchemeError) -> Self {
        Self::Container(error)
    }
}

impl fmt::Display for WeaponSchemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Container(error) => write!(f, "invalid weapon scheme: {error}"),
            Self::RowIndex { index } => {
                write!(f, "weapon row index {index} is outside 0..{WEAPON_COUNT}")
            }
            Self::WordIndex { index } => {
                write!(
                    f,
                    "weapon word index {index} is outside 0..{WEAPON_WORD_COUNT}"
                )
            }
            Self::UnknownControl { input_id } => {
                write!(f, "unknown weapon editor input control {input_id}")
            }
            Self::NotSlider { input_id } => {
                write!(f, "weapon editor input control {input_id} is not a slider")
            }
            Self::EditorRange {
                input_id,
                value,
                minimum,
                maximum,
            } => {
                write!(
                    f,
                    "weapon editor input {input_id} value {value} is outside {minimum}..={maximum}"
                )
            }
        }
    }
}

impl std::error::Error for WeaponSchemeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Container(error) => Some(error),
            Self::RowIndex { .. }
            | Self::WordIndex { .. }
            | Self::UnknownControl { .. }
            | Self::NotSlider { .. }
            | Self::EditorRange { .. } => None,
        }
    }
}

/// A checked file row ordinal. This does not assign a gameplay weapon ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WeaponRowId(u8);

impl WeaponRowId {
    pub fn new(index: usize) -> Result<Self, WeaponSchemeError> {
        if index >= WEAPON_COUNT {
            return Err(WeaponSchemeError::RowIndex { index });
        }
        Ok(Self(index as u8))
    }

    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub fn iter() -> impl ExactSizeIterator<Item = Self> + DoubleEndedIterator {
        (0..WEAPON_COUNT).map(|index| Self(index as u8))
    }
}

/// A checked word ordinal within one row, without a setting-name interpretation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WeaponWordId(u8);

impl WeaponWordId {
    pub fn new(index: usize) -> Result<Self, WeaponSchemeError> {
        if index >= WEAPON_WORD_COUNT {
            return Err(WeaponSchemeError::WordIndex { index });
        }
        Ok(Self(index as u8))
    }

    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub fn iter() -> impl ExactSizeIterator<Item = Self> + DoubleEndedIterator {
        (0..WEAPON_WORD_COUNT).map(|index| Self(index as u8))
    }
}

/// Names recovered from frontend setting labels, without gameplay units or rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponControlField {
    InitialStock,
    WeaponDelay,
    RetreatTime,
    NumberOfShots,
    BulletCount,
    AppearsInCrates,
    WeaponDamage,
    BlastPower,
    ExplosionBias,
    HomingDelay,
    HomingTime,
    WindResponse,
    NumberOfClusters,
    ClusterPower,
    ClusterAngle,
    ClusterDamage,
    OverrideFuse,
    AmountOfFire,
    FireSpreadSpeed,
    FirePeriod,
    PunchPower,
    PunchAngle,
    PunchDamage,
    JumpHeight,
    BallDamage,
    PowerOfBallImpact,
    AngleOfBallImpact,
    TimeOfBall,
    DigTime,
    Bomblets,
    BombDamage,
    BounceValue,
    UnknownCheckbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponControlKind {
    Slider,
    Checkbox,
}

/// Captured frontend slider bounds, not universal valid-file or gameplay bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponEditorRange {
    pub minimum: i32,
    pub maximum: i32,
}

impl WeaponEditorRange {
    pub fn contains(self, value: i32) -> bool {
        (self.minimum..=self.maximum).contains(&value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponControlDescriptor {
    pub base_id: u16,
    pub input_id: u16,
    pub word: WeaponWordId,
    pub field: WeaponControlField,
    pub kind: WeaponControlKind,
    pub editor_range: Option<WeaponEditorRange>,
}

impl WeaponControlDescriptor {
    const fn slider(base_id: u16, field: WeaponControlField, minimum: i32, maximum: i32) -> Self {
        Self {
            base_id,
            input_id: base_id + 1,
            word: WeaponWordId(((base_id - 5000) / 5) as u8),
            field,
            kind: WeaponControlKind::Slider,
            editor_range: Some(WeaponEditorRange { minimum, maximum }),
        }
    }

    const fn checkbox(base_id: u16) -> Self {
        Self {
            base_id,
            input_id: base_id + 1,
            word: WeaponWordId(((base_id - 5000) / 5) as u8),
            field: WeaponControlField::UnknownCheckbox,
            kind: WeaponControlKind::Checkbox,
            editor_range: None,
        }
    }
}

// Original 0x430388/0x4304aa order: 32 sliders, then two checkboxes.
const WEAPON_CONTROLS: [WeaponControlDescriptor; 34] = [
    WeaponControlDescriptor::slider(5000, WeaponControlField::InitialStock, 0, 10),
    WeaponControlDescriptor::slider(5005, WeaponControlField::WeaponDelay, 0, 9),
    WeaponControlDescriptor::slider(5010, WeaponControlField::RetreatTime, 0, 10),
    WeaponControlDescriptor::slider(5025, WeaponControlField::NumberOfShots, 1, 5),
    WeaponControlDescriptor::slider(5030, WeaponControlField::BulletCount, 1, 50),
    WeaponControlDescriptor::slider(5035, WeaponControlField::AppearsInCrates, 0, 100),
    WeaponControlDescriptor::slider(5040, WeaponControlField::WeaponDamage, 5, 100),
    WeaponControlDescriptor::slider(5045, WeaponControlField::BlastPower, 10, 200),
    WeaponControlDescriptor::slider(5050, WeaponControlField::ExplosionBias, 0, 100),
    WeaponControlDescriptor::slider(5055, WeaponControlField::HomingDelay, 0, 2000),
    WeaponControlDescriptor::slider(5060, WeaponControlField::HomingTime, 0, 8000),
    WeaponControlDescriptor::slider(5065, WeaponControlField::WindResponse, 0, 100),
    WeaponControlDescriptor::slider(5075, WeaponControlField::NumberOfClusters, 1, 10),
    WeaponControlDescriptor::slider(5080, WeaponControlField::ClusterPower, 10, 200),
    WeaponControlDescriptor::slider(5085, WeaponControlField::ClusterAngle, 0, 90),
    WeaponControlDescriptor::slider(5090, WeaponControlField::ClusterDamage, 5, 100),
    WeaponControlDescriptor::slider(5095, WeaponControlField::OverrideFuse, 0, 20),
    WeaponControlDescriptor::slider(5100, WeaponControlField::AmountOfFire, 5, 100),
    WeaponControlDescriptor::slider(5105, WeaponControlField::FireSpreadSpeed, 10, 200),
    WeaponControlDescriptor::slider(5110, WeaponControlField::FirePeriod, 10, 200),
    WeaponControlDescriptor::slider(5115, WeaponControlField::PunchPower, 5, 200),
    WeaponControlDescriptor::slider(5120, WeaponControlField::PunchAngle, 0, 90),
    WeaponControlDescriptor::slider(5125, WeaponControlField::PunchDamage, 0, 100),
    WeaponControlDescriptor::slider(5130, WeaponControlField::JumpHeight, 50, 200),
    WeaponControlDescriptor::slider(5135, WeaponControlField::BallDamage, 5, 100),
    WeaponControlDescriptor::slider(5140, WeaponControlField::PowerOfBallImpact, 5, 200),
    WeaponControlDescriptor::slider(5145, WeaponControlField::AngleOfBallImpact, 0, 90),
    WeaponControlDescriptor::slider(5150, WeaponControlField::TimeOfBall, 0, 2500),
    WeaponControlDescriptor::slider(5155, WeaponControlField::DigTime, 0, 5000),
    WeaponControlDescriptor::slider(5160, WeaponControlField::Bomblets, 1, 8),
    WeaponControlDescriptor::slider(5165, WeaponControlField::BombDamage, 5, 100),
    WeaponControlDescriptor::slider(5170, WeaponControlField::BounceValue, 0, 90),
    WeaponControlDescriptor::checkbox(5015),
    WeaponControlDescriptor::checkbox(5070),
];

pub fn weapon_controls()
-> impl ExactSizeIterator<Item = WeaponControlDescriptor> + DoubleEndedIterator {
    WEAPON_CONTROLS.iter().copied()
}

/// Look up the input/widget ID (`base + 1`), not the label/base ID.
pub fn weapon_control(input_id: u16) -> Result<WeaponControlDescriptor, WeaponSchemeError> {
    weapon_controls()
        .find(|descriptor| descriptor.input_id == input_id)
        .ok_or(WeaponSchemeError::UnknownControl { input_id })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponRow<'a> {
    id: WeaponRowId,
    raw: &'a [u8],
}

impl<'a> WeaponRow<'a> {
    pub fn id(self) -> WeaponRowId {
        self.id
    }

    pub fn raw_bytes(self) -> &'a [u8] {
        self.raw
    }

    pub fn word(self, id: WeaponWordId) -> u32 {
        crate::le_u32(self.raw, id.index() * 4)
    }

    pub fn word_at(self, index: usize) -> Result<u32, WeaponSchemeError> {
        Ok(self.word(WeaponWordId::new(index)?))
    }

    pub fn words(self) -> impl ExactSizeIterator<Item = u32> + DoubleEndedIterator + 'a {
        self.raw
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_le_bytes)
    }
}

/// An immutable borrowed view of one complete, checked observed container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponSchemeWords<'a> {
    raw: &'a [u8],
}

impl<'a> WeaponSchemeWords<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, WeaponSchemeError> {
        Ok(Self::from_scheme(&WeaponScheme::parse(bytes)?))
    }

    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), WeaponSchemeError> {
        let (scheme, suffix) = WeaponScheme::parse_prefix(bytes)?;
        Ok((Self::from_scheme(&scheme), suffix))
    }

    pub fn from_scheme(scheme: &WeaponScheme<'a>) -> Self {
        Self {
            raw: scheme.raw_bytes(),
        }
    }

    pub fn raw_bytes(self) -> &'a [u8] {
        self.raw
    }

    pub fn guid_prefix(self) -> &'a [u8] {
        &self.raw[..16]
    }

    pub fn row(self, id: WeaponRowId) -> WeaponRow<'a> {
        let start = 24 + id.index() * WEAPON_RECORD_BYTES;
        WeaponRow {
            id,
            raw: &self.raw[start..start + WEAPON_RECORD_BYTES],
        }
    }

    pub fn rows(self) -> impl ExactSizeIterator<Item = WeaponRow<'a>> + DoubleEndedIterator + 'a {
        WeaponRowId::iter().map(move |id| self.row(id))
    }

    pub fn word(self, row: WeaponRowId, word: WeaponWordId) -> u32 {
        self.row(row).word(word)
    }

    pub fn word_at(self, row: usize, word: usize) -> Result<u32, WeaponSchemeError> {
        Ok(self.word(WeaponRowId::new(row)?, WeaponWordId::new(word)?))
    }

    /// Copy all 5,344 bytes into bounded owned storage without allocating.
    pub fn to_owned(self) -> OwnedWeaponScheme {
        let mut raw = [0; WEAPON_SCHEME_BYTES];
        raw.copy_from_slice(self.raw);
        OwnedWeaponScheme { raw }
    }
}

/// Explicit editable copy; each update changes exactly one stored word.
///
/// Prefix bytes and all unselected words are retained. This does not validate
/// gameplay ranges, reinterpret a version, or provide original default values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWeaponScheme {
    raw: [u8; WEAPON_SCHEME_BYTES],
}

impl OwnedWeaponScheme {
    pub fn parse(bytes: &[u8]) -> Result<Self, WeaponSchemeError> {
        Ok(WeaponSchemeWords::parse(bytes)?.to_owned())
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw
    }

    pub fn as_borrowed(&self) -> WeaponSchemeWords<'_> {
        // The only constructor imports a checked complete record, and setters
        // address row words only. The checked marker and length cannot change.
        WeaponSchemeWords { raw: &self.raw }
    }

    pub fn set_word(&mut self, row: WeaponRowId, word: WeaponWordId, value: u32) {
        let start = 24 + row.index() * WEAPON_RECORD_BYTES + word.index() * 4;
        self.raw[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// Validate both numeric indices before changing any bytes.
    pub fn set_word_at(
        &mut self,
        row: usize,
        word: usize,
        value: u32,
    ) -> Result<(), WeaponSchemeError> {
        let row = WeaponRowId::new(row)?;
        let word = WeaponWordId::new(word)?;
        self.set_word(row, word, value);
        Ok(())
    }

    /// Explicit editor update; apply the captured slider range before mutation.
    ///
    /// This defensive edit policy does not reject out-of-range imported words.
    pub fn set_slider_value(
        &mut self,
        row: WeaponRowId,
        input_id: u16,
        value: i32,
    ) -> Result<(), WeaponSchemeError> {
        let descriptor = weapon_control(input_id)?;
        let range = descriptor
            .editor_range
            .ok_or(WeaponSchemeError::NotSlider { input_id })?;
        if !range.contains(value) {
            return Err(WeaponSchemeError::EditorRange {
                input_id,
                value,
                minimum: range.minimum,
                maximum: range.maximum,
            });
        }
        self.set_word(row, descriptor.word, value as u32);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut bytes: Vec<_> = (0..WEAPON_SCHEME_BYTES)
            .map(|index| (index as u8).wrapping_mul(71).wrapping_add(19))
            .collect();
        bytes[16..24].copy_from_slice(b"WEPFILE\0");
        bytes
    }

    #[test]
    fn checked_ids_cover_exact_file_ordinals_and_reject_extreme_indices() {
        assert_eq!(
            WeaponRowId::iter()
                .map(WeaponRowId::index)
                .collect::<Vec<_>>(),
            (0..38).collect::<Vec<_>>()
        );
        assert_eq!(
            WeaponWordId::iter()
                .map(WeaponWordId::index)
                .collect::<Vec<_>>(),
            (0..35).collect::<Vec<_>>()
        );
        for index in [38, usize::MAX] {
            assert_eq!(
                WeaponRowId::new(index),
                Err(WeaponSchemeError::RowIndex { index })
            );
        }
        for index in [35, usize::MAX] {
            assert_eq!(
                WeaponWordId::new(index),
                Err(WeaponSchemeError::WordIndex { index })
            );
        }
        assert_eq!(WeaponRowId::iter().next_back().unwrap().index(), 37);
        assert_eq!(WeaponWordId::iter().next_back().unwrap().index(), 34);
    }

    #[test]
    fn borrows_every_row_word_and_guid_without_changing_unknown_bits() {
        let bytes = fixture();
        let existing = WeaponScheme::parse(&bytes).unwrap();
        let view = WeaponSchemeWords::from_scheme(&existing);
        assert_eq!(view.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(view.guid_prefix(), &bytes[..16]);
        assert_eq!(view.rows().len(), 38);
        for row in view.rows() {
            let start = 24 + row.id().index() * 140;
            assert_eq!(row.raw_bytes().as_ptr(), bytes[start..].as_ptr());
            assert_eq!(row.words().len(), 35);
            for (index, value) in row.words().enumerate() {
                assert_eq!(value, crate::le_u32(&bytes, start + index * 4));
                assert_eq!(row.word_at(index).unwrap(), value);
                assert_eq!(view.word_at(row.id().index(), index).unwrap(), value);
            }
        }
    }

    #[test]
    fn uses_existing_marker_length_and_prefix_validation() {
        let mut bytes = fixture();
        for length in [0, 15, 16, 23, 24, WEAPON_SCHEME_BYTES - 1] {
            assert!(matches!(
                WeaponSchemeWords::parse(&bytes[..length]),
                Err(WeaponSchemeError::Container(SchemeError::Truncated(_)))
            ));
        }
        bytes.push(0x81);
        assert_eq!(
            WeaponSchemeWords::parse(&bytes),
            Err(WeaponSchemeError::Container(
                SchemeError::UnsupportedLength {
                    actual: WEAPON_SCHEME_BYTES + 1
                }
            ))
        );
        let (view, suffix) = WeaponSchemeWords::parse_prefix(&bytes).unwrap();
        assert_eq!(view.raw_bytes(), &bytes[..WEAPON_SCHEME_BYTES]);
        assert_eq!(suffix, &[0x81]);
        assert_eq!(suffix.as_ptr(), bytes[WEAPON_SCHEME_BYTES..].as_ptr());
        bytes[23] = 1;
        assert_eq!(
            WeaponSchemeWords::parse_prefix(&bytes),
            Err(WeaponSchemeError::Container(SchemeError::WrongSignature))
        );
    }

    #[test]
    fn owned_edit_changes_exactly_one_word_and_keeps_source_and_metadata() {
        let bytes = fixture();
        let borrowed = WeaponSchemeWords::parse(&bytes).unwrap();
        let mut owned = borrowed.to_owned();
        assert_ne!(owned.raw_bytes().as_ptr(), bytes.as_ptr());
        let mut expected = bytes.clone();
        for (row, word, value) in [(0, 0, 0), (17, 22, 0x80000000), (37, 34, u32::MAX)] {
            owned.set_word_at(row, word, value).unwrap();
            crate::test_fixtures::set_wep_word(&mut expected, row, word, value);
            assert_eq!(owned.raw_bytes(), expected);
            assert_eq!(owned.as_borrowed().word_at(row, word).unwrap(), value);
        }
        assert_eq!(owned.as_borrowed().guid_prefix(), borrowed.guid_prefix());
        assert_eq!(&owned.raw_bytes()[16..24], b"WEPFILE\0");
        assert_eq!(borrowed.raw_bytes(), fixture());
    }

    #[test]
    fn invalid_read_or_update_indices_are_typed_and_never_mutate() {
        let bytes = fixture();
        let mut owned = OwnedWeaponScheme::parse(&bytes).unwrap();
        for (row, word, error) in [
            (38, 0, WeaponSchemeError::RowIndex { index: 38 }),
            (
                usize::MAX,
                0,
                WeaponSchemeError::RowIndex { index: usize::MAX },
            ),
            (0, 35, WeaponSchemeError::WordIndex { index: 35 }),
            (
                37,
                usize::MAX,
                WeaponSchemeError::WordIndex { index: usize::MAX },
            ),
        ] {
            assert_eq!(owned.as_borrowed().word_at(row, word), Err(error.clone()));
            assert_eq!(owned.set_word_at(row, word, 0), Err(error));
            assert_eq!(owned.raw_bytes(), bytes);
        }
    }

    #[test]
    fn raw_word_updates_preserve_full_unsigned_and_signed_bit_patterns() {
        let mut owned = OwnedWeaponScheme::parse(&fixture()).unwrap();
        let row = WeaponRowId::new(3).unwrap();
        for (index, value) in [0, 1, 0x7fffffff, 0x80000000, 0xfffffffe, u32::MAX]
            .into_iter()
            .enumerate()
        {
            let word = WeaponWordId::new(index).unwrap();
            owned.set_word(row, word, value);
            assert_eq!(owned.as_borrowed().word(row, word), value);
        }
        assert_eq!(
            owned.as_borrowed().row(row).word_at(35),
            Err(WeaponSchemeError::WordIndex { index: 35 })
        );
    }

    #[test]
    fn descriptors_bind_34_unique_words_and_leave_word_four_unreferenced() {
        let descriptors: Vec<_> = weapon_controls().collect();
        assert_eq!(descriptors.len(), 34);
        let mut visited = [false; WEAPON_WORD_COUNT];
        for descriptor in &descriptors {
            let word = descriptor.word.index();
            assert!(!visited[word]);
            visited[word] = true;
            assert_eq!(word, usize::from((descriptor.base_id - 5000) / 5));
            assert_eq!(descriptor.input_id, descriptor.base_id + 1);
            assert_eq!(weapon_control(descriptor.input_id).unwrap(), *descriptor);
        }
        assert!(!visited[4]);
        assert_eq!(visited.iter().filter(|value| **value).count(), 34);
        assert!(descriptors[..32].iter().all(|descriptor| {
            descriptor.kind == WeaponControlKind::Slider && descriptor.editor_range.is_some()
        }));
        for (descriptor, base_id, word) in [(descriptors[32], 5015, 3), (descriptors[33], 5070, 14)]
        {
            assert_eq!(descriptor.base_id, base_id);
            assert_eq!(descriptor.word.index(), word);
            assert_eq!(descriptor.field, WeaponControlField::UnknownCheckbox);
            assert_eq!(descriptor.kind, WeaponControlKind::Checkbox);
            assert_eq!(descriptor.editor_range, None);
        }
    }

    #[test]
    fn explicit_editor_updates_check_every_slider_boundary_before_mutation() {
        let row = WeaponRowId::new(9).unwrap();
        let mut owned = OwnedWeaponScheme::parse(&fixture()).unwrap();
        for descriptor in weapon_controls().take(32) {
            let range = descriptor.editor_range.unwrap();
            for value in [range.minimum, range.maximum] {
                owned
                    .set_slider_value(row, descriptor.input_id, value)
                    .unwrap();
                assert_eq!(owned.as_borrowed().word(row, descriptor.word), value as u32);
            }
            let before = owned.clone();
            for value in [range.minimum - 1, range.maximum + 1, i32::MIN, i32::MAX] {
                assert_eq!(
                    owned.set_slider_value(row, descriptor.input_id, value),
                    Err(WeaponSchemeError::EditorRange {
                        input_id: descriptor.input_id,
                        value,
                        minimum: range.minimum,
                        maximum: range.maximum,
                    })
                );
                assert_eq!(owned, before);
            }
        }
        let before = owned.clone();
        for input_id in [5000, 5021, u16::MAX] {
            assert_eq!(
                owned.set_slider_value(row, input_id, 0),
                Err(WeaponSchemeError::UnknownControl { input_id })
            );
            assert_eq!(owned, before);
        }
        for input_id in [5016, 5071] {
            assert_eq!(
                owned.set_slider_value(row, input_id, 0),
                Err(WeaponSchemeError::NotSlider { input_id })
            );
            assert_eq!(owned, before);
        }
    }
}
