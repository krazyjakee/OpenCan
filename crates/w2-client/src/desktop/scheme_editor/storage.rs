use super::*;
impl DesktopShell {
    pub(super) fn scheme_store(
        &self,
        copy: Option<&SchemeCopy>,
    ) -> Result<crate::profile_store::ContentStore, String> {
        let (directory, roots) =
            self.editor_storage("User storage is unavailable; drafts remain usable for this run.")?;
        match copy {
            Some(copy) => SchemeLibrary::legacy_store(directory, roots, copy),
            None => SchemeLibrary::store(directory, roots),
        }
    }
    pub(super) fn start_scheme_library_load(&mut self) {
        let result = self.scheme_store(None).and_then(|store| {
            self.worker
                .load_content(store, |b| SchemeLibrary::decode(b).map(|_| ()))
        });
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.scheme_panel.pending = Some(Operation::Load);
                self.data_message = "Loading saved user schemes…".to_owned();
            }
            Err(e) => self.data_message = e,
        }
    }
    pub(super) fn start_scheme_save(&mut self, kind: SchemeKind, legacy: bool) {
        let result = (|| {
            let bytes = self
                .scheme_bytes(kind)
                .ok_or("Load a scheme before saving")?;
            let copy = SchemeCopy::new(&self.scheme_panel.name, kind, bytes)?;
            if legacy {
                let store = self.scheme_store(Some(&copy))?;
                let name = store.name().to_owned();
                self.worker
                    .save_content(store, copy.bytes().to_vec(), move |b| kind.validate(b))?;
                self.scheme_panel.pending = Some(Operation::LegacySave(name));
            } else if !self.scheme_panel.library_loaded {
                let store = self.scheme_store(None)?;
                self.worker
                    .load_content(store, |b| SchemeLibrary::decode(b).map(|_| ()))?;
                self.scheme_panel.pending = Some(Operation::LoadForSave(copy));
            } else {
                self.save_scheme_copy(copy)?;
            }
            self.worker.bind_owner(self.job_owner_stamp());
            Ok::<_, String>(())
        })();
        self.data_message = result
            .map(|_| "Saving user copy atomically; previous file remains until commit…".to_owned())
            .unwrap_or_else(|e| e);
    }
    fn save_scheme_copy(&mut self, copy: SchemeCopy) -> Result<(), String> {
        let mut library = self.scheme_panel.library.clone();
        library.put(copy)?;
        let bytes = library.encode()?;
        let store = self.scheme_store(None)?;
        self.worker
            .save_content(store, bytes, |b| SchemeLibrary::decode(b).map(|_| ()))?;
        self.worker.bind_owner(self.job_owner_stamp());
        self.scheme_panel.pending = Some(Operation::Save(library));
        Ok(())
    }
    pub(super) fn start_legacy_user_load(&mut self, kind: SchemeKind) {
        let result = (|| {
            // ContentStore validates the requested safe basename and uses the
            // existing storage location; no arbitrary absolute IO path enters UI.
            crate::scheme_library::safe_name(&self.scheme_panel.name)?;
            let (directory, roots) = self.editor_storage("User storage unavailable")?;
            let filename = format!("{}.{}", self.scheme_panel.name, kind.extension());
            let store = crate::profile_store::ContentStore::new(directory, roots, &filename, 5344)?;
            self.worker.load_content(store, move |b| kind.validate(b))?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.scheme_panel.pending = Some(Operation::LegacyLoad(kind, filename));
            Ok::<_, String>(())
        })();
        self.data_message = result
            .map(|_| "Loading legacy user copy…".to_owned())
            .unwrap_or_else(|e| e);
    }
    pub(in crate::desktop) fn accept_scheme_content(&mut self, inspection: &Inspection) -> bool {
        if active_kind(self.shell.view()).is_none() || self.scheme_panel.pending.is_none() {
            return false;
        }
        match inspection {
            Inspection::ContentLoaded { name, bytes }
                if name == FILE_NAME
                    && matches!(self.scheme_panel.pending, Some(Operation::LoadForSave(_))) =>
            {
                let Some(Operation::LoadForSave(copy)) = self.scheme_panel.pending.take() else {
                    unreachable!()
                };
                let result = bytes
                    .as_deref()
                    .map(SchemeLibrary::decode)
                    .transpose()
                    .and_then(|library| {
                        self.scheme_panel.library = library.unwrap_or_default();
                        self.scheme_panel.library_loaded = true;
                        self.save_scheme_copy(copy)
                    });
                if let Err(e) = result {
                    self.data_message = e;
                    self.scheme_panel.back_after_save = false;
                }
                true
            }
            Inspection::ContentLoaded { name, bytes }
                if name == FILE_NAME
                    && matches!(self.scheme_panel.pending, Some(Operation::Load)) =>
            {
                self.scheme_panel.pending = None;
                match bytes.as_deref().map(SchemeLibrary::decode).transpose() {
                    Ok(Some(library)) => {
                        self.scheme_panel.library = library;
                        self.scheme_panel.library_loaded = true;
                        self.data_message = "Saved schemes restored. Choose a preset explicitly; Setup is unchanged.".to_owned();
                    }
                    Ok(None) => {
                        self.scheme_panel.library_loaded = true;
                        self.scheme_panel.library = SchemeLibrary::default();
                        self.data_message = "No saved user scheme library yet.".to_owned();
                    }
                    Err(e) => self.data_message = e,
                }
                true
            }
            Inspection::ContentLoaded { name, bytes } if matches!(&self.scheme_panel.pending, Some(Operation::LegacyLoad(_, expected)) if name == expected) =>
            {
                let Some(Operation::LegacyLoad(kind, _)) = self.scheme_panel.pending.take() else {
                    unreachable!()
                };
                self.data_message = match bytes.as_deref() {
                    Some(bytes) => self
                        .import_scheme_document(kind, bytes)
                        .map(|_| {
                            "Legacy user copy loaded; explicit Apply selects it only from Setup."
                                .to_owned()
                        })
                        .unwrap_or_else(|e| e),
                    None => {
                        "No legacy user copy with that name. Previous draft retained.".to_owned()
                    }
                };
                true
            }
            Inspection::ContentSaved { name }
                if name == FILE_NAME
                    && matches!(self.scheme_panel.pending, Some(Operation::Save(_))) =>
            {
                let Some(Operation::Save(library)) = self.scheme_panel.pending.take() else {
                    unreachable!()
                };
                self.scheme_panel.library = library;
                self.data_message = "Complete user schemes saved for restart. Match selection is unchanged until Apply.".to_owned();
                if std::mem::take(&mut self.scheme_panel.back_after_save) {
                    self.back();
                }
                true
            }
            Inspection::ContentSaved { name } if matches!(&self.scheme_panel.pending, Some(Operation::LegacySave(expected)) if name == expected) =>
            {
                self.scheme_panel.pending = None;
                self.data_message = format!(
                    "Exact legacy bytes exported to user storage as {name}; original untouched."
                );
                if std::mem::take(&mut self.scheme_panel.back_after_save) {
                    self.back();
                }
                true
            }
            _ => false,
        }
    }
    pub(super) fn finish_scheme_error(&mut self) {
        if self.scheme_panel.pending.is_some() && !self.worker.busy() {
            self.scheme_panel.pending = None;
            self.scheme_panel.back_after_save = false;
            self.data_message = format!(
                "{} Previous complete draft and selection retained.",
                self.data_message
            );
        }
    }
    pub(super) fn scheme_storage_ui(&mut self, ui: &mut ui::Ui, kind: SchemeKind) {
        ui.label("User copies use the application storage folder. Names cannot contain paths.");
        let caption = ui.label("Scheme user-copy name");
        let name = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.scheme_panel.name).char_limit(48),
            )
            .labelled_by(caption.id);
        track_label(ui, &name, &caption, &mut self.scheme_panel);
        let mut action = 0;
        ui.horizontal_wrapped(|ui| {
            let load = ui.add_enabled(
                !self.worker.busy(),
                ui::Button::new("Reload saved scheme library"),
            );
            let save = ui.add_enabled(
                !self.worker.busy() && self.scheme_bytes(kind).is_some(),
                ui::Button::new("Save user scheme copy"),
            );
            let export = ui.add_enabled(
                !self.worker.busy() && self.scheme_bytes(kind).is_some(),
                ui::Button::new("Export legacy user copy"),
            );
            let import = ui.add_enabled(
                !self.worker.busy(),
                ui::Button::new("Import legacy user copy"),
            );
            for r in [&load, &save, &export, &import] {
                track(r, &mut self.scheme_panel);
            }
            if load.clicked() {
                action = 1;
            }
            if save.clicked() {
                action = 2;
            }
            if export.clicked() {
                action = 3;
            }
            if import.clicked() {
                action = 4;
            }
        });
        match action {
            1 => self.start_scheme_library_load(),
            2 => self.start_scheme_save(kind, false),
            3 => self.start_scheme_save(kind, true),
            4 => self.start_legacy_user_load(kind),
            _ => (),
        }
        if self.worker.busy() {
            let cancel = ui.button("Cancel scheme operation");
            track(&cancel, &mut self.scheme_panel);
            if cancel.clicked() {
                self.worker.cancel();
                self.scheme_panel.back_after_save = false;
            }
        }
        let presets: Vec<_> = self
            .scheme_panel
            .library
            .copies()
            .iter()
            .filter(|v| v.kind == kind)
            .cloned()
            .collect();
        ui::CollapsingHeader::new("Saved user presets").show(ui, |ui| {
            for copy in presets {
                let select = ui.add_enabled(
                    !self.worker.busy(),
                    ui::Button::new(format!("Use preset {}", copy.name)),
                );
                track(&select, &mut self.scheme_panel);
                if select.clicked() {
                    self.data_message = self
                        .use_scheme_preset(kind, copy.bytes())
                        .map(|_| "Preset loaded as an undoable complete draft.".to_owned())
                        .unwrap_or_else(|e| e);
                }
            }
        });
        // This index is already retained by NativeDirectory; choosing a supplied
        // preset uses the ordinary bounded worker, not a second parser/backend.
        let supplied: Vec<_> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter(|v| {
                        v.path
                            .as_str()
                            .to_ascii_lowercase()
                            .ends_with(&format!(".{}", kind.extension()))
                    })
                    .take(256)
                    .map(|v| v.path.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        ui::CollapsingHeader::new("Supplied scheme presets").show(ui, |ui| {
            for path in supplied {
                let select = ui.add_enabled(
                    !self.worker.busy() && !self.scheme_dirty(kind),
                    ui::Button::new(&path),
                );
                track(&select, &mut self.scheme_panel);
                if select.clicked()
                    && let Some(source) = &self.source
                {
                    let result = match kind {
                        SchemeKind::Options => {
                            self.worker.options(Arc::clone(source), path.clone())
                        }
                        SchemeKind::Weapons => {
                            self.worker.weapons(Arc::clone(source), path.clone())
                        }
                    };
                    if result.is_ok() {
                        self.worker.bind_owner(self.job_owner_stamp());
                    }
                    self.data_message = result
                        .map(|_| "Loading supplied preset…".to_owned())
                        .unwrap_or_else(|e| e);
                }
            }
        });
    }
}
