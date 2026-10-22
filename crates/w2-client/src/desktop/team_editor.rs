//! Normal Library/Setup team editor. All gameplay admission uses Shell's
//! existing imported-team consumer, including exact duplicate-name checks.
use super::hotseat::scroll_focused;
use super::*;
use crate::StringErr;
use crate::team_library::{TeamEditor, TeamFields, TeamLibrary, display_narrow};

pub(in crate::desktop) mod ai_games;
mod competition;
mod frontend;
pub(in crate::desktop) mod menu_access;
pub(super) mod rankings;
// The Setup roster remembered between launches.
mod setup_memory;
mod starters;
mod storage;

pub(super) struct TeamPanel {
    editor: TeamEditor,
    selected: Option<u64>,
    fields: Option<TeamFields>,
    slots: [Option<u64>; 6],
    initialized: bool,
    setup_defaults_checked: bool,
    message: String,
    pending: Option<ContentOperation>,
    back_after_save: bool,
    bank_picker: Option<fn(&mut DesktopShell, &mut ui::Ui)>,
    frontend_more: bool,
    frontend_request: Option<frontend::PendingTeam>,
    frontend_library_ready: bool,
    frontend_more_from_bank: bool,
    frontend_restore_more: bool,
    frontend_restore_bank: bool,
    frontend_delete: Option<u64>,
    frontend_reload: bool,
    frontend_restore_file: Option<ui::Id>,
    frontend_cpu_difficulty: i32,
}

enum ContentOperation {
    Load,
    Save(TeamLibrary),
}

impl Default for TeamPanel {
    fn default() -> Self {
        Self {
            editor: TeamEditor::new(TeamLibrary::default()),
            selected: None,
            fields: None,
            slots: [None; 6],
            initialized: false,
            setup_defaults_checked: false,
            message:
                "Save the library to keep teams after restarting. Cancel discards unsaved changes."
                    .to_owned(),
            pending: None,
            back_after_save: false,
            bank_picker: None,
            frontend_more: false,
            frontend_request: None,
            frontend_library_ready: false,
            frontend_more_from_bank: false,
            frontend_restore_more: false,
            frontend_restore_bank: false,
            frontend_delete: None,
            frontend_reload: false,
            frontend_restore_file: None,
            frontend_cpu_difficulty: 50,
        }
    }
}

impl TeamPanel {
    fn select(&mut self, id: Option<u64>) {
        self.selected = id.filter(|id| self.editor.library().team(*id).is_ok());
        self.fields = self
            .selected
            .and_then(|id| self.editor.library().team(id).ok())
            .map(|team| TeamFields::from_record(team.record()));
        // Original 480fd0 keeps the Human/Computer radio separately from its
        // difficulty word, initially 50. Human toggling must not erase it.
        self.frontend_cpu_difficulty = self
            .fields
            .as_ref()
            .map(|fields| fields.cpu)
            .filter(|cpu| *cpu != 0)
            .unwrap_or(50);
    }
    fn commit_fields(&mut self) -> Result<(), String> {
        if let (Some(id), Some(fields)) = (self.selected, &self.fields) {
            self.editor.edit(id, fields)?;
        }
        Ok(())
    }
    /// Teams in the loaded library, once it has loaded.
    pub(super) fn library_count(&self) -> Option<usize> {
        self.frontend_library_ready
            .then(|| self.editor.library().teams().len())
    }

    pub(super) fn cancel(&mut self) {
        self.editor.cancel();
        self.slots = [None; 6];
        self.select(None);
        self.message = "Unsaved team edits discarded. Saved library retained.".to_owned();
    }
    fn import(&mut self, import: &crate::team_import::TeamImport) -> Result<Vec<u64>, String> {
        let mut next = self.editor.clone();
        if let (Some(id), Some(fields)) = (self.selected, &self.fields) {
            next.edit(id, fields)?;
        }
        let ids = next.import(import.raw_bytes())?;
        self.editor = next;
        if let Some(id) = ids.first() {
            self.select(Some(*id));
        }
        self.message = format!("Added {} teams. Save the library to keep them.", ids.len());
        Ok(ids)
    }
    fn team_label(&self, id: u64) -> String {
        match self.editor.library().team(id) {
            Ok(team) => format!(
                "{} · Library ID {}",
                display_narrow(
                    team.record()
                        .team_name()
                        .unwrap_or(team.record().team_name_window())
                ),
                id
            ),
            Err(_) => "Deleted team — choose a replacement".to_owned(),
        }
    }
}

impl DesktopShell {
    /// Sound-bank editor adoption seam. Its owner supplies saved/original bank
    /// choices and Open/return navigation without access to TeamPanel fields.
    pub fn install_team_bank_picker(&mut self, draw: fn(&mut DesktopShell, &mut ui::Ui)) {
        self.team_panel.bank_picker = Some(draw);
    }

