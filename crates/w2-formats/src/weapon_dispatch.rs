//! Checked frontend WEP row selection and explicit identity reconciliation.
//!
//! Original frontend procedure `0x489805` (RVA `0x89805`), callsite
//! `0x4898a9`, selects dialog `4900 + row` and the corresponding 35-word
//! record.
//! This relation identifies frontend storage and dialogs; gameplay IDs, labels,
//! aliases, hidden entries and unused entries remain unresolved.

use crate::schemes::WEAPON_COUNT;
use crate::weapon_scheme::{WeaponRow, WeaponRowId, WeaponSchemeWords};
use std::fmt;

pub const FIRST_FRONTEND_WEAPON_DIALOG: u16 = 4900;
pub const LAST_FRONTEND_WEAPON_DIALOG: u16 = FIRST_FRONTEND_WEAPON_DIALOG + WEAPON_COUNT as u16 - 1;

/// An input outside the observed frontend weapon dialog domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontendWeaponDialogError {
    pub dialog_id: usize,
}

impl fmt::Display for FrontendWeaponDialogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "frontend weapon dialog {} is outside {}..={}",
            self.dialog_id, FIRST_FRONTEND_WEAPON_DIALOG, LAST_FRONTEND_WEAPON_DIALOG
        )
    }
}

impl std::error::Error for FrontendWeaponDialogError {}

/// A checked dialog in the original frontend's observed `4900..=4937` domain.
///
/// The stored checked row makes both conversions lossless. A dialog ID does not
/// supply a gameplay weapon ID or a weapon name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FrontendWeaponDialogId(WeaponRowId);

impl FrontendWeaponDialogId {
    /// Validate the whole input before narrowing it or selecting scheme data.
    pub fn new(dialog_id: usize) -> Result<Self, FrontendWeaponDialogError> {
        let first = usize::from(FIRST_FRONTEND_WEAPON_DIALOG);
        let last = usize::from(LAST_FRONTEND_WEAPON_DIALOG);
        if !(first..=last).contains(&dialog_id) {
            return Err(FrontendWeaponDialogError { dialog_id });
        }
        WeaponRowId::new(dialog_id - first)
            .map(Self)
            .map_err(|_| FrontendWeaponDialogError { dialog_id })
    }

    /// Original frontend `0x489805`: dialog number is `4900 + row`.
    pub fn from_row(row_id: WeaponRowId) -> Self {
        Self(row_id)
    }

    pub fn value(self) -> u16 {
        FIRST_FRONTEND_WEAPON_DIALOG + self.0.index() as u16
    }

    pub fn row_id(self) -> WeaponRowId {
        self.0
    }

    pub fn iter() -> impl ExactSizeIterator<Item = Self> + DoubleEndedIterator {
        WeaponRowId::iter().map(Self::from_row)
    }
}

impl From<WeaponRowId> for FrontendWeaponDialogId {
    fn from(row_id: WeaponRowId) -> Self {
        Self::from_row(row_id)
    }
}

/// Knowledge of a gameplay identity or classification from current evidence.
///
/// No verified gameplay binding is established for these frontend selections.
/// In particular, equal record bytes do not prove an alias, and different row
/// ordinals do not prove distinct gameplay weapons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponReconciliationKnowledge {
    Unresolved,
}

/// An unresolved identity obligation attached to one exact frontend selection.
///
/// Row and dialog identity remain precise even while every gameplay identity
/// and classification field is explicitly unresolved. This metadata never
/// modifies or supplements the stored scheme words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontendWeaponReconciliation {
    row_id: WeaponRowId,
    dialog_id: FrontendWeaponDialogId,
    pub gameplay_id: WeaponReconciliationKnowledge,
    pub row_label: WeaponReconciliationKnowledge,
    pub alias: WeaponReconciliationKnowledge,
    pub hidden: WeaponReconciliationKnowledge,
    pub unused: WeaponReconciliationKnowledge,
}

