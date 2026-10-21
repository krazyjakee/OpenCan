//! Retained, lossless in-memory edits of a checked weapon scheme.
//!
//! Apply changes the retained baseline; Cancel restores it. Neither operation
//! writes files, normalizes imported words, or validates gameplay dispatch.

use crate::StringErr;
use crate::editor_history::History;
use w2_formats::weapon_scheme::{
    OwnedWeaponScheme, WeaponRowId, WeaponSchemeError, WeaponSchemeWords,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponEditor {
    applied: OwnedWeaponScheme,
    working: OwnedWeaponScheme,
    history: History<OwnedWeaponScheme, 128>,
}

impl WeaponEditor {
    /// Import one exact supported record into two fixed-size owned copies.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WeaponSchemeError> {
        let applied = OwnedWeaponScheme::parse(bytes)?;
        let working = applied.clone();
        Ok(Self {
            applied,
            working,
            history: History::default(),
        })
    }

    /// Read pending edits, retaining imported values outside editor ranges.
    pub fn working(&self) -> WeaponSchemeWords<'_> {
        self.working.as_borrowed()
    }

    pub fn dirty(&self) -> bool {
        self.applied != self.working
    }

    /// Change one working word through the verified frontend slider bounds.
    ///
    /// Unknown controls, checkbox controls and out-of-range edits fail before
    /// changing either copy. Import itself does not enforce these UI bounds.
    #[cfg(test)]
    pub fn edit_slider(
        &mut self,
        row: WeaponRowId,
        input_id: u16,
        value: i32,
    ) -> Result<(), WeaponSchemeError> {
        let mut next = self.working.clone();
        next.set_slider_value(row, input_id, value)?;
        self.history.commit(&mut self.working, next);
        Ok(())
    }

    /// Atomic complete-word transaction. Unknown checkbox words remain raw bits,
    /// without a fabricated boolean conversion or gameplay meaning.
    pub fn edit_words(
        &mut self,
        changes: &[(WeaponRowId, w2_formats::weapon_scheme::WeaponWordId, u32)],
    ) -> Result<(), String> {
        let mut next = self.working.clone();
        for &(row, word, value) in changes {
            if let Some(control) =
                w2_formats::weapon_scheme::weapon_controls().find(|c| c.word == word)
                && let Some(range) = control.editor_range
                && !range.contains(value as i32)
            {
                return Err(format!(
                    "Word {}: allowed input {} through {}; previous draft retained.",
                    word.index(),
                    range.minimum,
                    range.maximum
                ));
            }
            next.set_word(row, word, value);
        }
        self.install_checked(next)
    }

    pub fn edit_control(
        &mut self,
        row: WeaponRowId,
        input_id: u16,
        value: i32,
    ) -> Result<(), String> {
        let mut next = self.working.clone();
        next.set_slider_value(row, input_id, value).string_err()?;
        self.install_checked(next)
    }

    fn install_checked(&mut self, next: OwnedWeaponScheme) -> Result<(), String> {
        // A supported complete draft must not become an invalid dependent
        // projection (e.g. a narrowed zero divisor). Unsupported imports stay
        // editable and diagnostic, allowing lossless repair/export.
        let checked = |scheme: &OwnedWeaponScheme| {
            w2_formats::game_weapon_settings::GameWeaponSettings::from_projection(
                &w2_formats::weapon_projection::WeaponProjection::from_scheme(scheme.as_borrowed()),
            )
        };
        if checked(&self.working).is_ok() {
            checked(&next).map_err(|e| format!("{e}; previous complete draft retained."))?;
        }
        self.history.commit(&mut self.working, next);
        Ok(())
    }
    /// A preset is an edit of the current complete draft: dependent failures
    /// cannot replace a supported candidate. Explicit file import is separate.
    pub fn preset(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.install_checked(OwnedWeaponScheme::parse(bytes).string_err()?)
    }
    /// Explicit lossless resource/legacy import, including unsupported settings.
    /// It remains undoable and never changes the applied Setup baseline.
    pub fn import_document(&mut self, bytes: &[u8]) -> Result<(), String> {
        let next = OwnedWeaponScheme::parse(bytes).string_err()?;
        self.history.commit(&mut self.working, next);
        Ok(())
    }
    pub fn diagnostic(&self) -> Option<String> {
        w2_formats::game_weapon_settings::GameWeaponSettings::from_projection(
            &w2_formats::weapon_projection::WeaponProjection::from_scheme(self.working()),
        )
        .err()
        .map(|e| e.to_string())
    }
    pub fn undo(&mut self) -> bool {
        self.history.undo(&mut self.working)
    }
    pub fn redo(&mut self) -> bool {
        self.history.redo(&mut self.working)
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Retain the complete working record as applied; report a byte change.
    pub fn apply(&mut self) -> bool {
        if !self.dirty() {
            self.history.clear();
            return false;
        }
        self.applied.clone_from(&self.working);
        self.history.clear();
        true
    }

    /// Discard pending edits without changing the last applied record.
    pub fn cancel(&mut self) {
        self.working.clone_from(&self.applied);
        self.history.clear();
    }

    /// Full last-applied record, including its original GUID and unknown words.
    pub fn bytes(&self) -> &[u8] {
        self.applied.raw_bytes()
    }
}