    /// The bank owner validates both its name and persisted availability before
    /// the team transaction changes. Failure preserves working and field owners.
    pub fn assign_team_bank_choice(
        &mut self,
        name: &str,
        validate: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        validate(name)?;
        let encoded = w2_formats::legacy_text::encode_windows1252(name)
            .map_err(|error| format!("Speech bank names use Windows-1252: {error}"))?;
        if name.is_empty()
            || encoded.len() > 32
            || name.contains(['/', '\\', '\0'])
            || matches!(name, "." | "..")
        {
            return Err(
                "Choose an available speech bank with a safe name of 1–32 Windows-1252 bytes."
                    .to_owned(),
            );
        }
        // The same checked Windows path policy admits only one retained bank
        // folder; character encoding cannot grant traversal or aliases.
        w2_assets::AssetPath::parse(name).string_err()?;
        let id = self
            .team_panel
            .selected
            .ok_or("Choose a team before assigning a speech bank.")?;
        let mut fields = self
            .team_panel
            .fields
            .clone()
            .ok_or("The team editor is no longer open.")?;
        fields.bank = name.to_owned();
        self.team_panel.editor.edit(id, &fields)?;
        self.team_panel.fields = Some(fields);
        self.team_panel.message =
            "Speech bank assigned. Save the team library to keep this assignment.".to_owned();
        Ok(())
    }

    pub(super) fn open_team_editor(&mut self) {
        self.team_panel.frontend_more = false;
        self.team_panel.frontend_delete = None;
        self.team_panel.frontend_reload = false;
        self.team_panel.frontend_restore_file = None;
        self.restore_team_slots();
        let first = self
            .team_panel
            .editor
            .library()
            .teams()
            .first()
            .map(|team| team.id());
        self.team_panel.select(first);
    }

    pub(super) fn restore_team_slots(&mut self) {
        if self.shell.view() != View::Editor(EditorKind::Teams) {
            return;
        }
        let selected = self
            .shell
            .imported_teams()
            .and_then(|pool| pool.selected(self.shell.team_selectors()).ok());
        self.team_panel.slots = [None; 6];
        if let Some(selected) = selected {
            for selected in selected {
                let mut matches = self
                    .team_panel
                    .editor
                    .library()
                    .teams()
                    .iter()
                    .filter(|team| team.record().raw_bytes() == selected.record.raw_bytes());
                if let Some(team) = matches.next()
                    && matches.next().is_none()
                {
                    self.team_panel.slots[selected.slot] = Some(team.id());
                }
            }
        }
    }

    pub(super) fn accept_team_library_import(&mut self, import: &crate::team_import::TeamImport) {
        match self.team_panel.import(import) {
            Ok(_) => {}
            Err(error) => self.team_panel.message = error,
        }
    }

