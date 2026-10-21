//! File presentation over the same scheme library, import and export services.
use super::*;
use crate::desktop::frontend_ui::controls::portable_button as file_button;

impl DesktopShell {
    pub(super) fn original_scheme_files(&mut self, ui: &mut ui::Ui, kind: SchemeKind) -> bool {
        let ctx = ui.ctx().clone();
        ui.set_width(470.0);
        ui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 120.0).max(100.0)).show(ui, |ui| {
            let busy = self.worker.busy();
            ui.label(if kind == SchemeKind::Options { "Open options scheme" } else { "Open weapon scheme" });
            let title = if kind == SchemeKind::Options { "Option scheme filename" } else { "Weapon scheme filename" };
            let path = if kind == SchemeKind::Options { &mut self.options_path } else { &mut self.weapon_path };
            controls::text_field(ui, title, "original-scheme-file-path", path, MAX_PATH_CHARS, 450.0, !busy);
            let paths = self.frontend_scheme_paths(kind);
            let choose = ui::ScrollArea::vertical().id_salt("original-scheme-file-list").max_height(105.0).show(ui, |ui| {
                let (label, selected) = if kind == SchemeKind::Options {
                    ("Option schemes", &self.options_path)
                } else {
                    ("Weapon schemes", &self.weapon_path)
                };
                controls::portable_list(ui, label, &paths, Some(selected), !busy)
            }).inner;
            if paths.is_empty() {
                ui.label(if self.source.is_some() {
                    "No supplied schemes were found. Enter a filename above or use a saved user copy below."
                } else {
                    "Choose original data in Settings to open a supplied scheme. Saved user copies are available below."
                });
            }
            if let Some(index) = choose {
                let path = paths[index].clone();
                if kind == SchemeKind::Options { self.options_path = path; } else { self.weapon_path = path; }
            }
            if file_button(ui, "Open supplied scheme", !busy && !self.scheme_dirty(kind) && self.source.is_some()).clicked() {
                if kind == SchemeKind::Weapons { self.request_frontend_waveform(24); }
                let source = self.source.as_ref().unwrap().clone();
                let result = match kind {
                    SchemeKind::Options => self.worker.options(source, self.options_path.clone()),
                    SchemeKind::Weapons => self.worker.weapons(source, self.weapon_path.clone()),
                };
                if result.is_ok() {
                    self.worker.bind_owner(self.job_owner_stamp());
                    self.remember_frontend_file_job();
                }
                self.data_message = result.map(|_| "Loading complete supplied scheme…".to_owned()).unwrap_or_else(|error| error);
            }
            if self.scheme_dirty(kind) { ui.label("Keep, undo or discard current edits before importing another document."); }
            ui.separator();
            ui.label("User schemes");
            controls::text_field(ui, "Scheme user-copy name", "original-scheme-file-name", &mut self.scheme_panel.name, 48, 450.0, !busy);
            ui.horizontal_wrapped(|ui| {
                if file_button(ui, "Reload saved scheme library", !busy).clicked() { self.start_scheme_library_load(); }
                if file_button(ui, "Save user scheme copy", !busy && self.scheme_bytes(kind).is_some()).clicked()
                    && let Err(error) = self.request_original_scheme_save(kind, false)
                {
                    self.data_message = error;
                }
            });
            let copies: Vec<_> = self.scheme_panel.library.copies().iter().filter(|copy| copy.kind == kind).cloned().collect();
            if copies.is_empty() {
                ui.label(if self.scheme_panel.library_loaded {
                    "No saved user copies for this scheme type. Save the current scheme to create one."
                } else {
                    "Reload the saved scheme library to list user copies. Your current draft is retained."
                });
            }
            for copy in copies {
                if file_button(ui, &format!("Use preset {}", copy.name), !busy).clicked() {
                    let result = self.use_scheme_preset(kind, copy.bytes());
                    if result.is_ok() {
                        self.scheme_panel.frontend_selected = Some((kind, copy.name.clone(), copy.bytes().to_vec()));
                    }
                    self.data_message = result.map(|_| "User scheme selected as an undoable draft. Apply to use it.".to_owned()).unwrap_or_else(|error| error);
                }
            }
            ui.horizontal_wrapped(|ui| {
                if file_button(ui, "Import legacy user copy", !busy && !self.scheme_dirty(kind)).clicked() { self.start_legacy_user_load(kind); }
                if file_button(ui, "Export legacy user copy", !busy && self.scheme_bytes(kind).is_some()).clicked()
                    && let Err(error) = self.request_original_scheme_save(kind, true)
                {
                    self.data_message = error;
                }
            });
            if let Some(store) = self.walk_preferences.as_ref() { ui.label(store.directory().display().to_string()); }
            ui.label("User-copy names stay inside application storage. Supplied files remain read-only.");
            // Lossless fields have one retained editor. They are deliberately
            // outside the original pages where a control binding is unproved.
            ui::CollapsingHeader::new("Additional retained fields").show(ui, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if kind == SchemeKind::Options && self.scheme_panel.options.is_some() { self.option_fields(ui); }
                    else if kind == SchemeKind::Weapons && self.weapon_editor.is_some() { self.weapon_fields(ui); }
                });
            });
            controls::status(ui, &self.data_message);
            if busy && (self.scheme_panel.pending.is_some() || self.owns_frontend_file_job())
                && file_button(ui, "Cancel scheme operation", true).clicked() {
                if self.scheme_panel.pending.is_some() { self.worker.cancel(); }
                else { self.cancel_frontend_file_job(); }
                self.cancel_original_scheme_save();
                self.scheme_panel.back_after_save = false;
            }
            let back = file_button(ui, if kind == SchemeKind::Options { "Return to options" } else { "Return to weapon settings" }, true);
            controls::default_focus(ui, &back);
            back.clicked()
        }).inner
    }
}
