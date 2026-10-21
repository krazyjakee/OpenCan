//! Lossless OPT editor using the published container, ranges and projection.
use crate::StringErr;
use crate::editor_history::History;
use w2_formats::option_rules::{ImportedOptions, OPTION_CONTROLS};
use w2_formats::schemes::OptionScheme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionEditor {
    applied: ImportedOptions,
    working: ImportedOptions,
    history: History<ImportedOptions, 128>,
}
impl OptionEditor {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let applied = ImportedOptions::parse(bytes).string_err()?;
        Ok(Self {
            working: applied.clone(),
            applied,
            history: History::default(),
        })
    }
    pub fn working_bytes(&self) -> &[u8] {
        self.working.raw_bytes()
    }
    pub fn dirty(&self) -> bool {
        self.applied != self.working
    }
    pub fn value(&self, word: usize) -> Option<i32> {
        OptionScheme::parse(self.working_bytes())
            .ok()?
            .raw_word_at(word)
            .map(|v| v as i32)
    }
    /// Every requested edit is checked before the entire transaction is installed.
    /// Unedited imported outside-domain fields remain byte-identical.
    pub fn edit(&mut self, changes: &[(usize, i32)]) -> Result<(), String> {
        OptionScheme::parse(self.working_bytes()).string_err()?;
        let mut bytes = self.working_bytes().to_vec();
        for &(word, value) in changes {
            let control = OPTION_CONTROLS.get(word).ok_or("Unknown option word")?;
            if !(control.minimum..=control.maximum).contains(&value) {
                return Err(format!(
                    "Option word {word}: allowed input {} through {}; previous draft retained.",
                    control.minimum, control.maximum
                ));
            }
            let start = 7 + word * 4;
            let target = bytes.get_mut(start..start + 4).ok_or(
                "This legacy profile has no word31. Use the explicit frontend migration first.",
            )?;
            target.copy_from_slice(&value.to_le_bytes());
        }
        let next = ImportedOptions::parse(&bytes).string_err()?;
        self.history.commit(&mut self.working, next);
        Ok(())
    }
    /// The only supported legacy conversion is the published131 ->135 zero-tail migration.
    pub fn migrate_frontend(&mut self) -> Result<(), String> {
        let bytes = self.working.frontend_bytes().string_err()?;
        self.preset(&bytes)
    }
    pub fn preset(&mut self, bytes: &[u8]) -> Result<(), String> {
        let next = Self::from_bytes(bytes)?.working;
        if self.working.validated().is_ok() {
            next.validated()
                .map_err(|e| format!("{e}; previous complete draft retained."))?;
        }
        self.history.commit(&mut self.working, next);
        Ok(())
    }
    /// Explicit file import retains unknown profiles/outside-range words without
    /// interpreting them as a valid checked preset or applying them to Setup.
    pub fn import_document(&mut self, bytes: &[u8]) -> Result<(), String> {
        let next = Self::from_bytes(bytes)?.working;
        self.history.commit(&mut self.working, next);
        Ok(())
    }
    pub fn frontend_defaults(&mut self) -> Result<(), String> {
        self.preset(
            ImportedOptions::frontend_defaults()
                .string_err()?
                .raw_bytes(),
        )
    }
    pub fn diagnostic(&self) -> Option<String> {
        self.working.validated().err().map(|e| e.to_string())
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
    pub fn apply(&mut self) -> bool {
        let changed = self.dirty();
        self.applied.clone_from(&self.working);
        self.history.clear();
        changed
    }
    pub fn cancel(&mut self) {
        self.working.clone_from(&self.applied);
        self.history.clear();
    }
}

/// Names are scoped to recovered controls/projections; no unproved units.
pub const OPTION_LABELS: [&str; 32] = [
    "Round time",
    "Turn time",
    "Worm retreat",
    "Rope retreat",
    "Mine count",
    "Mine delay",
    "Dud mines",
    "Wind strength",
    "Friction selection",
    "Replay threshold (word9)",
    "Replay threshold (word10)",
    "Auto replay",
    "Fall damage",
    "Additional shots",
    "Hide time",
    "Water rise per request",
    "Energy reduction",
    "Border",
    "Girder restrict",
    "Worm selection index",
    "Disable extended editing in Chat box",
    "Between-turn pause",
    "Stockpiling",
    "Crate setting (word23)",
    "First-aid setting (word24)",
    "First-aid setting (word25)",
    "Booby traps",
    "Secret weapons",
    "Initial worm health",
    "Artillery",
    "Turn off user selection",
    "Initial hazards (0 Mines,1 OilDrums)",
];

/// Exact insertion order from cached original458a58 dropdown population.
/// These captions identify frontend choices, not gameplay coefficients.
pub fn choice_label(word: usize, value: i32) -> Option<&'static str> {
    let index = usize::try_from(value).ok()?;
    match word {
        8 => [
            "Default",
            "Low",
            "Low-medium",
            "Medium",
            "Medium-high",
            "High",
        ]
        .get(index)
        .copied(),
        19 => ["No choice", "CPU decides", "Player decides"]
            .get(index)
            .copied(),
        _ => None,
    }
}
