use super::*;

impl DesktopShell {
    pub(super) fn preview_speech(&mut self) {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            return;
        }
        let Some(cue) = self
            .bank_catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.cues().get(self.bank_cue))
            .cloned()
        else {
            self.audio_message = "Load a speech cue catalogue first.".to_owned();
            return;
        };
        let paths = match cue.preview_paths(&self.bank_directory) {
            Ok(paths) => paths,
            Err(error) => {
                self.audio_message = error;
                return;
            }
        };
        let Some(source) = self.source.as_ref() else {
            self.audio_message = "Choose a game-data folder before previewing speech.".to_owned();
            return;
        };
        let request = PendingSpeechPreview {
            paths,
            bank: self.bank_directory.clone(),
            cue,
            view: self.shell.view(),
            fallback: false,
            selected_error: None,
        };
        match self.worker.audio(
            Arc::clone(source),
            request.path().as_str().to_owned(),
            AudioChannel::Speech,
        ) {
            Ok(()) => {
                self.speech_open_pending = Some(request);
                self.audio_open_pending = true;
                self.audio_message = "Opening speech cue…".to_owned();
            }
            Err(error) => self.audio_message = error,
        }
    }

    pub(super) fn accept_speech_audio(
        &mut self,
        result: Result<(AudioChannel, w2_platform::audio::AudioInput, AssetInfo), String>,
    ) {
        let Some(mut request) = self.speech_open_pending.take() else {
            return;
        };
        self.audio_open_pending = false;
        let current_cue = self
            .bank_catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.cues().get(self.bank_cue));
        if self.shell.view() != request.view
            || self.bank_directory != request.bank
            || current_cue != Some(&request.cue)
        {
            self.audio_message = "Speech selection changed. Previous playback retained.".to_owned();
            return;
        }
        let failure = match result {
            Ok((channel, input, info)) => {
                if channel != AudioChannel::Speech
                    || !info.path.eq_ignore_ascii_case(request.path().as_str())
                {
                    self.audio_message = "Speech source no longer matches the requested cue. Previous playback retained.".to_owned();
                    return;
                }
                match self.audio.replace(AudioChannel::Speech, input) {
                    Ok(()) => {
                        self.speech_preview_playing = true;
                        let origin = if request.fallback && request.paths.selected.is_some() {
                            "default bank fallback"
                        } else if request.paths.selected.is_some() {
                            "selected bank"
                        } else {
                            "default bank"
                        };
                        self.audio_message = format!("Playing {} on Speech ({origin}).", info.path);
                        return;
                    }
                    Err(error) => {
                        use w2_platform::audio::{AudioError, BackendError};
                        let fallback = matches!(
                            error,
                            AudioError::InputLimit
                                | AudioError::Backend(
                                    BackendError::InvalidStream
                                        | BackendError::EmptyStream
                                        | BackendError::InvalidChannels
                                        | BackendError::InvalidSampleRate
                                        | BackendError::DurationLimit
                                        | BackendError::InputLengthMismatch
                                        | BackendError::InputRead
                                        | BackendError::InputBudget
                                        | BackendError::ChangedFormat
                                        | BackendError::NonFiniteSample
                                )
                        );
                        (error.to_string(), fallback)
                    }
                }
            }
            Err(error) => (error, true),
        };
        if failure.1 && !request.fallback && request.paths.selected.is_some() {
            request.fallback = true;
            request.selected_error = Some(failure.0.clone());
            if let Some(source) = self.source.as_ref() {
                match self.worker.audio(
                    Arc::clone(source),
                    request.path().as_str().to_owned(),
                    AudioChannel::Speech,
                ) {
                    Ok(()) => {
                        self.audio_message =
                            "Selected bank cue unavailable. Opening default bank cue…".to_owned();
                        self.audio_open_pending = true;
                        self.speech_open_pending = Some(request);
                        return;
                    }
                    Err(error) => {
                        self.audio_message = error;
                        return;
                    }
                }
            }
        }
        self.audio_message = match request.selected_error {
            Some(selected) => format!(
                "Selected bank: {selected} Default bank: {} Previous playback retained.",
                failure.0
            ),
            None => format!("{} Previous playback retained.", failure.0),
        };
    }

    pub(super) fn cancel_audio_open(&mut self) {
        if std::mem::take(&mut self.audio_open_pending) {
            self.worker.cancel();
        }
        self.speech_open_pending = None;
    }

    pub(super) fn stop_speech_preview(&mut self) {
        let stopped = self.speech_open_pending.is_some() || self.speech_preview_playing;
        if self.speech_open_pending.is_some() {
            self.cancel_audio_open();
        }
        if std::mem::take(&mut self.speech_preview_playing) {
            self.audio.stop(AudioChannel::Speech);
        }
        if stopped {
            self.audio_message = "Speech preview stopped.".to_owned();
        }
    }

    pub(super) fn banks(&mut self, ui: &mut ui::Ui) {
        ui.heading("Sound banks");
        ui.label(
            "Browse the speech cue names, WAV filenames and descriptions supplied with the game.",
        );
        ui.label("Catalogue filename");
        let catalogue_path = ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.bank_file).char_limit(MAX_PATH_CHARS),
        );
        if catalogue_path.gained_focus() {
            catalogue_path.scroll_to_me(Some(ui::Align::Center));
        }
        let load = ui.add_enabled(
            self.source.is_some() && !self.worker.busy(),
            ui::Button::new("Load speech cue catalogue"),
        );
        if load.gained_focus() {
            load.scroll_to_me(Some(ui::Align::Center));
        }
        if load.clicked() {
            self.load_banks();
        }
        if self.worker.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Cancel loading").clicked() {
                    self.worker.cancel();
                }
            });
        }
        ui.label(&self.data_message);
        let Some(catalogue) = self.bank_catalogue.as_ref() else {
            return;
        };
        ui.label(&self.bank_summary);
        let cues = catalogue.cues();
        if cues.is_empty() {
            ui.label("This catalogue contains no speech cues.");
            return;
        }
        self.bank_cue = self.bank_cue.min(cues.len() - 1);
        let choice = ui::ComboBox::from_id_salt("speech-cue-choice")
            .selected_text(&cues[self.bank_cue].name)
            .show_ui(ui, |ui| {
                for (index, cue) in cues.iter().enumerate() {
                    ui.selectable_value(&mut self.bank_cue, index, &cue.name);
                }
            })
            .response;
        if choice.gained_focus() {
            choice.scroll_to_me(Some(ui::Align::Center));
        }
        let cue = &cues[self.bank_cue];
        ui.label(format!("WAV filename: {}", cue.wav_filename.as_str()));
        ui.label(&cue.description);
        ui.label("Speech bank folder (leave empty for the default bank)");
        let bank = ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.bank_directory)
                .id_salt("speech-bank-folder")
                .char_limit(255),
        );
        if bank.gained_focus() {
            bank.scroll_to_me(Some(ui::Align::Center));
        }
        ui.horizontal_wrapped(|ui| {
            let preview = ui.add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Preview speech cue"),
            );
            if preview.gained_focus() {
                preview.scroll_to_me(Some(ui::Align::Center));
            }
            if preview.clicked() {
                self.preview_speech();
            }
            let stop = ui.button("Stop speech preview");
            if stop.gained_focus() {
                stop.scroll_to_me(Some(ui::Align::Center));
            }
            if stop.clicked() {
                self.stop_speech_preview();
                self.audio_message = "Speech preview stopped.".to_owned();
            }
            let retry = ui.button("Retry audio device");
            if retry.gained_focus() {
                retry.scroll_to_me(Some(ui::Align::Center));
            }
            if retry.clicked() {
                self.audio_retry_requested = true;
                ui.ctx().request_repaint();
            }
        });
        ui.label(&self.audio_message);
        if let Some(error) = self.audio.status().last_error {
            ui.label(error.to_string());
        }
        ui.label("Preview only. Team bank assignment and bank editing are still in development.");
    }
}
