//! Integrated user bank editor. Generic storage and the existing source worker
//! retain IO/cancellation ownership; the normal audio owner consumes saved state.
use super::hotseat::scroll_focused;
use super::*;
use crate::bank_library::{
    BankAudioResolver, BankEditor, BankLibrary, BankStore, Sound, SoundKind, validate_bank_name,
};

mod frontend;
mod navigation;
mod picker;
mod preview;
mod resources;
mod storage;
pub(in crate::desktop) use frontend::modern as modern_banks;

pub(super) use picker::draw_picker;

pub(super) const SUPPORTED_GAMEPLAY_EFFECTS: [&str; 15] = [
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
];

/// Supplied `Data/Wav/Speech` folders containing at least one `.wav` file.
/// The root `Data/Wav/Speech/*.wav` folder is represented by `""` (Default).
pub(super) fn supplied_speech_bank_folders(
    source: Option<&NativeDirectory>,
) -> std::collections::BTreeSet<String> {
    let mut folders = std::collections::BTreeSet::new();
    let Some(source) = source else {
        return folders;
    };
    for info in source.files() {
        let parts: Vec<_> = info.path.split('/').collect();
        if parts.len() >= 4
            && parts[0].eq_ignore_ascii_case("Data")
            && parts[1].eq_ignore_ascii_case("Wav")
            && parts[2].eq_ignore_ascii_case("Speech")
            && info.path.to_ascii_lowercase().ends_with(".wav")
        {
            if parts.len() == 4 {
                folders.insert(String::new());
            } else if parts.len() == 5 && validate_bank_name(parts[3]).is_ok() {
                folders.insert(parts[3].to_owned());
            }
        }
    }
    folders
}

