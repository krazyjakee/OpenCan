use super::*;

impl DesktopShell {
    pub(super) fn original_bank_files(&mut self, ctx: &ui::Context) {
        if self.bank_panel.frontend.more {
            let response = ui::Modal::new(ui::Id::new("original-bank-files")).show(ctx, |ui| {
                controls::classic_style(ui);
                controls::modern_text_style(ui);
                ui.set_width(460.0);
                ui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 120.0).max(100.0))
                    .show(ui, |ui| {
                        if self.bank_panel.frontend.open_file || self.bank_panel.frontend.dirty_open
                        {
                            ui.disable();
                        }
                        ui.label("Sound bank library");
                        match self.bank_store() {
                            Ok(store) => {
                                ui.label(store.content().path().display().to_string());
                            }
                            Err(error) => {
                                ui.label(error);
                            }
                        }
                        let busy = self.worker.busy();
                        ui.horizontal_wrapped(|ui| {
                            let open = bank_enabled(ui, !busy, "Open saved banks…");
                            if !busy && std::mem::take(&mut self.bank_panel.frontend.restore_open) {
                                open.request_focus();
                            }
                            if open.clicked() {
                                self.bank_panel.frontend.open_file = true;
                            }
                            if bank_enabled(ui, !busy, "Save sound bank library").clicked() {
                                self.save_bank_library();
                            }
                            if bank_enabled(
                                ui,
                                !busy
                                    && (self.bank_panel.selected.is_some()
                                        || self.bank_catalogue.is_some()),
                                "Save bank as…",
                            )
                            .clicked()
                            {
                                self.bank_panel.frontend.more = false;
                                self.bank_panel.frontend.new_scheme = true;
                            }
                        });
                        if bank_enabled(
                            ui,
                            !busy && self.bank_panel.selected.is_some(),
                            "Edit bank metadata…",
                        )
                        .clicked()
                        {
                            self.begin_original_bank_metadata();
                        }
                        ui.horizontal_wrapped(|ui| {
                            if bank_enabled(
                                ui,
                                !busy && self.bank_panel.editor.can_undo(),
                                "Undo bank change",
                            )
                            .clicked()
                            {
                                self.bank_panel.editor.undo();
                                self.bank_panel
                                    .select(self.bank_panel.selected, self.bank_panel.phrase);
                            }
                            if bank_enabled(
                                ui,
                                !busy && self.bank_panel.selected.is_some(),
                                "Reset to imported sound",
                            )
                            .clicked()
                                && let Some(id) = self.bank_panel.selected
                                && let Err(error) = self
                                    .bank_panel
                                    .editor
                                    .restore_original_sound(id, self.bank_panel.phrase)
                            {
                                self.bank_panel.message = error;
                            }
                            if bank_enabled(
                                ui,
                                !busy && self.bank_panel.selected.is_some(),
                                "Remove selected sound",
                            )
                            .clicked()
                                && let Some(id) = self.bank_panel.selected
                                && let Err(error) = self
                                    .bank_panel
                                    .editor
                                    .remove_sound(id, self.bank_panel.phrase)
                            {
                                self.bank_panel.message = error;
                            }
                        });
                        ui.separator();
                        ui.label("Original speech catalogue");
                        controls::text_field(
                            ui,
                            "Catalogue filename",
                            "original-bank-catalogue",
                            &mut self.bank_file,
                            MAX_PATH_CHARS,
                            380.0,
                            !busy,
                        );
                        controls::text_field(
                            ui,
                            "Source bank folder",
                            "original-bank-source-folder",
                            &mut self.bank_directory,
                            255,
                            380.0,
                            !busy,
                        );
                        if bank_enabled(
                            ui,
                            !busy && self.source.is_some(),
                            "Load speech cue catalogue",
                        )
                        .clicked()
                        {
                            self.load_banks();
                            if self.worker.busy() {
                                self.remember_frontend_file_job();
                            }
                        }
                        ui.label(&self.bank_summary);
                        controls::status(ui, &self.data_message);
                        let mut effect = None;
                        ui.add_enabled_ui(!busy && self.bank_panel.selected.is_some(), |ui| {
                            let response = ui::ComboBox::from_id_salt("original-bank-effect")
                                .selected_text("Add supported gameplay effect")
                                .show_ui(ui, |ui| {
                                    for name in [
                                        "Twang1.wav",
                                        "Twang2.wav",
                                        "Twang3.wav",
                                        "Twang4.wav",
                                        "Twang5.wav",
                                        "Twang6.wav",
                                        "WormPop.wav",
                                        "WormSpring.wav",
                                        "Splash.wav",
                                        "Splish.wav",
                                        "WormDiePart1.wav",
                                        "WormDiePart2.wav",
                                        "WormDiePart3.wav",
                                        "WormDiePart4.wav",
                                        "WormDiePart5.wav",
                                    ] {
                                        if ui.selectable_label(false, name).clicked() {
                                            effect = Some(name);
                                        }
                                    }
                                });
                            response.response.widget_info(|| {
                                controls::choice_info(
                                    "Gameplay effect to add",
                                    response.response.enabled(),
                                    "Add supported gameplay effect",
                                )
                            });
                            controls::focus(ui, &response.response);
                        });
                        if let (Some(name), Some(id)) = (effect, self.bank_panel.selected) {
                            match self.bank_panel.editor.add_effect(id, name, name) {
                                Ok(()) => {
                                    let phrase = self
                                        .bank_panel
                                        .editor
                                        .library()
                                        .bank(id)
                                        .unwrap()
                                        .phrases()
                                        .len()
                                        - 1;
                                    self.bank_panel.select(Some(id), phrase);
                                }
                                Err(error) => self.bank_panel.message = error,
                            }
                        }
                        if bank_button(ui, "Retry audio device").clicked() {
                            self.audio_retry_requested = true;
                            ctx.request_repaint();
                        }
                        ui.label(&self.audio_message);
                        ui.label(
                            if self.bank_panel.editor.dirty() || self.bank_panel.fields_changed {
                                "Unsaved bank changes"
                            } else {
                                "Saved bank library unchanged"
                            },
                        );
                        controls::status(ui, &self.bank_panel.message);
                        if busy
                            && (self.bank_panel.pending.is_some() || self.owns_frontend_file_job())
                            && bank_button(ui, "Cancel bank operation").clicked()
                        {
                            self.cancel_original_bank_operation();
                        }
                        if self.bank_panel.caller.is_some()
                            && bank_enabled(ui, !busy, "Assign saved bank and return to team")
                                .clicked()
                        {
                            self.assign_bank_and_return();
                        }
                        let back = bank_button(ui, "Return to Sound Configuration");
                        controls::default_focus(ui, &back);
                        back.clicked()
                    })
                    .inner
            });
            if response.inner || response.should_close() {
                self.bank_panel.frontend.more = false;
                self.bank_panel.frontend.restore_more = true;
            }
        }
        if self.bank_panel.frontend.open_file && !self.bank_panel.frontend.dirty_open {
            let response = ui::Modal::new(ui::Id::new("original-bank-open")).show(ctx, |ui| {
                controls::classic_style(ui);
                controls::modern_text_style(ui);
                ui.label("Open saved user sound banks");
                ui.label(crate::bank_library::FILE_NAME);
                ui.label("A valid saved library replaces the working library. A failed or cancelled load retains it.");
                ui.horizontal_wrapped(|ui| {
                    let open = bank_enabled(ui, !self.worker.busy(), "Open user bank library");
                    let cancel = bank_button(ui, "Cancel opening banks");
                    controls::default_focus(ui, &cancel);
                    (open.clicked(), cancel.clicked())
                }).inner
            });
            if response.inner.0 {
                self.request_original_bank_open();
            } else if response.inner.1 || response.should_close() {
                self.bank_panel.frontend.open_file = false;
                self.bank_panel.frontend.restore_open = true;
            }
        }
        if self.bank_panel.frontend.dirty_open {
            let response =
                ui::Modal::new(ui::Id::new("original-bank-open-dirty")).show(ctx, |ui| {
                    controls::classic_style(ui);
                    controls::modern_text_style(ui);
                    ui.label("Save changes before opening saved banks?");
                    controls::status(ui, &self.bank_panel.message);
                    ui.horizontal_wrapped(|ui| {
                        let save = bank_enabled(ui, !self.worker.busy(), "Save banks then open");
                        let discard =
                            bank_enabled(ui, !self.worker.busy(), "Open without saving changes");
                        let keep = bank_button(ui, "Keep editing current banks");
                        controls::default_focus(ui, &keep);
                        (save.clicked(), discard.clicked(), keep.clicked())
                    })
                    .inner
                });
            if response.inner.0 {
                self.save_bank_library();
                if matches!(self.bank_panel.pending, Some(Operation::Save(_))) {
                    self.bank_panel.frontend.open_after_save = true;
                    self.bank_panel.frontend.dirty_open = false;
                    self.bank_panel.frontend.open_file = false;
                }
            } else if response.inner.1 {
                // Retain even dirty accepted state until a complete valid load.
                self.bank_panel.frontend.dirty_open = false;
                self.bank_panel.frontend.open_file = false;
                self.load_bank_library();
            } else if response.inner.2 || response.should_close() {
                self.bank_panel.frontend.dirty_open = false;
                self.bank_panel.frontend.open_file = false;
                self.bank_panel.frontend.restore_open = true;
            }
        }
    }

    fn request_original_bank_open(&mut self) {
        if self.worker.busy() {
            return;
        }
        if self.bank_panel.editor.dirty() || self.bank_panel.fields_changed {
            self.bank_panel.frontend.dirty_open = true;
        } else {
            self.bank_panel.frontend.open_file = false;
            self.load_bank_library();
        }
    }

    pub(super) fn cancel_original_bank_operation(&mut self) {
        if !self.worker.busy() {
            return;
        }
        if self.bank_panel.pending.is_none() {
            if self.cancel_frontend_file_job() {
                self.bank_panel.message =
                    "Catalogue loading cancelled. Working banks and selected sample retained."
                        .to_owned();
            }
            return;
        }
        self.worker.cancel();
        self.bank_panel.pending = None;
        self.bank_panel.frontend.operation_owner = None;
        self.bank_panel.frontend.open_after_save = false;
        self.bank_panel.back_after_save = false;
        self.bank_panel.pending_assignment = None;
        self.bank_panel.load_finished = true;
        self.bank_panel.message =
            "Bank operation cancelled. Working banks and selected sample retained.".to_owned();
    }

    pub(super) fn original_bank_sound_file(&mut self, ctx: &ui::Context) {
        if !self.bank_panel.frontend.sound_file {
            return;
        }
        let response = ui::Modal::new(ui::Id::new("original-bank-sound-file")).show(ctx, |ui| {
            controls::classic_style(ui);
                controls::modern_text_style(ui);
            ui.set_width(420.0);
            ui.label("Set selected sample");
            let busy = self.worker.busy();
            controls::text_field(ui, "User sound folder", "original-bank-wav-root", &mut self.bank_panel.user_root, MAX_PATH_CHARS, 380.0, !busy);
            if bank_enabled(ui, !busy, "Inspect user sound folder").clicked() { self.inspect_bank_sound_folder(); }
            let files: Vec<_> = self.bank_panel.user_source.as_ref().map(|source| source.files()
                .filter(|file| file.path.as_str().to_ascii_lowercase().ends_with(".wav"))
                .map(|file| file.path.as_str().to_owned()).collect()).unwrap_or_default();
            let chosen = ui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                controls::portable_list(ui, "User WAV files", &files, Some(&self.bank_panel.user_file), !busy)
            }).inner;
            if let Some(index) = chosen {
                self.bank_panel.user_file = files[index].clone();
            }
            if files.is_empty() {
                ui.label(if self.bank_panel.user_source.is_some() {
                    "No WAV files were found in this folder. Choose another folder or enter a WAV filename below."
                } else {
                    "Inspect a user sound folder to list its WAV files."
                });
            }
            controls::text_field(ui, "User WAV filename", "original-bank-wav-file", &mut self.bank_panel.user_file, MAX_PATH_CHARS, 380.0, !busy);
            // Saved BankEditor dialog131 is the preview hook beneath the host
            // file selection area: description then Preview, Play and Stop.
            let imported = self.bank_presentation().and_then(|r| r.template(131)).is_some();
            let declaration = self.bank_layout(131, ui::Pos2::ZERO);
            let (hook, _) = ui.allocate_exact_size(declaration.size([274, 36]), ui::Sense::hover());
            let layout = self.bank_layout(131, hook.min);
            controls::at(ui, hook, "original-bank-preview-hook", |ui| {
            layout.apply_font(ui);
            let description = self.bank_panel.selected.and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                .and_then(|bank| bank.phrases().get(self.bank_panel.phrase)).map(|p| p.description.as_str()).unwrap_or("");
            controls::label(ui, layout.control(1119, [7, 7, 260, 8]), description);
            controls::label(ui, layout.control(1019, [13, 18, 37, 8]), "Preview:");
            let play = controls::button(ui,
                if imported { layout.control(1007, [53, 15, 16, 14]) } else { rect(hook.min, 79.0, 23.0, 45.0, 22.0) },
                "original-bank-candidate-play", if imported { "Play" } else { "Play candidate" },
                !busy && self.bank_panel.user_source.is_some(), false);
            play.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, play.enabled(), "Play candidate"));
            layout.track(1007, &play);
            self.bank_hint(ui, &play, super::super::resources::Control::CandidatePlay);
            if play.clicked() { self.preview_candidate_bank_sound(); }
            let stop = controls::button(ui,
                if imported { layout.control(1008, [74, 15, 16, 14]) } else { rect(hook.min, 130.0, 23.0, 45.0, 22.0) },
                "original-bank-candidate-stop", if imported { "Stop" } else { "Stop candidate" }, true, false);
            stop.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, stop.enabled(), "Stop candidate"));
            layout.track(1008, &stop);
            self.bank_hint(ui, &stop, super::super::resources::Control::CandidateStop);
            if stop.clicked() { self.stop_bank_preview(); }
            layout.finish(ui);
            });
            // The source font is scoped to this hook; portable chooser
            // folder and action controls keep their modern text scale.
            controls::status(ui, &self.bank_panel.message);
            if busy && self.bank_panel.pending.is_some()
                && bank_button(ui, "Cancel bank operation").clicked() { self.cancel_original_bank_operation(); }
            ui.horizontal_wrapped(|ui| {
                let open = bank_enabled(ui, !busy && self.bank_panel.user_source.is_some(), "Open selected WAV");
                let cancel = bank_button(ui, "Cancel sound selection");
                controls::default_focus(ui, &cancel);
                (open.clicked(), cancel.clicked())
            }).inner
        });
        if response.inner.0 {
            self.import_bank_sound();
            if matches!(self.bank_panel.pending, Some(Operation::Replace { .. })) {
                self.bank_panel.frontend.sound_file = false;
                self.bank_panel.frontend.restore_set = true;
            }
        } else if response.inner.1 || response.should_close() {
            self.stop_bank_preview();
            self.bank_panel.frontend.sound_file = false;
            self.bank_panel.frontend.restore_set = true;
        }
    }
}