    pub(super) fn teams(&mut self, ui: &mut ui::Ui) {
        ui.heading("Team library");
        self.finish_team_storage_error();
        if !self.team_panel.initialized && !self.worker.busy() {
            self.team_panel.initialized = true;
            self.load_team_library();
        }
        ui.label(&self.team_panel.message);
        if self.worker.busy() {
            ui.label("Team operation in progress…");
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        if self.team_panel.editor.library().teams().is_empty() {
            ui.label("Create human or computer teams with named worms to get started.");
            if team_button(ui, true, "Create starter teams").clicked()
                && let Err(error) = self.team_panel.add_starter_teams()
            {
                self.team_panel.message = error;
            }
        }
        ui.horizontal_wrapped(|ui| {
            if team_button(ui, true, "New team").clicked() {
                let result = self
                    .team_panel
                    .commit_fields()
                    .and_then(|()| self.team_panel.editor.create());
                match result {
                    Ok(id) => self.team_panel.select(Some(id)),
                    Err(error) => self.team_panel.message = error,
                }
            }
            if team_button(ui, self.team_panel.selected.is_some(), "Duplicate team").clicked() {
                let id = self.team_panel.selected.unwrap();
                let result = self
                    .team_panel
                    .commit_fields()
                    .and_then(|()| self.team_panel.editor.duplicate(id));
                match result {
                    Ok(id) => self.team_panel.select(Some(id)),
                    Err(error) => self.team_panel.message = error,
                }
            }
            if team_button(ui, self.team_panel.selected.is_some(), "Delete team").clicked() {
                let id = self.team_panel.selected.unwrap();
                match self.team_panel.editor.delete(id) {
                    Ok(()) => {
                        self.team_panel.select(None);
                        self.team_panel.message =
                            "Team deleted. Undo restores it until the next save.".to_owned();
                    }
                    Err(error) => self.team_panel.message = error,
                }
            }
            if team_button(ui, self.team_panel.editor.can_undo(), "Undo team change").clicked() {
                // Pending field text has its own explicit Revert button. Undo
                // restores the last submitted operation without resubmitting it.
                self.team_panel.editor.undo();
                self.team_panel.select(self.team_panel.selected);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if team_button(ui, true, "Save team library").clicked() {
                self.save_team_library();
            }
            if team_button(ui, true, "Discard edits and reload saved teams").clicked() {
                self.load_team_library();
            }
        });
        ui.label(format!(
            "{} of 100 teams · {}",
            self.team_panel.editor.library().teams().len(),
            if self.team_panel.editor.dirty() {
                "unsaved library changes"
            } else {
                "no unsaved library changes"
            }
        ));
        if let (Some(id), Some(fields)) = (self.team_panel.selected, &self.team_panel.fields)
            && let Ok(team) = self.team_panel.editor.library().team(id)
            && *fields != TeamFields::from_record(team.record())
        {
            ui.label(
                "Field edits are pending. Keep team edits or save the library to retain them.",
            );
        }
        rankings::draw_library(ui, self.team_panel.editor.library(), &self.menu_panel);
        let selected = self.team_panel.selected;
        let label = selected
            .map(|id| self.team_panel.team_label(id))
            .unwrap_or_else(|| "Choose a team".to_owned());
        let caption = ui.label("Team to edit");
        let mut choice = selected;
        let response = ui::ComboBox::from_id_salt("library-team")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for team in self.team_panel.editor.library().teams() {
                    ui.selectable_value(
                        &mut choice,
                        Some(team.id()),
                        self.team_panel.team_label(team.id()),
                    );
                }
            })
            .response
            .labelled_by(caption.id);
        scroll_focused(&response);
        if choice != selected {
            match self.team_panel.commit_fields() {
                Ok(()) => self.team_panel.select(choice),
                Err(error) => self.team_panel.message = error,
            }
        }
        let controller_kind_editable = self
            .team_panel
            .selected
            .is_some_and(|id| self.team_panel.editor.controller_kind_editable(id));
        if let Some(fields) = &mut self.team_panel.fields {
            field(
                ui,
                "Team name (up to 16 bytes)",
                "team-name",
                &mut fields.name,
                264,
            );
            for worm in 0..8 {
                field(
                    ui,
                    &format!("Worm {} name", worm + 1),
                    ("worm-name", worm),
                    &mut fields.worms[worm],
                    80,
                );
            }
            field(
                ui,
                "Speech bank (up to 32 bytes)",
                "team-bank",
                &mut fields.bank,
                144,
            );
            let label = ui.label("CPU difficulty (stored value; 0 = human)");
            let mut difficulty = fields.cpu.clamp(1, 100);
            let response = ui
                .add_enabled(
                    fields.cpu != 0,
                    ui::DragValue::new(&mut difficulty).range(1..=100),
                )
                .labelled_by(label.id);
            if response.changed() {
                fields.cpu = difficulty;
            }
            scroll_focused(&response);
            if team_button(
                ui,
                controller_kind_editable || fields.cpu == 0,
                "Human team",
            )
            .clicked()
            {
                fields.cpu = 0;
            }
            if team_button(
                ui,
                controller_kind_editable || fields.cpu != 0,
                "Computer team",
            )
            .clicked()
                && fields.cpu == 0
            {
                fields.cpu = 50;
            }
            ui.small("Names and speech banks use Windows-1252; limits count encoded bytes. Write \\xHH for an original byte and \\\\ for a backslash. Other imported bytes remain unchanged.");
            ui.horizontal_wrapped(|ui| {
                if team_button(ui, true, "Keep team edits").clicked() {
                    self.team_panel.message = match self.team_panel.commit_fields() {
                        Ok(()) => {
                            "Team edits retained. Save the library to keep them after restarting."
                                .to_owned()
                        }
                        Err(error) => error,
                    };
                }
                if team_button(ui, true, "Revert field edits").clicked() {
                    self.team_panel.select(self.team_panel.selected);
                }
            });
        }
        if let Some(picker) = self.team_panel.bank_picker {
            picker(self, ui);
        } else {
            team_button(ui, false, "Open sound banks");
            ui.small("You can enter the name of an original speech bank above.");
        }
        if let Some(id) = self.team_panel.selected
            && let Ok(team) = self.team_panel.editor.library().team(id)
        {
            rankings::draw_details(ui, team, &self.menu_panel);
            let details = team.legacy_details();
            let history = ui::CollapsingHeader::new("Imported team history")
                .id_salt("legacy-team-history")
                .show(ui, |ui| {
                    ui.label("Read-only original history words. Editing names, CPU or speech keeps these values unchanged.");
                    ui.small("Named competition values are shown above; this complete raw view also preserves the independent original words. None is a team colour or match slot.");
                    for field in details.history {
                        ui.label(format!("History +0x{:03X}: {} (0x{:08X})", field.offset, field.raw as i32, field.raw));
                    }
                    ui.label(format!("Legacy activity: 0x{:08X}", details.activity_raw));
                    ui.label(format!("Serialized legacy index: 0x{:08X}", details.serialized_index_raw));
                    ui.small("The legacy index is not used to select this team. Match selections resolve the library ID against the current pool.");
                });
            scroll_focused(&history.header_response);
        }
        ui.separator();
        let label = ui.label("Legacy ST1 filename in the selected game-data folder");
        let response = ui
            .add(ui::TextEdit::singleline(&mut self.teams_path).char_limit(MAX_PATH_CHARS))
            .labelled_by(label.id);
        scroll_focused(&response);
        if team_button(ui, self.source.is_some(), "Add legacy teams").clicked()
            && let Some(source) = &self.source
        {
            self.team_panel.message = match self
                .worker
                .teams(Arc::clone(source), self.teams_path.clone())
            {
                Ok(()) => "Importing legacy teams…".to_owned(),
                Err(error) => error,
            };
        }
        ui.label(&self.data_message);
        if self.shell.view() == View::Editor(EditorKind::Teams) {
            if team_button(ui, true, "Add current setup teams").clicked()
                && let Some(import) = self.shell.imported_teams()
            {
                let selectors = self.shell.team_selectors();
                match self.team_panel.import(import) {
                    Ok(ids) => {
                        self.team_panel.slots = selectors.map(|slot| {
                            usize::try_from(slot)
                                .ok()
                                .and_then(|slot| ids.get(slot).copied())
                        });
                    }
                    Err(error) => self.team_panel.message = error,
                }
            }
            ui.heading("Match selections");
            ui.small("Choose teams in match slot order. Worm counts and starting team remain the choices in Setup.");
            ui.label(format!(
                "Setup: {} worms for team 1, {} for team 2; team {} starts.",
                self.hotseat_options.worms_per_team[0],
                self.hotseat_options.worms_per_team[1],
                self.hotseat_options.first_team
            ));
            for slot in 0..6 {
                let label = ui.label(format!("Match team slot {}", slot + 1));
                let current = self.team_panel.slots[slot]
                    .map(|id| self.team_panel.team_label(id))
                    .unwrap_or_else(|| "No team".to_owned());
                let response = ui::ComboBox::from_id_salt(("library-match-slot", slot))
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.team_panel.slots[slot], None, "No team");
                        let choices: Vec<_> = self
                            .team_panel
                            .editor
                            .library()
                            .teams()
                            .iter()
                            .map(|team| (team.id(), self.team_panel.team_label(team.id())))
                            .collect();
                        for (id, label) in choices {
                            ui.selectable_value(&mut self.team_panel.slots[slot], Some(id), label);
                        }
                    })
                    .response
                    .labelled_by(label.id);
                scroll_focused(&response);
            }
            let mut ordinal = 0;
            for (slot, id) in self.team_panel.slots.iter().enumerate() {
                if let Some(id) = id {
                    ordinal += 1;
                    ui.label(format!(
                        "Runtime team {ordinal}: {} (selection slot {})",
                        self.team_panel.team_label(*id),
                        slot + 1
                    ));
                }
            }
            ui.small("Empty selection slots are skipped. Runtime team numbers follow the selected order; they are separate from saved library IDs and legacy file indices.");
            if team_button(ui, true, "Use selected teams in setup").clicked() {
                self.apply_library_teams();
            }
        }
    }

    pub(super) fn apply_library_teams(&mut self) {
        let result = self.team_panel.commit_fields().and_then(|()| {
            let selectors = self
                .team_panel
                .editor
                .library()
                .selectors(self.team_panel.slots)?;
            let bytes = self.team_panel.editor.library().pool_bytes();
            self.shell.apply_team_edits(&bytes, selectors)?;
            self.team_choices = selectors;
            self.teams_summary = "Teams selected from your library.".to_owned();
            self.focus_editor = Some(EditorKind::Teams);
            Ok(())
        });
        match result { Ok(()) => self.data_message = "Library teams selected. Save the library separately to keep unsaved edits after restarting.".to_owned(), Err(error) => self.team_panel.message = error }
    }
}

fn field(
    ui: &mut ui::Ui,
    label: &str,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    limit: usize,
) {
    let label = ui.label(label);
    let response = ui
        .add(
            ui::TextEdit::singleline(value)
                .id_salt(id)
                .char_limit(limit),
        )
        .labelled_by(label.id);
    scroll_focused(&response);
}

fn team_button(ui: &mut ui::Ui, enabled: bool, label: &str) -> ui::Response {
    let response = ui.add_enabled(enabled, ui::Button::new(label));
    scroll_focused(&response);
    response
}

#[cfg(test)]
mod load_retry_tests;