pub(super) struct BankPanel {
    frontend: frontend::OriginalBank,
    editor: BankEditor,
    selected: Option<u64>,
    phrase: usize,
    name: String,
    phrase_name: String,
    description: String,
    fields_changed: bool,
    user_root: String,
    user_source: Option<Arc<NativeDirectory>>,
    user_file: String,
    initialized: bool,
    load_finished: bool,
    resolver: Option<Arc<BankAudioResolver>>,
    pending: Option<Operation>,
    message: String,
    back_after_save: bool,
    caller: Option<Box<crate::shell::Shell>>,
    restore_picker_focus: bool,
    back_prompt: bool,
    back_prompt_fresh: bool,
    last_focus: Option<ui::Id>,
    restore_bank_focus: bool,
    pending_assignment: Option<String>,
    overwrite_target: Option<(u64, u64)>,
    picker_choice: String,
    preview_playing: Option<AudioChannel>,
    last_match_speech: Option<crate::cue_audio::CuePlayback>,
    last_match_error: Option<String>,
    /// The user's BankEditor.exe captions, hints and background,
    /// reloaded when the data folder or selected language changes.
    presentation: Option<Presentation>,
    /// The remembered user WAV folder was offered once this session.
    wave_directory_restored: bool,
}
/// Original presentation resources for one data folder and language.
pub(super) struct Presentation {
    key: (usize, Option<u16>),
    resources: Option<resources::BankEditorResources>,
    background: Option<ui::TextureHandle>,
}
enum Operation {
    Load,
    Save(BankLibrary),
    AudioRoot,
    Replace {
        bank: u64,
        phrase: usize,
        path: String,
    },
    CandidatePreview {
        channel: AudioChannel,
        path: String,
    },
    Preview {
        channel: AudioChannel,
        path: String,
        default: Option<String>,
        first_error: Option<String>,
    },
}
impl Default for BankPanel {
    fn default() -> Self {
        Self {
            frontend: frontend::OriginalBank::default(),
            editor: BankEditor::new(BankLibrary::default()),
            selected: None,
            phrase: 0,
            name: "My voices".to_owned(),
            phrase_name: String::new(),
            description: String::new(),
            fields_changed: false,
            user_root: String::new(),
            user_source: None,
            user_file: String::new(),
            initialized: false,
            load_finished: false,
            resolver: None,
            pending: None,
            message:
                "Save user banks to keep edits after restarting. Original sounds remain read-only."
                    .to_owned(),
            back_after_save: false,
            caller: None,
            restore_picker_focus: false,
            back_prompt: false,
            back_prompt_fresh: false,
            last_focus: None,
            restore_bank_focus: false,
            pending_assignment: None,
            overwrite_target: None,
            picker_choice: String::new(),
            preview_playing: None,
            last_match_speech: None,
            last_match_error: None,
            presentation: None,
            wave_directory_restored: false,
        }
    }
}
impl BankPanel {
    pub(super) fn audio_resolver(&self) -> Option<Arc<BankAudioResolver>> {
        self.resolver.clone()
    }
    /// Only the actual committed host calls this after successful voice admission.
    pub(super) fn note_match_audio(&mut self, played: &crate::cue_audio::CuePlayback) {
        if played.banked && played.handle != 0 {
            self.last_match_speech = Some(played.clone());
        }
    }
    pub(super) fn note_match_audio_failure(&mut self, error: &str) {
        // Keep the latest actual committed failure until explicitly dismissed;
        // another actor's successful cue must not hide a failure in this batch.
        self.last_match_error = Some(error.chars().take(2048).collect());
    }
    pub(super) fn draw_match_audio_notice(&self, ui: &mut ui::Ui) {
        // Fixed child scope keeps changing notice count/text from changing
        // sibling gameplay controls' automatically allocated widget identities.
        ui.push_id("committed-bank-audio-notice", |ui| {
            if let Some(error) = &self.last_match_error {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Most recent committed audio failure: {error}"),
                );
            }
            if let Some(played) = &self.last_match_speech {
                let text = format!(
                    "Last committed bank speech: {} ({})",
                    played.path.as_str(),
                    if played.used_default {
                        "default fallback"
                    } else {
                        "selected"
                    }
                );
                if played.used_default {
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                } else {
                    ui.label(text);
                }
            }
        });
    }
    fn select(&mut self, id: Option<u64>, phrase: usize) {
        self.selected = id.filter(|id| self.editor.library().bank(*id).is_ok());
        self.phrase = phrase;
        self.fields_changed = false;
        if let Some(bank) = self
            .selected
            .and_then(|id| self.editor.library().bank(id).ok())
        {
            self.name = bank.name().to_owned();
            self.phrase = self.phrase.min(bank.phrases().len().saturating_sub(1));
            if let Some(p) = bank.phrases().get(self.phrase) {
                self.phrase_name = p.name.clone();
                self.description = p.description.clone();
            }
        }
    }
    fn commit_fields(&mut self) -> Result<(), String> {
        if !self.fields_changed {
            return Ok(());
        }
        let Some(id) = self.selected else {
            // With no selected bank this text is a proposed creation name,
            // rather than metadata belonging to a deleted/other bank.
            self.fields_changed = false;
            return Ok(());
        };
        self.editor.edit_metadata(
            id,
            &self.name,
            self.phrase,
            &self.phrase_name,
            &self.description,
        )?;
        self.fields_changed = false;
        Ok(())
    }
}