impl FrontendWeaponReconciliation {
    pub fn for_row(row_id: WeaponRowId) -> Self {
        Self {
            row_id,
            dialog_id: FrontendWeaponDialogId::from_row(row_id),
            gameplay_id: WeaponReconciliationKnowledge::Unresolved,
            row_label: WeaponReconciliationKnowledge::Unresolved,
            alias: WeaponReconciliationKnowledge::Unresolved,
            hidden: WeaponReconciliationKnowledge::Unresolved,
            unused: WeaponReconciliationKnowledge::Unresolved,
        }
    }

    pub fn row_id(self) -> WeaponRowId {
        self.row_id
    }

    pub fn dialog_id(self) -> FrontendWeaponDialogId {
        self.dialog_id
    }
}

/// One immutable borrowed record selected through the proved frontend relation.
///
/// Selection retains the existing `WeaponRow` byte slice without copying,
/// interpreting unknown words, or assigning a canonical weapon identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontendWeaponSelection<'a> {
    row: WeaponRow<'a>,
}

impl<'a> FrontendWeaponSelection<'a> {
    pub fn from_row(scheme: WeaponSchemeWords<'a>, row_id: WeaponRowId) -> Self {
        Self {
            row: scheme.row(row_id),
        }
    }

    pub fn from_dialog(scheme: WeaponSchemeWords<'a>, dialog_id: FrontendWeaponDialogId) -> Self {
        Self::from_row(scheme, dialog_id.row_id())
    }

    pub fn row(self) -> WeaponRow<'a> {
        self.row
    }

    pub fn dialog_id(self) -> FrontendWeaponDialogId {
        FrontendWeaponDialogId::from_row(self.row.id())
    }

    pub fn reconciliation(self) -> FrontendWeaponReconciliation {
        FrontendWeaponReconciliation::for_row(self.row.id())
    }
}

/// Proved frontend ammo inventory slot, separate from gameplay dispatch identity.
/// Original42baed uses this static38-row table; caller428a9f indexes49bytes.
pub fn frontend_inventory_slot(row: WeaponRowId) -> usize {
    const SLOTS: [usize; WEAPON_COUNT] = [
        1, 2, 5, 6, 7, 34, 8, 37, 9, 10, 11, 12, 13, 14, 15, 17, 18, 38, 21, 22, 23, 24, 27, 26,
        28, 16, 32, 29, 30, 31, 19, 41, 42, 3, 25, 4, 20, 33,
    ];
    SLOTS[row.index()]
}

