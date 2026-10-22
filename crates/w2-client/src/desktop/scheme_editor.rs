//! Actual normal-client OPT/WEP editor routes; no match or storage backend.
use super::hotseat::scroll_focused;
use super::*;
use crate::StringErr;
use crate::option_editor::{OPTION_LABELS, OptionEditor};
use crate::scheme_library::{FILE_NAME, SchemeCopy, SchemeKind, SchemeLibrary};
use w2_formats::option_rules::OPTION_CONTROLS;
use w2_formats::weapon_scheme::WeaponWordId;
mod frontend;
mod navigation;
mod storage;
pub(in crate::desktop) use frontend::modern as modern_schemes;

#[derive(Default)]
pub(super) struct SchemePanel {
    options: Option<OptionEditor>,
    library: SchemeLibrary,
    library_loaded: bool,
    name: String,
    pending: Option<Operation>,
    option_prompt: bool,
    focus_prompt: bool,
    last_focus: Option<ui::Id>,
    restore_focus: Option<ui::Id>,
    back_after_save: bool,
    frontend_more: bool,
    frontend_restore_more: bool,
    frontend_library_attempted: bool,
    frontend_delete: Option<String>,
    frontend_save_as: bool,
    frontend_reserved_name: Option<SchemeKind>,
    frontend_restore_save_as: bool,
    frontend_selected: Option<(SchemeKind, String, Vec<u8>)>,
    frontend_overwrite: Option<frontend::SaveConfirmation>,
    frontend_save_wait: Option<frontend::SaveConfirmation>,
    frontend_restore_delete: bool,
    /// The modern picker asked for this game file: it loads over unapplied
    /// edits as an undoable preset, like a saved scheme or Default does.
    load_over_draft: bool,
}
enum Operation {
    Load,
    LoadForSave(SchemeCopy),
    Save(SchemeLibrary),
    LegacyLoad(SchemeKind, String),
    LegacySave(String),
}
fn active_kind(view: View) -> Option<SchemeKind> {
    match view {
        View::Editor(EditorKind::Options) | View::LibraryFeature(EditorKind::Options) => {
            Some(SchemeKind::Options)
        }
        View::Editor(EditorKind::Weapons) | View::LibraryFeature(EditorKind::Weapons) => {
            Some(SchemeKind::Weapons)
        }
        _ => None,
    }
}
fn track(response: &ui::Response, panel: &mut SchemePanel) {
    if response.has_focus() {
        panel.last_focus = Some(response.id);
    }
    if panel.restore_focus == Some(response.id)
        && response.enabled()
        && response.ctx.memory(|m| m.top_modal_layer().is_none())
    {
        response.request_focus();
        panel.restore_focus = None;
        response.scroll_to_me(Some(ui::Align::Center));
    }
    scroll_focused(response);
}
fn track_label(
    ui: &ui::Ui,
    response: &ui::Response,
    label: &ui::Response,
    panel: &mut SchemePanel,
) {
    let restore = panel.restore_focus == Some(response.id);
    track(response, panel);
    if (restore && panel.restore_focus.is_none()) || response.gained_focus() {
        ui.scroll_to_rect(response.rect.union(label.rect), Some(ui::Align::Center));
    }
}
impl DesktopShell {
    pub(super) fn open_scheme_editor(&mut self, kind: EditorKind) {
        self.scheme_panel.frontend_more = false;
        self.scheme_panel.frontend_restore_more = false;
        self.scheme_panel.frontend_delete = None;
        self.scheme_panel.frontend_save_as = false;
        self.scheme_panel.frontend_reserved_name = None;
        self.scheme_panel.frontend_restore_save_as = false;
        self.scheme_panel.frontend_selected = None;
        self.scheme_panel.frontend_overwrite = None;
        self.scheme_panel.frontend_save_wait = None;
        self.scheme_panel.frontend_restore_delete = false;
        self.scheme_panel.option_prompt = false;
        self.scheme_panel.last_focus = None;
        self.scheme_panel.restore_focus = None;
        if self.scheme_panel.name.is_empty() {
            self.scheme_panel.name = "My_scheme".to_owned();
        }
        // A Setup editor begins with the exact accepted resource, never an
        // unrelated Library working copy. Other Setup identities remain owned by Shell.
        if self.shell.view() == View::Editor(kind) {
            match kind {
                EditorKind::Options => {
                    self.scheme_panel.options = self
                        .shell
                        .imported_options()
                        .and_then(|v| OptionEditor::from_bytes(v.raw_bytes()).ok());
                }
                EditorKind::Weapons => {
                    if let Some(v) = self.shell.imported_weapons() {
                        self.weapon_editor =
                            WeaponEditor::from_bytes(v.raw_bytes()).ok().map(Box::new);
                    }
                }
                _ => (),
            }
        }
    }
    pub(super) fn reset_scheme_source(&mut self) {
        self.scheme_panel.frontend_restore_delete = false;
        self.scheme_panel.frontend_overwrite = None;
        self.scheme_panel.frontend_save_wait = None;
        self.scheme_panel.frontend_more = false;
        self.scheme_panel.frontend_delete = None;
        self.scheme_panel.frontend_save_as = false;
        self.scheme_panel.frontend_reserved_name = None;
        self.scheme_panel.options = None;
        self.scheme_panel.pending = None;
        self.scheme_panel.option_prompt = false;
    }
    pub(super) fn accept_scheme_options(
        &mut self,
        import: &w2_formats::option_rules::ImportedOptions,
    ) -> bool {
        if active_kind(self.shell.view()) != Some(SchemeKind::Options) {
            return false;
        }
        let over_draft = std::mem::take(&mut self.scheme_panel.load_over_draft);
        if self.scheme_panel.option_prompt
            || !over_draft
                && self
                    .scheme_panel
                    .options
                    .as_ref()
                    .is_some_and(|e| e.dirty())
        {
            self.data_message =
                "Unapplied option changes retained. Finish editing before loading another scheme."
                    .to_owned();
        } else {
            match OptionEditor::from_bytes(import.raw_bytes()) {
                Ok(editor) => {
                    let result = if let Some(current) = &mut self.scheme_panel.options {
                        current.import_document(import.raw_bytes())
                    } else {
                        self.scheme_panel.options = Some(editor);
                        Ok(())
                    };
                    self.data_message = result
                        .map(|_| {
                            "Option scheme loaded losslessly as an undoable preset.".to_owned()
                        })
                        .unwrap_or_else(|e| e);
                }
                Err(e) => self.data_message = e,
            }
        }
        true
    }
    pub(super) fn accept_scheme_weapons(&mut self, incoming: &WeaponEditor) -> bool {
        if active_kind(self.shell.view()) != Some(SchemeKind::Weapons) {
            return false;
        }
        let over_draft = std::mem::take(&mut self.scheme_panel.load_over_draft);
        if self.weapon_back.is_some() || !over_draft && self.scheme_dirty(SchemeKind::Weapons) {
            self.data_message =
                "Unapplied weapon changes retained. Load the other scheme again after finishing these edits."
                    .to_owned();
        } else {
            let result = if let Some(current) = &mut self.weapon_editor {
                current.import_document(incoming.bytes())
            } else {
                self.weapon_editor = Some(Box::new(incoming.clone()));
                Ok(())
            };
            self.data_message = result
                .map(|_| "Weapon scheme loaded as an undoable complete preset.".to_owned())
                .unwrap_or_else(|e| e);
        }
        true
    }
    /// A failed game-file load must not let a later load skip the draft rule.
    pub(super) fn forget_scheme_load_over_draft(&mut self) {
        self.scheme_panel.load_over_draft = false;
    }
    fn scheme_bytes(&self, kind: SchemeKind) -> Option<&[u8]> {
        match kind {
            SchemeKind::Options => self
                .scheme_panel
                .options
                .as_ref()
                .map(|e| e.working_bytes()),
            SchemeKind::Weapons => self.weapon_editor.as_ref().map(|e| e.working().raw_bytes()),
        }
    }
    fn scheme_dirty(&self, kind: SchemeKind) -> bool {
        match kind {
            SchemeKind::Options => self
                .scheme_panel
                .options
                .as_ref()
                .is_some_and(|e| e.dirty()),
            SchemeKind::Weapons => self.weapon_editor.as_ref().is_some_and(|e| e.dirty()),
        }
    }
    fn use_scheme_preset(&mut self, kind: SchemeKind, bytes: &[u8]) -> Result<(), String> {
        match kind {
            SchemeKind::Options => match &mut self.scheme_panel.options {
                Some(editor) => editor.preset(bytes),
                None => {
                    self.scheme_panel.options = Some(OptionEditor::from_bytes(bytes)?);
                    Ok(())
                }
            },
            SchemeKind::Weapons => match &mut self.weapon_editor {
                Some(editor) => editor.preset(bytes),
                None => {
                    self.weapon_editor =
                        Some(Box::new(WeaponEditor::from_bytes(bytes).string_err()?));
                    Ok(())
                }
            },
        }
    }
    fn import_scheme_document(&mut self, kind: SchemeKind, bytes: &[u8]) -> Result<(), String> {
        match kind {
            SchemeKind::Options => match &mut self.scheme_panel.options {
                Some(editor) => editor.import_document(bytes),
                None => {
                    self.scheme_panel.options = Some(OptionEditor::from_bytes(bytes)?);
                    Ok(())
                }
            },
            SchemeKind::Weapons => match &mut self.weapon_editor {
                Some(editor) => editor.import_document(bytes),
                None => {
                    self.weapon_editor =
                        Some(Box::new(WeaponEditor::from_bytes(bytes).string_err()?));
                    Ok(())
                }
            },
        }
    }
    fn apply_option_changes(&mut self) {
        if self.worker.busy() {
            return;
        }
        let Some(editor) = self.scheme_panel.options.as_ref() else {
            return;
        };
        if self.shell.view() == View::Editor(EditorKind::Options) {
            if let Err(error) = self.shell.apply_option_edits(editor.working_bytes()) {
                self.data_message = error;
                return;
            }
            self.scheme_panel.options.as_mut().expect("editor").apply();
            self.scheme_panel.option_prompt = false;
            self.focus_editor = Some(EditorKind::Options);
        } else if self.shell.view() == View::LibraryFeature(EditorKind::Options) {
            self.scheme_panel.options.as_mut().expect("editor").apply();
            self.scheme_panel.option_prompt = false;
            self.back();
        }
        self.data_message =
            "Option edits retained. Library edits do not select a match scheme.".to_owned();
    }
    pub(super) fn scheme_editor_back(&mut self) -> bool {
        if active_kind(self.shell.view()).is_none() {
            return true;
        }
        self.finish_scheme_error();
        if matches!(
            self.scheme_panel.pending,
            Some(Operation::LoadForSave(_) | Operation::Save(_) | Operation::LegacySave(_))
        ) {
            self.scheme_panel.back_after_save = true;
            self.data_message = "Finishing the requested atomic scheme save…".to_owned();
            return false;
        }
        self.scheme_panel.pending = None;
        if let Some(editor) = &mut self.scheme_panel.options {
            editor.cancel();
        }
        self.scheme_panel.option_prompt = false;
        true
    }
    pub(super) fn scheme_back_choice_open(&self) -> bool {
        self.scheme_panel.option_prompt
    }
    pub(super) fn request_option_back(&mut self) -> bool {
        if active_kind(self.shell.view()) != Some(SchemeKind::Options) {
            return false;
        }
        if self.scheme_dirty(SchemeKind::Options) {
            self.scheme_panel.option_prompt = true;
            self.scheme_panel.focus_prompt = true;
        } else {
            self.back();
        }
        true
    }
    pub(super) fn show_option_back_choice(&mut self, ctx: &ui::Context) {
        if !self.scheme_panel.option_prompt {
            return;
        }
        let mut choice = 0;
        ui::Modal::new(ui::Id::new("option-back-choice")).show(ctx, |ui| {
            super::frontend_ui::controls::classic_style(ui);
            ui.set_max_width((ctx.content_rect().width() - 48.0).max(120.0));
            ui.heading("Unapplied option changes");
            ui.label("Apply for this run, discard pending changes, or continue editing.");
            ui.horizontal_wrapped(|ui| {
                let apply =
                    ui.add_enabled(!self.worker.busy(), ui::Button::new("Apply and return"));
                let discard = ui.button("Discard and return");
                let keep = ui.button("Continue editing");
                if self.scheme_panel.focus_prompt {
                    keep.request_focus();
                    self.scheme_panel.focus_prompt = false;
                }
                for response in [&apply, &discard, &keep] {
                    scroll_focused(response);
                }
                if apply.clicked() {
                    choice = 1;
                }
                if discard.clicked() {
                    choice = 2;
                }
                if keep.clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => self.apply_option_changes(),
            2 => self.back(),
            3 => {
                self.scheme_panel.option_prompt = false;
                self.scheme_panel.restore_focus = self.scheme_panel.last_focus;
            }
            _ => (),
        }
    }
    pub(super) fn schemes(&mut self, ui: &mut ui::Ui, kind: SchemeKind) {
        self.finish_scheme_error();
        if kind == SchemeKind::Weapons && self.weapon_restore_focus.is_some() {
            self.scheme_panel.restore_focus = self.weapon_restore_focus.take();
        }
        let options = kind == SchemeKind::Options;
        ui.heading(if options {
            "Options schemes"
        } else {
            "Weapon schemes"
        });
        ui.label("Edit complete user copies. Original files remain read-only. Editable settings do not imply implemented weapon gameplay.");
        let title = if options {
            "Option scheme filename"
        } else {
            "Weapon scheme filename"
        };
        let label = ui.label(title);
        let path = if options {
            &mut self.options_path
        } else {
            &mut self.weapon_path
        };
        let filename = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(path).char_limit(MAX_PATH_CHARS),
            )
            .labelled_by(label.id);
        track_label(ui, &filename, &label, &mut self.scheme_panel);
        let load = ui.add_enabled(
            self.source.is_some() && !self.worker.busy() && !self.scheme_dirty(kind),
            ui::Button::new(if options {
                "Load option scheme"
            } else {
                "Load weapon scheme"
            }),
        );
        track(&load, &mut self.scheme_panel);
        if load.clicked()
            && let Some(source) = &self.source
        {
            let result = if options {
                self.worker
                    .options(Arc::clone(source), self.options_path.clone())
            } else {
                self.worker
                    .weapons(Arc::clone(source), self.weapon_path.clone())
            };
            if result.is_ok() {
                self.worker.bind_owner(self.job_owner_stamp());
            }
            self.data_message = result
                .map(|_| "Loading complete legacy scheme…".to_owned())
                .unwrap_or_else(|e| e);
        }
        self.scheme_storage_ui(ui, kind);
        ui.push_id("scheme-operation-status", |ui| {
            let status = ui.add(ui::Label::new(&self.data_message).wrap());
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
        });
        if self.scheme_bytes(kind).is_none() {
            if options {
                let default = ui.add_enabled(
                    !self.worker.busy(),
                    ui::Button::new("New frontend default options"),
                );
                track(&default, &mut self.scheme_panel);
                if default.clicked() {
                    self.scheme_panel.options =
                        w2_formats::option_rules::ImportedOptions::frontend_defaults()
                            .ok()
                            .and_then(|v| OptionEditor::from_bytes(v.raw_bytes()).ok());
                }
            }
            ui.label("Choose a checked supplied scheme or a saved user copy.");
            if !options {
                self.weapon_restore_focus = self.scheme_panel.restore_focus.take();
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let (undo, redo) = if options {
                let e = self.scheme_panel.options.as_ref().expect("editor");
                (e.can_undo(), e.can_redo())
            } else {
                let e = self.weapon_editor.as_ref().expect("editor");
                (e.can_undo(), e.can_redo())
            };
            let u = ui.add_enabled(undo && !self.worker.busy(), ui::Button::new("Undo"));
            let r = ui.add_enabled(redo && !self.worker.busy(), ui::Button::new("Redo"));
            for v in [&u, &r] {
                track(v, &mut self.scheme_panel);
            }
            if u.clicked() {
                if options {
                    self.scheme_panel.options.as_mut().unwrap().undo();
                } else {
                    self.weapon_editor.as_mut().unwrap().undo();
                }
            }
            if r.clicked() {
                if options {
                    self.scheme_panel.options.as_mut().unwrap().redo();
                } else {
                    self.weapon_editor.as_mut().unwrap().redo();
                }
            }
        });
        if options {
            self.option_fields(ui);
        } else {
            self.weapon_fields(ui);
        }
        let diagnostic = if options {
            self.scheme_panel
                .options
                .as_ref()
                .and_then(|e| e.diagnostic())
        } else {
            self.weapon_editor.as_ref().and_then(|e| e.diagnostic())
        };
        if let Some(error) = diagnostic {
            ui.label(format!(
                "Gameplay projection unavailable: {error}. Complete editable bytes are retained."
            ));
        }
        let apply = ui.add_enabled(
            !self.worker.busy(),
            ui::Button::new(if options {
                "Apply option changes"
            } else {
                "Apply weapon changes"
            }),
        );
        track(&apply, &mut self.scheme_panel);
        if apply.clicked() {
            if options {
                self.apply_option_changes();
            } else {
                self.apply_weapon_changes();
            }
        }
        if !options {
            self.weapon_editor_focus = self.scheme_panel.last_focus;
            // Child controls consume matching tokens. The root Library Back
            // button is drawn afterwards and must receive any unmatched token.
            self.weapon_restore_focus = self.scheme_panel.restore_focus.take();
        }
    }
    fn option_fields(&mut self, ui: &mut ui::Ui) {
        let mut action = 0;
        ui.horizontal_wrapped(|ui| {
            let defaults = ui.add_enabled(
                !self.worker.busy(),
                ui::Button::new("Frontend defaults preset"),
            );
            track(&defaults, &mut self.scheme_panel);
            let migrate = ui.add_enabled(
                !self.worker.busy(),
                ui::Button::new("Migrate legacy options to frontend profile"),
            );
            track(&migrate, &mut self.scheme_panel);
            if defaults.clicked() {
                action = 1;
            }
            if migrate.clicked() {
                action = 2;
            }
        });
        let result = match action {
            1 => self
                .scheme_panel
                .options
                .as_mut()
                .unwrap()
                .frontend_defaults(),
            2 => self
                .scheme_panel
                .options
                .as_mut()
                .unwrap()
                .migrate_frontend(),
            _ => Ok(()),
        };
        if let Err(e) = result {
            self.data_message = e;
        }
        for control in OPTION_CONTROLS {
            ui.push_id(("option-word", control.word), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label(OPTION_LABELS[control.word]);
                    let Some(mut value) = self.scheme_panel.options.as_ref().unwrap().value(control.word) else {
                        ui.label("Absent in the checked profile. Legacy word31 requires explicit migration; unknown profiles stay lossless and diagnostic."); return;
                    };
                    let response = ui.add_enabled(!self.worker.busy(), ui::DragValue::new(&mut value).clamp_existing_to_range(false))
                        .labelled_by(label.id).on_hover_text(format!("OPT word {} / control {:#x}; verified input {}..={}. Unedited raw values stay exact; units/effects are only those recovered in OPTION_PROJECTION.", control.word, control.control_id, control.minimum, control.maximum));
                    response.widget_info(|| {
                        let mut info = ui::WidgetInfo::drag_value(true, f64::from(value));
                        info.label = Some(OPTION_LABELS[control.word].to_owned()); info
                    });
                    track_label(ui, &response, &label, &mut self.scheme_panel);
                    if let Some(choice) = crate::option_editor::choice_label(control.word, value) { ui.label(choice); }
                    if response.changed() && let Err(e) = self.scheme_panel.options.as_mut().unwrap().edit(&[(control.word, value)]) { self.data_message = e; }
                });
            });
        }
    }
    fn weapon_fields(&mut self, ui: &mut ui::Ui) {
        let label = ui.label("Weapon row");
        let row_control = ui
            .add_enabled(
                !self.worker.busy(),
                ui::DragValue::new(&mut self.weapon_row)
                    .range(0..=37)
                    .prefix("Row "),
            )
            .labelled_by(label.id);
        track_label(ui, &row_control, &label, &mut self.scheme_panel);
        let row = WeaponRowId::new(self.weapon_row).expect("bounded row");
        ui.label(
            w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(row)
                .metadata()
                .long_label
                .unwrap_or("Unidentified weapon"),
        );
        // Retain the recovered control order and existing explicit widget salts;
        // append the previously unexposed word4 without reassigning known IDs.
        for word in weapon_controls()
            .map(|c| c.word)
            .chain(std::iter::once(WeaponWordId::new(4).expect("word4")))
        {
            let control = weapon_controls().find(|c| c.word == word);
            ui.push_id(control.map(|c| c.input_id).unwrap_or(u16::MAX), |ui| {
                let label = control.map(|c| weapon_setting_label(c.field)).unwrap_or("Unclassified raw word4");
                ui.horizontal_wrapped(|ui| {
                    let caption = ui.label(if matches!(word.index(), 3 | 14) { format!("Unknown checkbox word{} (raw bits)", word.index()) } else { label.to_owned() });
                    let raw = self.weapon_editor.as_ref().unwrap().working().word(row, word);
                    if let Some(control) = control.filter(|c| c.editor_range.is_some()) {
                        let range = control.editor_range.unwrap(); let mut value = raw as i32;
                        let response = ui.add_enabled(!self.worker.busy(), ui::DragValue::new(&mut value).clamp_existing_to_range(false))
                            .labelled_by(caption.id).on_hover_text(format!("WEP word{} input{}; verified {}..={}. Imported out-of-range words stay exact until deliberately edited.", word.index(), control.input_id, range.minimum, range.maximum));
                        response.widget_info(|| {
                            let mut info = ui::WidgetInfo::drag_value(true, f64::from(value));
                            info.label = Some(label.to_owned()); info
                        });
                        track_label(ui, &response, &caption, &mut self.scheme_panel);
                        if response.changed() && let Err(e) = self.weapon_editor.as_mut().unwrap().edit_control(row, control.input_id, value) { self.data_message = e; }
                    } else {
                        let mut value = raw;
                        let response = ui.add_enabled(!self.worker.busy(), ui::DragValue::new(&mut value).hexadecimal(8, false, true))
                            .labelled_by(caption.id).on_hover_text("Explicit raw32-bit edit. No checkbox conversion, alias or gameplay meaning is inferred.");
                        response.widget_info(|| {
                            let mut info = ui::WidgetInfo::drag_value(true, f64::from(value));
                            info.label = Some(if matches!(word.index(), 3 | 14) { format!("Unknown checkbox word{} (raw bits)", word.index()) } else { label.to_owned() }); info
                        });
                        track_label(ui, &response, &caption, &mut self.scheme_panel);
                        if response.changed() && let Err(e) = self.weapon_editor.as_mut().unwrap().edit_words(&[(row, word, value)]) { self.data_message = e; }
                    }
                });
            });
        }
    }
}