impl DesktopShell {
    pub(super) fn open_bank_editor(&mut self) {
        self.bank_panel.frontend = frontend::OriginalBank::default();
        self.bank_panel.caller = None;
        self.bank_panel.restore_picker_focus = false;
        self.bank_panel.back_prompt = false;
        self.bank_panel.pending_assignment = None;
        self.bank_panel.overwrite_target = None;
        self.install_team_bank_picker(draw_picker);
        if !self.bank_panel.initialized && !self.worker.busy() {
            self.load_bank_library();
        }
    }
    pub(super) fn bank_editor_ui(&mut self, ui: &mut ui::Ui) {
        self.show_bank_overwrite_prompt(ui.ctx());
        self.show_bank_back_prompt(ui.ctx());
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            return;
        }
        if std::mem::take(&mut self.bank_panel.restore_bank_focus)
            && let Some(id) = self.bank_panel.last_focus
        {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        if !self.bank_panel.back_prompt && self.bank_panel.overwrite_target.is_none() {
            self.bank_panel.last_focus = ui.ctx().memory(|m| m.focused());
        }
        self.finish_bank_job_error();
        if !self.bank_panel.initialized && !self.worker.busy() {
            self.load_bank_library();
        }
        ui.heading("Sound bank library and editor");
        ui.label(&self.bank_panel.message);
        ui.push_id("bank-audio-history", |ui| {
            if let Some(error) = &self.bank_panel.last_match_error {
                ui.label(format!("Most recent committed audio failure: {error}"));
            }
            if bank_button(ui, "Dismiss committed audio notice").clicked() {
                self.bank_panel.last_match_error = None;
                self.bank_panel.last_match_speech = None;
            }
            if let Some(played) = &self.bank_panel.last_match_speech {
                ui.label(format!(
                    "Last match bank speech: {} ({})",
                    played.path.as_str(),
                    if played.used_default {
                        "default fallback"
                    } else {
                        "selected"
                    }
                ));
            }
        });
        // Keep the existing catalogue/selected/default preview consumer and IDs.
        self.banks(ui);
        if bank_button(ui, "Enable or retry bank audio").clicked() {
            self.audio_retry_requested = true;
            ui.ctx().request_repaint();
        }
        if bank_button(ui, "Stop user bank preview").clicked() {
            self.stop_bank_preview();
        }
        if self.worker.busy() {
            ui.label("Bank operation in progress…");
            if !matches!(self.bank_panel.pending, Some(Operation::Save(_)))
                && bank_button(ui, "Cancel bank operation").clicked()
            {
                if matches!(self.bank_panel.pending, Some(Operation::Load)) {
                    self.bank_panel.load_finished = true;
                }
                self.worker.cancel();
                self.bank_panel.pending = None;
                self.bank_panel.message =
                    "Bank operation cancelled; prior banks, assignments and playback retained."
                        .to_owned();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        ui.separator();
        ui.heading("User banks");
        bank_field(
            ui,
            "User bank name (1–32 ASCII bytes)",
            "native-bank-name",
            &mut self.bank_panel.name,
            32,
            &mut self.bank_panel.fields_changed,
        );
        ui.horizontal_wrapped(|ui| {
            if bank_enabled(
                ui,
                self.bank_catalogue.is_some(),
                "Create user bank from catalogue",
            )
            .clicked()
            {
                let result = self.bank_panel.editor.create(
                    &self.bank_panel.name,
                    self.bank_catalogue.as_ref().unwrap(),
                    &self.bank_directory,
                );
                match result {
                    Ok(id) => self.bank_panel.select(Some(id), 0),
                    Err(error) => self.bank_panel.message = error,
                }
            }
            if bank_enabled(
                ui,
                self.bank_panel.selected.is_some(),
                "Copy as entered bank name",
            )
            .clicked()
            {
                let source = self.bank_panel.selected.unwrap();
                let target = self
                    .bank_panel
                    .editor
                    .library()
                    .banks()
                    .iter()
                    .find(|b| b.name().eq_ignore_ascii_case(&self.bank_panel.name))
                    .map(|b| b.id());
                match target {
                    Some(target) if target != source => {
                        self.bank_panel.overwrite_target = Some((source, target));
                        self.bank_panel.back_prompt_fresh = true;
                    }
                    _ => {
                        let result = self
                            .bank_panel
                            .editor
                            .duplicate(source, &self.bank_panel.name);
                        match result {
                            Ok(id) => self.bank_panel.select(Some(id), 0),
                            Err(error) => self.bank_panel.message = error,
                        }
                    }
                }
            }
            if bank_enabled(ui, self.bank_panel.selected.is_some(), "Delete user bank").clicked() {
                match self
                    .bank_panel
                    .editor
                    .delete(self.bank_panel.selected.unwrap())
                {
                    Ok(()) => self.bank_panel.select(None, 0),
                    Err(error) => self.bank_panel.message = error,
                }
            }
            if bank_enabled(ui, self.bank_panel.editor.can_undo(), "Undo bank change").clicked() {
                self.bank_panel.editor.undo();
                self.bank_panel
                    .select(self.bank_panel.selected, self.bank_panel.phrase);
            }
        });
        let mut selected = self.bank_panel.selected;
        let label = ui.label("User bank to edit");
        let current = selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .map(|b| b.name())
            .unwrap_or("Choose a user bank");
        let response = ui::ComboBox::from_id_salt("native-bank-choice")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for bank in self.bank_panel.editor.library().banks() {
                    ui.selectable_value(&mut selected, Some(bank.id()), bank.name());
                }
            })
            .response
            .labelled_by(label.id);
        scroll_focused(&response);
        if selected != self.bank_panel.selected {
            match self.bank_panel.commit_fields() {
                Ok(()) => self.bank_panel.select(selected, 0),
                Err(e) => self.bank_panel.message = e,
            }
        }
        let mut phrase = self.bank_panel.phrase;
        if let Some(bank) = self
            .bank_panel
            .selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
        {
            let label = ui.label("Phrase or effect");
            let current = bank
                .phrases()
                .get(phrase)
                .map(|p| p.name.as_str())
                .unwrap_or("Choose a phrase");
            let response = ui::ComboBox::from_id_salt("native-bank-phrase")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (index, p) in bank.phrases().iter().enumerate() {
                        ui.selectable_value(
                            &mut phrase,
                            index,
                            format!("{} · {}", p.name, p.filename),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
            scroll_focused(&response);
        }
        if phrase != self.bank_panel.phrase {
            match self.bank_panel.commit_fields() {
                Ok(()) => self.bank_panel.select(self.bank_panel.selected, phrase),
                Err(e) => self.bank_panel.message = e,
            }
        }
        if let Some(p) = self
            .bank_panel
            .selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .and_then(|b| b.phrases().get(self.bank_panel.phrase))
        {
            ui.label(format!("{} · {:?} · fixed WAV mapping", p.filename, p.kind));
            bank_field(
                ui,
                "Phrase display name",
                "native-phrase-name",
                &mut self.bank_panel.phrase_name,
                255,
                &mut self.bank_panel.fields_changed,
            );
            bank_field(
                ui,
                "Phrase description",
                "native-phrase-description",
                &mut self.bank_panel.description,
                4096,
                &mut self.bank_panel.fields_changed,
            );
            ui.horizontal_wrapped(|ui| {
                if bank_button(ui, "Keep bank metadata edits").clicked()
                    && let Err(e) = self.bank_panel.commit_fields()
                {
                    self.bank_panel.message = e;
                }
                if bank_button(ui, "Revert bank field edits").clicked() {
                    self.bank_panel
                        .select(self.bank_panel.selected, self.bank_panel.phrase);
                }
                if bank_button(ui, "Preview edited sound").clicked() {
                    self.preview_bank_sound();
                }
                if bank_button(ui, "Remove sound from user bank").clicked()
                    && let Err(e) = self
                        .bank_panel
                        .editor
                        .remove_sound(self.bank_panel.selected.unwrap(), self.bank_panel.phrase)
                {
                    self.bank_panel.message = e;
                }
                if bank_button(ui, "Reset to imported sound").clicked()
                    && let Err(e) = self.bank_panel.editor.restore_original_sound(
                        self.bank_panel.selected.unwrap(),
                        self.bank_panel.phrase,
                    )
                {
                    self.bank_panel.message = e;
                }
                if bank_button(ui, "Restore default sound").clicked()
                    && let Err(e) = self.bank_panel.editor.restore_default_sound(
                        self.bank_panel.selected.unwrap(),
                        self.bank_panel.phrase,
                    )
                {
                    self.bank_panel.message = e;
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            let mut effect = None;
            let response = ui::ComboBox::from_id_salt("native-bank-add-effect")
                .selected_text("Add supported gameplay effect")
                .show_ui(ui, |ui| {
                    for name in SUPPORTED_GAMEPLAY_EFFECTS {
                        if ui.selectable_label(false, name).clicked() {
                            effect = Some(name);
                        }
                    }
                });
            scroll_focused(&response.response);
            if let (Some(name), Some(id)) = (effect, self.bank_panel.selected) {
                match self.bank_panel.editor.add_effect(id, name, name) {
                    Ok(()) => self.bank_panel.select(
                        Some(id),
                        self.bank_panel
                            .editor
                            .library()
                            .bank(id)
                            .unwrap()
                            .phrases()
                            .len()
                            - 1,
                    ),
                    Err(e) => self.bank_panel.message = e,
                }
            }
        });
        ui.small("Effects overlays are a native extension. Original names.wdb speech filenames and opaque metadata are retained; list order does not assign gameplay cue IDs.");
        bank_field(
            ui,
            "User sound folder (outside game data)",
            "user-sound-root",
            &mut self.bank_panel.user_root,
            MAX_PATH_CHARS,
            &mut false,
        );
        if bank_button(ui, "Inspect user sound folder").clicked() {
            self.inspect_bank_sound_folder();
        }
        bank_field(
            ui,
            "User WAV filename relative to that folder",
            "user-sound-file",
            &mut self.bank_panel.user_file,
            MAX_PATH_CHARS,
            &mut false,
        );
        if bank_enabled(
            ui,
            self.bank_panel.user_source.is_some(),
            "Preview candidate user WAV",
        )
        .clicked()
        {
            self.preview_candidate_bank_sound();
        }
        if bank_enabled(
            ui,
            self.bank_panel.selected.is_some() && self.bank_panel.user_source.is_some(),
            "Replace phrase with user WAV",
        )
        .clicked()
        {
            self.import_bank_sound();
        }
        ui.small("Integer PCM WAV: 8/16/24/32 bit, at most 8 channels, 192 kHz, 120 seconds and 16 MiB. Nothing is written into original data.");
        ui.horizontal_wrapped(|ui| {
            if bank_button(ui, "Save sound bank library").clicked() {
                self.save_bank_library();
            }
            if bank_button(ui, "Discard edits and reload saved banks").clicked() {
                self.load_bank_library();
            }
        });
        ui.label(
            if self.bank_panel.editor.dirty() || self.bank_panel.fields_changed {
                "Unsaved bank changes"
            } else {
                "Saved bank library unchanged"
            },
        );
        if self.bank_panel.caller.is_some()
            && bank_button(ui, "Assign saved bank and return to team").clicked()
        {
            self.assign_bank_and_return();
        }
        ui.label(&self.audio_message);
    }
    pub(in crate::desktop) fn bank_editor_back(&mut self) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            return true;
        }
        if self.bank_panel.overwrite_target.take().is_some() {
            self.bank_panel.restore_bank_focus = true;
            return false;
        }
        self.finish_bank_job_error();
        if matches!(self.bank_panel.pending, Some(Operation::Save(_))) {
            self.bank_panel.back_after_save = true;
            self.bank_panel.message = "Finishing the requested atomic bank save…".to_owned();
            return false;
        }
        if self.bank_panel.back_prompt {
            return false;
        }
        if matches!(self.bank_panel.pending, Some(Operation::Load)) {
            self.bank_panel.load_finished = true;
        }
        self.worker.cancel();
        self.bank_panel.pending = None;
        self.stop_bank_preview();
        self.stop_speech_preview();
        if self.bank_panel.editor.dirty() || self.bank_panel.fields_changed {
            self.bank_panel.back_prompt = true;
            self.bank_panel.back_prompt_fresh = true;
            return false;
        }
        if !self.complete_pending_bank_assignment() {
            return false;
        }
        self.bank_panel.editor.cancel();
        self.bank_panel
            .select(self.bank_panel.selected, self.bank_panel.phrase);
        if let Some(caller) = self.bank_panel.caller.take() {
            self.shell = *caller;
            self.bank_panel.restore_picker_focus = true;
            return false;
        }
        true
    }
}
fn bank_field(
    ui: &mut ui::Ui,
    label: &str,
    id: &str,
    value: &mut String,
    limit: usize,
    changed: &mut bool,
) {
    let label = ui.label(label);
    let response = ui
        .add(
            ui::TextEdit::singleline(value)
                .id_salt(id)
                .char_limit(limit),
        )
        .labelled_by(label.id);
    *changed |= response.changed();
    scroll_focused(&response);
}
fn bank_button(ui: &mut ui::Ui, label: &str) -> ui::Response {
    let response = ui.button(label);
    scroll_focused(&response);
    response
}
fn bank_enabled(ui: &mut ui::Ui, enabled: bool, label: &str) -> ui::Response {
    let response = ui.add_enabled(enabled, ui::Button::new(label));
    scroll_focused(&response);
    response
}

impl DesktopShell {
    /// Metadata-only availability for4823b1's attention state. Playback keeps
    /// its own bounded decoding/validation and never runs on the UI thread.
    pub(in crate::desktop) fn team_bank_name_available(&self, name: &str) -> bool {
        self.bank_choices()
            .iter()
            .any(|choice| choice.eq_ignore_ascii_case(name))
    }
}
