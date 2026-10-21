use super::*;
use crate::StringErr;
use crate::bank_library::FILE_NAME;

/// The last user WAV folder (0x403620 stores `Wave Directory` in the
/// per-user profile on close; read again at start).
const WAVE_DIRECTORY_FILE: &str = "bank-editor-wave-directory.txt";
const MAX_WAVE_DIRECTORY_BYTES: u64 = 4096;

impl DesktopShell {
    /// Canonical original game-data roots that every user store refuses.
    pub(in crate::desktop) fn original_data_roots(&self) -> Vec<PathBuf> {
        [
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game")),
            std::env::current_dir()
                .ok()
                .map(|working| working.join("game")),
            self.selected_root.clone(),
            (!self.root_text.is_empty()).then(|| PathBuf::from(&self.root_text)),
        ]
        .into_iter()
        .flatten()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect()
    }
    /// The admitted user editor storage directory and the original roots its
    /// stores refuse; `unavailable` reports a missing settings directory.
    pub(in crate::desktop) fn editor_storage(
        &self,
        unavailable: &str,
    ) -> Result<(PathBuf, Vec<PathBuf>), String> {
        let directory = self
            .walk_preferences
            .as_ref()
            .ok_or(unavailable)?
            .directory();
        self.user_storage_allowed(directory)?;
        Ok((directory.to_owned(), self.original_data_roots()))
    }
    pub(super) fn bank_store(&self) -> Result<BankStore, String> {
        let (directory, roots) = self.editor_storage(
            "User storage is unavailable; existing banks and assignments retained.",
        )?;
        BankStore::new(directory, roots)
    }
    pub(in crate::desktop) fn ensure_bank_audio_loaded(&mut self) -> bool {
        self.finish_bank_job_error();
        if self.bank_panel.load_finished {
            return true;
        }
        if !self.bank_panel.initialized && !self.worker.busy() {
            self.load_bank_library();
        }
        self.bank_panel.load_finished
    }
    pub(super) fn load_bank_library(&mut self) {
        let result = self.bank_store().and_then(|store| {
            self.worker.load_content(store.content().clone(), |b| {
                BankLibrary::from_bytes(b).map(|_| ())
            })
        });
        self.bank_panel.initialized = true;
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.bank_panel.load_finished = false;
                self.bank_panel.pending = Some(Operation::Load);
                self.remember_bank_operation();
                self.bank_panel.message = "Loading saved sound banks…".to_owned();
            }
            Err(e) => {
                self.bank_panel.load_finished = true;
                self.bank_panel.message = e;
            }
        }
    }
    pub(super) fn save_bank_library(&mut self) {
        let result = self
            .bank_panel
            .commit_fields()
            .and_then(|()| self.bank_store())
            .and_then(|store| {
                let snapshot = self.bank_panel.editor.library().clone();
                let bytes = snapshot.to_bytes()?;
                self.worker
                    .save_content(store.content().clone(), bytes, |b| {
                        BankLibrary::from_bytes(b).map(|_| ())
                    })?;
                Ok(snapshot)
            });
        match result {
            Ok(snapshot) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.bank_panel.pending = Some(Operation::Save(snapshot));
                self.remember_bank_operation();
                self.bank_panel.message = "Saving sound banks atomically…".to_owned();
            }
            Err(e) => {
                self.bank_panel.pending_assignment = None;
                self.bank_panel.message = e;
            }
        }
    }
    pub(in crate::desktop) fn accept_bank_library_content(
        &mut self,
        inspection: &Inspection,
    ) -> bool {
        match inspection {
            Inspection::ContentLoaded { name, bytes }
                if name == FILE_NAME
                    && matches!(self.bank_panel.pending, Some(Operation::Load)) =>
            {
                if !self.bank_operation_current() {
                    return true;
                }
                self.bank_panel.frontend.operation_owner = None;
                let selection = (self.bank_panel.selected, self.bank_panel.phrase);
                let sample = selection
                    .0
                    .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                    .and_then(|bank| bank.phrases().get(selection.1))
                    .map(|phrase| (phrase.kind, phrase.filename.clone()));
                self.bank_panel.pending = None;
                self.bank_panel.load_finished = true;
                let result = bytes
                    .as_deref()
                    .map(BankLibrary::from_bytes)
                    .transpose()
                    .and_then(|library| {
                        let library = library.unwrap_or_default();
                        let resolver = BankAudioResolver::new(library.clone())?;
                        Ok((library, Arc::new(resolver)))
                    });
                match result {
                    Ok((library, resolver)) => {
                        self.bank_panel.editor = BankEditor::new(library);
                        self.bank_panel.resolver = Some(resolver);
                        let selected = selection
                            .0
                            .filter(|id| self.bank_panel.editor.library().bank(*id).is_ok())
                            .or_else(|| {
                                self.bank_panel
                                    .editor
                                    .library()
                                    .banks()
                                    .first()
                                    .map(|bank| bank.id())
                            });
                        let phrase = selected
                            .filter(|id| Some(*id) == selection.0)
                            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                            .and_then(|bank| {
                                sample.as_ref().and_then(|(kind, filename)| {
                                    bank.phrases().iter().position(|phrase| {
                                        phrase.kind == *kind
                                            && phrase.filename.eq_ignore_ascii_case(filename)
                                    })
                                })
                            })
                            .unwrap_or(0);
                        self.bank_panel.select(selected, phrase);
                        self.bank_panel.message="Saved sound banks restored. Edits and assignments remain in this application.".to_owned();
                    }
                    Err(e) => {
                        self.bank_panel.message =
                            format!("{e} Previous valid banks and assignments retained.")
                    }
                }
                true
            }
            Inspection::ContentSaved { name }
                if name == FILE_NAME
                    && matches!(self.bank_panel.pending, Some(Operation::Save(_))) =>
            {
                if !self.bank_operation_current() {
                    return true;
                }
                let Some(Operation::Save(snapshot)) = self.bank_panel.pending.take() else {
                    unreachable!()
                };
                let mut saved = false;
                match BankAudioResolver::new(snapshot.clone()) {
                    Ok(resolver) => {
                        self.bank_panel.editor.saved_snapshot(snapshot);
                        saved = true;
                        self.bank_panel.resolver = Some(Arc::new(resolver));
                        self.bank_panel.load_finished = true;
                        self.bank_panel.message =
                            "Sound banks saved. Saved banks are available after restarting."
                                .to_owned();
                    }
                    Err(e) => {
                        self.bank_panel.message = e;
                        self.bank_panel.back_after_save = false;
                        self.bank_panel.pending_assignment = None;
                    }
                }
                self.original_bank_save_completed(saved);
                if std::mem::take(&mut self.bank_panel.back_after_save) {
                    self.back();
                }
                true
            }
            _ => false,
        }
    }
    /// A saved-library load superseded by a later edit or navigation is
    /// started again when banks are next needed; otherwise the run would
    /// continue without the user's saved banks.
    pub(in crate::desktop) fn retry_cancelled_bank_load(&mut self) {
        if matches!(self.bank_panel.pending, Some(Operation::Load)) {
            self.bank_panel.pending = None;
            self.bank_panel.initialized = false;
        }
    }
    pub(super) fn finish_bank_job_error(&mut self) {
        if self.bank_panel.pending.is_some() && !self.worker.busy() {
            if !self.bank_operation_current() {
                return;
            }
            if let Some(Operation::Preview {
                channel,
                path: _,
                default: Some(default),
                first_error: None,
            }) = self.bank_panel.pending.take()
            {
                let first = self.data_message.clone();
                if let Some(source) = &self.source
                    && self
                        .worker
                        .bank_sound_bytes(source.clone(), default.clone())
                        .is_ok()
                {
                    self.worker.bind_owner(self.job_owner_stamp());
                    self.bank_panel.pending = Some(Operation::Preview {
                        channel,
                        path: default,
                        default: None,
                        first_error: Some(first),
                    });
                    return;
                }
            }
            self.bank_panel.pending = None;
            self.original_bank_save_completed(false);
            self.bank_panel.load_finished = true;
            self.bank_panel.back_after_save = false;
            self.bank_panel.pending_assignment = None;
            self.bank_panel.message = format!(
                "{} Previous banks, assignments, user data and valid playback retained.",
                self.data_message
            );
        }
    }
    pub(super) fn inspect_bank_sound_folder(&mut self) {
        match self.worker.bank_audio_source(
            PathBuf::from(&self.bank_panel.user_root),
            self.original_data_roots(),
        ) {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.bank_panel.pending = Some(Operation::AudioRoot);
                self.remember_bank_operation();
                self.bank_panel.message = "Inspecting the user WAV folder…".to_owned();
            }
            Err(e) => self.bank_panel.message = e,
        }
    }
    pub(super) fn import_bank_sound(&mut self) {
        let result = self.bank_panel.commit_fields().and_then(|()| {
            let bank = self
                .bank_panel
                .selected
                .ok_or("Choose a bank and phrase first.")?;
            let phrase = self.bank_panel.phrase;
            let source = self
                .bank_panel
                .user_source
                .clone()
                .ok_or("Inspect a user sound folder first.")?;
            let path = AssetPath::parse(&self.bank_panel.user_file)
                .string_err()?
                .as_str()
                .to_owned();
            self.worker.bank_sound_bytes(source, path.clone())?;
            Ok((bank, phrase, path))
        });
        match result {
            Ok((bank, phrase, path)) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.bank_panel.pending = Some(Operation::Replace { bank, phrase, path });
                self.remember_bank_operation();
                self.bank_panel.message = "Validating the complete user PCM WAV…".to_owned();
            }
            Err(e) => self.bank_panel.message = e,
        }
    }
    pub(in crate::desktop) fn accept_bank_audio_source(
        &mut self,
        source: Arc<NativeDirectory>,
        root: PathBuf,
    ) {
        if !matches!(self.bank_panel.pending, Some(Operation::AudioRoot)) {
            return;
        }
        if !self.bank_operation_current() {
            return;
        }
        self.bank_panel.frontend.operation_owner = None;
        self.bank_panel.pending = None;
        self.bank_panel.user_source = Some(source);
        self.bank_panel.user_root = root.to_string_lossy().into_owned();
        self.bank_panel.message =
            "User sound folder ready. Choose a relative WAV filename.".to_owned();
        if let Err(error) = self.remember_bank_wave_directory() {
            self.bank_panel.message = format!("{} {error}", self.bank_panel.message);
        }
    }

    fn bank_wave_directory_file(&self) -> Result<PathBuf, String> {
        let directory = self
            .walk_preferences
            .as_ref()
            .ok_or("User storage is unavailable; the WAV folder is kept for this session.")?
            .directory();
        self.user_storage_allowed(directory)?;
        Ok(directory.join(WAVE_DIRECTORY_FILE))
    }

    /// Keep the accepted user WAV folder across sessions (atomic replace).
    pub(super) fn remember_bank_wave_directory(&self) -> Result<(), String> {
        let file = self.bank_wave_directory_file()?;
        let partial = file.with_extension("txt.part");
        file.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&partial, self.bank_panel.user_root.as_bytes()))
            .and_then(|()| std::fs::rename(&partial, &file))
            .map_err(|error| {
                let _ = std::fs::remove_file(&partial);
                format!("The WAV folder could not be remembered: {error}")
            })
    }

    /// Offer the remembered WAV folder once per session when none is set.
    pub(super) fn restore_bank_wave_directory(&mut self) {
        if std::mem::replace(&mut self.bank_panel.wave_directory_restored, true)
            || !self.bank_panel.user_root.is_empty()
        {
            return;
        }
        let Ok(file) = self.bank_wave_directory_file() else {
            return;
        };
        let Ok(metadata) = std::fs::metadata(&file) else {
            return;
        };
        if metadata.len() > MAX_WAVE_DIRECTORY_BYTES {
            return;
        }
        if let Ok(text) = std::fs::read_to_string(&file) {
            let folder = text.trim();
            if !folder.is_empty() && Path::new(folder).is_dir() {
                self.bank_panel.user_root = folder.to_owned();
            }
        }
    }
    pub(in crate::desktop) fn accept_bank_sound_bytes(&mut self, path: String, bytes: Vec<u8>) {
        if !self.bank_operation_current() {
            return;
        }
        let Some(operation) = self.bank_panel.pending.take() else {
            return;
        };
        match operation {
            Operation::Replace {
                bank,
                phrase,
                path: expected,
            } if expected == path => {
                self.bank_panel.message = match self
                    .bank_panel
                    .editor
                    .replace_sound(bank, phrase, bytes)
                {
                    Ok(info) => format!(
                        "User sound retained: {} Hz, {} channels, {} frames. Save the bank to commit it.",
                        info.sample_rate, info.channels, info.frames
                    ),
                    Err(e) => e,
                };
            }
            Operation::Preview {
                channel,
                path: expected,
                first_error,
                ..
            } if expected == path => {
                self.play_bank_bytes(channel, Arc::from(bytes));
                if let Some(first) = first_error {
                    self.bank_panel.message = format!(
                        "Selected sound unavailable: {first} Default phrase preview: {}",
                        self.bank_panel.message
                    );
                }
            }
            Operation::CandidatePreview {
                channel,
                path: expected,
            } if expected == path => {
                if self.play_bank_bytes(channel, Arc::from(bytes)) {
                    self.bank_panel.message="Candidate user WAV preview playing. The current phrase and bank assignment are unchanged.".to_owned();
                }
            }
            other => self.bank_panel.pending = Some(other),
        }
        if self.bank_panel.pending.is_none() {
            self.bank_panel.frontend.operation_owner = None;
        }
    }
}
