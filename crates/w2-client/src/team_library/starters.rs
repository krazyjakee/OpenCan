//! Owned first-run names, built through the ordinary team editor.

use super::{TeamEditor, TeamFields, TeamLibrary};

impl TeamLibrary {
    /// Built-in human teams for a profile with no saved library. These are
    /// editable defaults, not records imported from the original installation.
    pub fn starter_teams() -> Self {
        let mut editor = TeamEditor::new(Self::default());
        for player in 1..=2 {
            let id = editor.create().expect("two starter teams fit the library");
            let mut fields = TeamFields::from_record(editor.library().team(id).unwrap().record());
            fields.name = format!("Player {player}");
            fields.worms = std::array::from_fn(|worm| format!("P{player} Worm {}", worm + 1));
            editor
                .edit(id, &fields)
                .expect("bounded ASCII starter names");
        }
        editor.working
    }
}