/// Original ordinary replenishment from rowword0; caller independently resolves
/// the special provider-name profile. No original label or handler is inferred.
pub fn frontend_replenishment(scheme: WeaponSchemeWords<'_>, unlimited_profile: bool) -> [u8; 49] {
    if unlimited_profile {
        return [0xff; 49];
    }
    let mut inventory = [0; 49];
    inventory[45] = 0xff;
    inventory[46] = 0xff;
    for row in WeaponRowId::iter() {
        let raw = scheme
            .row(row)
            .word_at(0)
            .expect("fixed row contains initial stock");
        inventory[frontend_inventory_slot(row)] = if raw == 10 { 0xff } else { raw as u8 };
    }
    inventory
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schemes::WEAPON_RECORD_BYTES;
    use crate::test_fixtures::{set_wep_word, wep};
    use crate::weapon_scheme::WEAPON_WORD_COUNT;

    fn fixture() -> Vec<u8> {
        let mut bytes = wep(0);
        for (index, byte) in bytes[..16].iter_mut().enumerate() {
            *byte = (index as u8).wrapping_mul(19).wrapping_add(7);
        }
        for row in 0..WEAPON_COUNT {
            for word in 0..WEAPON_WORD_COUNT {
                let value = (row as u32)
                    .wrapping_mul(0x8123_4567)
                    .wrapping_add((word as u32).wrapping_mul(0x9123_4567));
                set_wep_word(&mut bytes, row, word, value);
            }
        }
        bytes
    }

    fn assert_unresolved(record: FrontendWeaponReconciliation) {
        let unresolved = WeaponReconciliationKnowledge::Unresolved;
        assert_eq!(record.gameplay_id, unresolved);
        assert_eq!(record.row_label, unresolved);
        assert_eq!(record.alias, unresolved);
        assert_eq!(record.hidden, unresolved);
        assert_eq!(record.unused, unresolved);
    }

    #[test]
    fn mapped_replenishment_retains_unmapped_slots_and_original_narrowing_sentinel() {
        let mut bytes = fixture();
        for (row, value) in [
            (0, 10_u32),
            (1, 0x80000180),
            (2, 0x0000010a),
            (37, 0xffffffff),
        ] {
            let start = 24 + row * WEAPON_RECORD_BYTES;
            bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        let scheme = WeaponSchemeWords::parse(&bytes).unwrap();
        let inventory = frontend_replenishment(scheme, false);
        assert_eq!(inventory[1], 0xff);
        assert_eq!(inventory[2], 0x80);
        assert_eq!(inventory[5], 0x0a);
        assert_eq!(inventory[33], 0xff);
        assert_eq!((inventory[45], inventory[46]), (0xff, 0xff));
        let expected_slots = [
            1, 2, 5, 6, 7, 34, 8, 37, 9, 10, 11, 12, 13, 14, 15, 17, 18, 38, 21, 22, 23, 24, 27,
            26, 28, 16, 32, 29, 30, 31, 19, 41, 42, 3, 25, 4, 20, 33,
        ];
        for (row, slot) in WeaponRowId::iter().zip(expected_slots) {
            assert_eq!(frontend_inventory_slot(row), slot);
            assert_eq!(
                inventory[slot],
                if scheme.row(row).word_at(0).unwrap() == 10 {
                    0xff
                } else {
                    scheme.row(row).word_at(0).unwrap() as u8
                }
            );
        }
        for slot in [0, 35, 36, 39, 40, 43, 44, 47, 48] {
            assert_eq!(inventory[slot], 0);
        }
        assert_eq!(frontend_replenishment(scheme, true), [0xff; 49]);
        assert_eq!(scheme.raw_bytes(), bytes);
    }

    #[test]
    fn all_38_rows_and_dialogs_select_the_same_borrowed_record() {
        let bytes = fixture();
        let scheme = WeaponSchemeWords::parse(&bytes).unwrap();
        assert_eq!(FrontendWeaponDialogId::iter().len(), 38);
        let dialogs = [
            4900, 4901, 4902, 4903, 4904, 4905, 4906, 4907, 4908, 4909, 4910, 4911, 4912, 4913,
            4914, 4915, 4916, 4917, 4918, 4919, 4920, 4921, 4922, 4923, 4924, 4925, 4926, 4927,
            4928, 4929, 4930, 4931, 4932, 4933, 4934, 4935, 4936, 4937,
        ];
        for (index, (row_id, dialog_value)) in WeaponRowId::iter().zip(dialogs).enumerate() {
            let dialog = FrontendWeaponDialogId::new(dialog_value).unwrap();
            assert_eq!(usize::from(dialog.value()), dialog_value);
            assert_eq!(dialog.row_id(), row_id);
            assert_eq!(FrontendWeaponDialogId::from_row(row_id), dialog);
            assert_eq!(FrontendWeaponDialogId::from(row_id), dialog);
            let from_row = FrontendWeaponSelection::from_row(scheme, row_id);
            let from_dialog = FrontendWeaponSelection::from_dialog(scheme, dialog);
            assert_eq!(from_row, from_dialog);
            assert_eq!(from_dialog.row(), scheme.row(row_id));
            assert_eq!(from_dialog.dialog_id(), dialog);
            let start = 24 + index * WEAPON_RECORD_BYTES;
            assert_eq!(
                from_dialog.row().raw_bytes().as_ptr(),
                bytes[start..].as_ptr()
            );
            assert_eq!(
                from_row.row().raw_bytes().as_ptr(),
                from_dialog.row().raw_bytes().as_ptr()
            );
        }
        assert_eq!(FrontendWeaponDialogId::iter().next().unwrap().value(), 4900);
        assert_eq!(
            FrontendWeaponDialogId::iter().next_back().unwrap().value(),
            4937
        );
    }

    #[test]
    fn invalid_dialogs_fail_without_narrowing() {
        // A high word must not turn into valid dialog4900 after a u16 cast.
        let truncated_alias = usize::from(u16::MAX) + 1 + 4900;
        for dialog_id in [
            0,
            37,
            38,
            4899,
            4938,
            usize::from(u16::MAX),
            truncated_alias,
            usize::MAX,
        ] {
            let error = FrontendWeaponDialogError { dialog_id };
            assert_eq!(FrontendWeaponDialogId::new(dialog_id), Err(error));
        }
    }

    #[test]
    fn selection_preserves_guid_and_every_known_or_unknown_word() {
        let mut bytes = fixture();
        let last_word = 24 + 37 * WEAPON_RECORD_BYTES + 34 * 4;
        bytes[last_word..last_word + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let before = bytes.clone();
        let scheme = WeaponSchemeWords::parse(&bytes).unwrap();
        assert_eq!(scheme.guid_prefix().as_ptr(), bytes.as_ptr());
        for dialog in FrontendWeaponDialogId::iter() {
            let selection = FrontendWeaponSelection::from_dialog(scheme, dialog);
            let row = selection.row();
            let start = 24 + row.id().index() * WEAPON_RECORD_BYTES;
            assert_eq!(row.raw_bytes(), &before[start..start + WEAPON_RECORD_BYTES]);
            assert_eq!(row.words().len(), 35);
            for (index, value) in row.words().enumerate() {
                let offset = start + index * 4;
                let expected = u32::from_le_bytes(before[offset..offset + 4].try_into().unwrap());
                assert_eq!(value, expected);
            }
            assert_unresolved(selection.reconciliation());
        }
        assert_eq!(scheme.word_at(37, 34).unwrap(), u32::MAX);
        assert_eq!(scheme.guid_prefix(), &before[..16]);
        assert_eq!(scheme.raw_bytes(), before);
        assert_eq!(bytes, before);
    }

    #[test]
    fn equal_bytes_in_different_rows_do_not_resolve_gameplay_identity_or_aliases() {
        let mut bytes = fixture();
        let first_row = bytes[24..24 + WEAPON_RECORD_BYTES].to_vec();
        let second_start = 24 + WEAPON_RECORD_BYTES;
        bytes[second_start..second_start + WEAPON_RECORD_BYTES].copy_from_slice(&first_row);
        let scheme = WeaponSchemeWords::parse(&bytes).unwrap();
        let select = |dialog| {
            FrontendWeaponSelection::from_dialog(
                scheme,
                FrontendWeaponDialogId::new(dialog).unwrap(),
            )
        };
        let (first, second) = (select(4900), select(4901));
        assert_eq!(first.row().raw_bytes(), second.row().raw_bytes());
        assert_ne!(
            first.row().raw_bytes().as_ptr(),
            second.row().raw_bytes().as_ptr()
        );
        assert_ne!(first.row().id(), second.row().id());
        assert_ne!(first.dialog_id(), second.dialog_id());
        assert_unresolved(first.reconciliation());
        assert_unresolved(second.reconciliation());
        assert_eq!(first.reconciliation().row_id().index(), 0);
        assert_eq!(second.reconciliation().row_id().index(), 1);
    }

    #[test]
    fn every_unresolved_record_retains_its_exact_row_and_dialog() {
        for row_id in WeaponRowId::iter() {
            let record = FrontendWeaponReconciliation::for_row(row_id);
            assert_eq!(record.row_id(), row_id);
            assert_eq!(record.dialog_id().row_id(), row_id);
            assert_eq!(
                usize::from(record.dialog_id().value()),
                4900 + row_id.index()
            );
            assert_unresolved(record);
        }
    }
}
