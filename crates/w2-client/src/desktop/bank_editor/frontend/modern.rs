//! The speech-bank editor as data, for the modern menu's Workshop. Banks,
//! previews, replacements and saves use the existing bank owner and worker.

use super::*;

/// What the bank picker can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum BankSource {
    /// A saved user bank.
    User(u64),
    /// A bank supplied with the game: a `Data/Wav/Speech` folder, or the
    /// common sounds ("" = Default). Read-only.
    Original(String),
}

#[derive(Clone, Debug)]
pub(in crate::desktop) struct BankChoice {
    pub label: String,
    pub source: BankSource,
}

/// One speech cue row.
#[derive(Clone, Debug)]
pub(in crate::desktop) struct CueView {
    /// Phrase index (user bank) or catalogue index (supplied bank).
    pub index: usize,
    pub name: String,
    pub description: String,
    /// The sound differs from the one the bank was made from.
    pub changed: bool,
}

pub(in crate::desktop) struct BankStatus {
    pub cues: Vec<CueView>,
    pub busy: bool,
    pub dirty: bool,
    pub playing: bool,
    pub message: String,
    pub catalogue: bool,
    /// Copying over this existing bank waits for confirmation.
    pub overwrite: Option<String>,
    /// The selected user bank's name.
    pub user_name: Option<String>,
}

impl DesktopShell {
    /// Per-frame upkeep: finish failed jobs, load the saved library and then
    /// the speech cue catalogue (`names.wdb`).
    pub(in crate::desktop) fn modern_bank_tick(&mut self, catalogue_attempted: &mut bool) {
        self.finish_bank_job_error();
        if self.bank_panel.overwrite_target.is_none() {
            self.bank_panel.frontend.staged_overwrite = None;
        }
        if !self.bank_panel.initialized && !self.worker.busy() {
            self.load_bank_library();
        }
        self.restore_bank_wave_directory();
        if self.bank_catalogue.is_none()
            && !*catalogue_attempted
            && !self.worker.busy()
            && self.source.is_some()
        {
            *catalogue_attempted = true;
            self.load_banks();
        }
    }

    /// User banks first, then every bank supplied with the game.
    pub(in crate::desktop) fn modern_bank_choices(&self) -> Vec<BankChoice> {
        let mut choices: Vec<BankChoice> = self
            .bank_panel
            .editor
            .library()
            .banks()
            .iter()
            .map(|bank| BankChoice {
                label: bank.name().to_owned(),
                source: BankSource::User(bank.id()),
            })
            .collect();
        let mut supplied = std::collections::BTreeSet::new();
        if let Some(source) = &self.source {
            for info in source.files() {
                let parts: Vec<_> = info.path.split('/').collect();
                if parts.len() >= 4
                    && parts[0].eq_ignore_ascii_case("Data")
                    && parts[1].eq_ignore_ascii_case("Wav")
                    && parts[2].eq_ignore_ascii_case("Speech")
                    && info.path.to_ascii_lowercase().ends_with(".wav")
                {
                    if parts.len() == 4 {
                        supplied.insert(String::new());
                    } else if parts.len() == 5 && validate_bank_name(parts[3]).is_ok() {
                        supplied.insert(parts[3].to_owned());
                    }
                }
            }
        }
        choices.extend(supplied.into_iter().map(|folder| BankChoice {
            label: if folder.is_empty() {
                "Default".to_owned()
            } else {
                folder.clone()
            },
            source: BankSource::Original(folder),
        }));
        choices
    }

    /// The bank being shown: the selected user bank, else the supplied one.
    pub(in crate::desktop) fn modern_bank_current(&self) -> BankSource {
        match self.bank_panel.selected {
            Some(id) => BankSource::User(id),
            None => BankSource::Original(self.bank_directory.clone()),
        }
    }

    pub(in crate::desktop) fn modern_bank_select(&mut self, source: &BankSource) {
        if let Err(error) = self.bank_panel.commit_fields() {
            self.bank_panel.message = error;
            return;
        }
        self.stop_bank_preview();
        match source {
            BankSource::User(id) => self.bank_panel.select(Some(*id), 0),
            BankSource::Original(folder) => {
                self.bank_directory = folder.clone();
                self.bank_panel.select(None, 0);
            }
        }
    }

    /// Cues sorted by name, as the original sample list shows them.
    pub(in crate::desktop) fn modern_bank_status(&self) -> BankStatus {
        let bank = self
            .bank_panel
            .selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok());
        let mut cues: Vec<CueView> = match bank {
            Some(bank) => bank
                .phrases()
                .iter()
                .enumerate()
                .map(|(index, phrase)| {
                    let original = bank.original_sound(phrase.kind, &phrase.filename);
                    let changed = !matches!(
                        bank.sound(phrase.kind, &phrase.filename),
                        Some(Sound::Original(path)) if Some(path) == original
                    );
                    CueView {
                        index,
                        name: phrase.name.clone(),
                        description: phrase.description.clone(),
                        changed,
                    }
                })
                .collect(),
            None => self
                .bank_catalogue
                .as_ref()
                .map(|catalogue| {
                    catalogue
                        .cues()
                        .iter()
                        .enumerate()
                        .map(|(index, cue)| CueView {
                            index,
                            name: cue.name.clone(),
                            description: cue.description.clone(),
                            changed: false,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        cues.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
        let channel = self.bank_panel.preview_playing;
        let playing = matches!(
            self.bank_panel.pending,
            Some(Operation::Preview { .. } | Operation::CandidatePreview { .. })
        ) || channel
            .is_some_and(|channel| self.audio.status().active_voices[channel.index()] > 0);
        BankStatus {
            cues,
            busy: self.worker.busy(),
            dirty: self.bank_panel.editor.dirty() || self.bank_panel.fields_changed,
            playing,
            message: self.bank_panel.message.clone(),
            catalogue: self.bank_catalogue.is_some(),
            overwrite: self.bank_panel.overwrite_target.and_then(|(_, target)| {
                self.bank_panel
                    .editor
                    .library()
                    .bank(target)
                    .ok()
                    .map(|bank| bank.name().to_owned())
            }),
            user_name: bank.map(|bank| bank.name().to_owned()),
        }
    }

    pub(in crate::desktop) fn modern_bank_phrase(&self) -> usize {
        self.bank_panel.phrase
    }

    pub(in crate::desktop) fn modern_bank_choose_phrase(&mut self, index: usize) {
        if index == self.bank_panel.phrase {
            return;
        }
        self.stop_bank_preview();
        if self.bank_panel.selected.is_some() {
            self.bank_panel.select(self.bank_panel.selected, index);
        } else {
            self.bank_panel.phrase = index;
        }
    }

    /// Play the selected cue: the user bank's sound, or the supplied bank's
    /// file (falling back to the common sound, as the game does).
    pub(in crate::desktop) fn modern_bank_play(&mut self) {
        self.stop_bank_preview();
        if self.bank_panel.selected.is_some() {
            self.preview_bank_sound();
            return;
        }
        let result = (|| {
            let catalogue = self
                .bank_catalogue
                .as_ref()
                .ok_or("The speech cue catalogue is still loading.")?;
            let cue = catalogue
                .cues()
                .get(self.bank_panel.phrase)
                .ok_or("Choose a cue first.")?;
            let paths = cue.preview_paths(&self.bank_directory)?;
            let default = paths.default.as_str().to_owned();
            let path = paths
                .selected
                .map(|path| path.as_str().to_owned())
                .unwrap_or_else(|| default.clone());
            let source = self
                .source
                .clone()
                .ok_or("Choose the original game-data folder first.")?;
            self.worker.bank_sound_bytes(source, path.clone())?;
            Ok::<_, String>((path, default))
        })();
        match result {
            Ok((path, default)) => {
                self.worker.bind_owner(self.job_owner_stamp());
                let default = (default != path).then_some(default);
                self.bank_panel.pending = Some(Operation::Preview {
                    channel: AudioChannel::Speech,
                    path,
                    default,
                    first_error: None,
                });
                self.remember_bank_operation();
            }
            Err(error) => self.bank_panel.message = error,
        }
    }

    pub(in crate::desktop) fn modern_bank_stop(&mut self) {
        self.stop_bank_preview();
    }

    /// Put back the sound the selected cue had when the bank was made.
    pub(in crate::desktop) fn modern_bank_restore(&mut self) {
        let Some(id) = self.bank_panel.selected else {
            return;
        };
        self.stop_bank_preview();
        if let Err(error) = self
            .bank_panel
            .editor
            .restore_original_sound(id, self.bank_panel.phrase)
        {
            self.bank_panel.message = error;
        }
    }

    /// A chosen WAV file: its folder becomes the user sound folder. Returns
    /// the relative filename once the folder is (being) inspected.
    pub(in crate::desktop) fn modern_bank_wav_chosen(
        &mut self,
        path: &std::path::Path,
    ) -> Result<String, String> {
        let (Some(folder), Some(file)) = (
            path.parent().and_then(|folder| folder.to_str()),
            path.file_name().and_then(|file| file.to_str()),
        ) else {
            return Err("That file's path cannot be used.".to_owned());
        };
        if self.worker.busy() {
            return Err("Wait for the current bank operation.".to_owned());
        }
        self.bank_panel.user_file = file.to_owned();
        let same_folder = self.bank_panel.user_source.is_some()
            && Path::new(&self.bank_panel.user_root) == Path::new(folder);
        if !same_folder {
            self.bank_panel.user_root = folder.to_owned();
            self.bank_panel.user_source = None;
            self.inspect_bank_sound_folder();
        }
        Ok(file.to_owned())
    }

    /// The remembered WAV folder, to open the file dialog in.
    pub(in crate::desktop) fn modern_bank_wav_folder(&self) -> Option<PathBuf> {
        let folder = PathBuf::from(&self.bank_panel.user_root);
        (!self.bank_panel.user_root.is_empty() && folder.is_dir()).then_some(folder)
    }

    /// Replace the selected cue with `file` once its folder is ready.
    /// Returns false while it must wait.
    pub(in crate::desktop) fn modern_bank_replace(&mut self, file: &str) -> bool {
        if self.worker.busy() || self.bank_panel.pending.is_some() {
            return false;
        }
        if self.bank_panel.user_source.is_some() {
            self.bank_panel.user_file = file.to_owned();
            self.import_bank_sound();
        }
        true
    }

    /// Save the library under `name`: the selected bank itself, or a new
    /// bank made from the shown one. Replacing another bank asks first.
    pub(in crate::desktop) fn modern_bank_save(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        let current = self
            .bank_panel
            .selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .map(|bank| bank.name().to_owned());
        if current.is_none_or(|current| !current.eq_ignore_ascii_case(name)) {
            self.submit_original_bank_save_as(name)?;
            if self.bank_panel.overwrite_target.is_some() {
                return Ok(());
            }
        }
        self.save_bank_library();
        Ok(())
    }

    /// Answer the replace-existing-bank question; replacing also saves.
    pub(in crate::desktop) fn modern_bank_overwrite(&mut self, replace: bool) {
        let Some((source, target)) = self.bank_panel.overwrite_target.take() else {
            return;
        };
        if !replace {
            self.bank_panel.frontend.staged_overwrite = None;
            return;
        }
        match self.confirm_original_bank_copy_over(source, target) {
            Ok(()) => {
                self.bank_panel.select(Some(target), self.bank_panel.phrase);
                self.save_bank_library();
            }
            Err(error) => self.bank_panel.message = error,
        }
    }

    /// Delete the selected user bank from the saved library.
    pub(in crate::desktop) fn modern_bank_delete(&mut self) {
        let Some(id) = self.bank_panel.selected else {
            return;
        };
        self.stop_bank_preview();
        match self.bank_panel.editor.delete(id) {
            Ok(()) => {
                self.bank_panel.select(None, 0);
                self.save_bank_library();
            }
            Err(error) => self.bank_panel.message = error,
        }
    }

    /// Whether a save is still running.
    pub(in crate::desktop) fn modern_bank_saving(&self) -> bool {
        matches!(self.bank_panel.pending, Some(Operation::Save(_)))
    }

    /// Forget unsaved edits before leaving.
    pub(in crate::desktop) fn modern_bank_discard(&mut self) {
        self.stop_bank_preview();
        self.bank_panel.editor.cancel();
        self.bank_panel.fields_changed = false;
        self.bank_panel.overwrite_target = None;
        self.bank_panel
            .select(self.bank_panel.selected, self.bank_panel.phrase);
    }
}
