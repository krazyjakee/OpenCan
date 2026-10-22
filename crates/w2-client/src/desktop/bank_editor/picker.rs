use super::*;
use crate::StringErr;
use std::collections::BTreeSet;
use w2_platform::audio::{AudioFormat, AudioInput, MAX_CUE_BYTES, validate_cue_input};

pub(in crate::desktop) fn draw_picker(desktop: &mut DesktopShell, ui: &mut ui::Ui) {
    desktop.finish_bank_job_error();
    if !desktop.bank_panel.initialized && !desktop.worker.busy() {
        desktop.load_bank_library();
    }
    let choices = desktop.bank_choices();
    let label = ui.label("Available saved or original speech bank");
    let selected_label = desktop
        .bank_panel
        .editor
        .saved_library()
        .named(&desktop.bank_panel.picker_choice)
        .map(|b| b.name().to_owned())
        .unwrap_or_else(|| {
            if desktop.bank_panel.picker_choice.is_empty() {
                "Choose a bank".to_owned()
            } else {
                desktop.bank_panel.picker_choice.clone()
            }
        });
    let response = ui::ComboBox::from_id_salt("team-saved-speech-bank")
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            for choice in &choices {
                let label = desktop
                    .bank_panel
                    .editor
                    .saved_library()
                    .named(choice)
                    .map(|b| b.name().to_owned())
                    .unwrap_or_else(|| choice.clone());
                ui.selectable_value(&mut desktop.bank_panel.picker_choice, choice.clone(), label);
            }
        })
        .response
        .labelled_by(label.id);
    scroll_focused(&response);
    ui.horizontal_wrapped(|ui| {
        if bank_enabled(ui,!desktop.worker.busy()&&!desktop.bank_panel.picker_choice.is_empty(),"Assign available speech bank").clicked() {
            let name=desktop.bank_panel.picker_choice.clone();
            let validation=desktop.validate_bank_assignment(&name);
            desktop.bank_panel.message=match desktop.assign_team_bank_choice(&name,move |_|validation) {
                Ok(())=>"Saved/original bank assigned to the team. Keep/apply team edits, and save teams for restart.".to_owned(),Err(e)=>e,
            };
        }
        let open=bank_enabled(ui,!desktop.worker.busy(),"Open sound banks");
        if std::mem::take(&mut desktop.bank_panel.restore_picker_focus){open.request_focus();open.scroll_to_me(Some(ui::Align::Center));}
        if open.clicked() {
            let caller=desktop.shell.clone();
            let result=desktop.shell.back().and_then(|()|desktop.shell.open_editor(EditorKind::SoundBanks));
            match result {
                Ok(())=>{desktop.bank_panel.caller=Some(Box::new(caller));desktop.bank_panel.back_prompt=false;desktop.bank_panel.pending_assignment=None;if !desktop.bank_panel.initialized{desktop.load_bank_library();}}
                Err(e)=>{desktop.shell=caller;desktop.bank_panel.message=e.to_string();}
            }
        }
    });
    ui.label(&desktop.bank_panel.message);
}

impl DesktopShell {
    pub(in crate::desktop) fn bank_choices(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = self
            .bank_panel
            .editor
            .saved_library()
            .bank_choices()
            .into_iter()
            .collect();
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
                        names.insert("Default".to_owned());
                    } else if parts.len() == 5 && validate_bank_name(parts[3]).is_ok() {
                        names.insert(parts[3].to_owned());
                    }
                }
            }
        }
        names.into_iter().collect()
    }
    /// Validate persisted ownership plus one available, initially decodable
    /// speech sound. Individual absent phrases still diagnose/fallback at play;
    /// no cue IDs or complete-bank requirement are invented from WDB ordinals.
    pub(super) fn validate_bank_assignment(&self, name: &str) -> Result<(), String> {
        validate_bank_name(name)?;
        if let Some(bank) = self.bank_panel.editor.saved_library().named(name) {
            let mut last = "The saved bank has no available speech sounds.".to_owned();
            for phrase in bank
                .phrases()
                .iter()
                .filter(|p| p.kind == SoundKind::Speech)
            {
                if let Some(Sound::User(bytes)) = bank.sound(phrase.kind, &phrase.filename) {
                    let result = crate::bank_library::validate_pcm_wav(bytes).and_then(|_| {
                        let input = AudioInput::new(
                            std::io::Cursor::new(bytes.clone()),
                            bytes.len() as u64,
                            AudioFormat::Wav,
                        )
                        .string_err()?;
                        validate_cue_input(AudioChannel::Speech, input).string_err()
                    });
                    match result {
                        Ok(_) => return Ok(()),
                        Err(e) => last = e,
                    }
                }
            }
            if !bank.phrases().iter().any(|p| {
                p.kind == SoundKind::Speech
                    && matches!(bank.sound(p.kind, &p.filename), Some(Sound::Original(_)))
            }) {
                return Err(format!("{last} Prior team assignment retained."));
            }
            let source = self.source.as_ref().ok_or(
                "Choose the original data folder before assigning a bank with original references.",
            )?;
            let resolver = self
                .bank_panel
                .audio_resolver()
                .ok_or("Restore or save the sound bank library first.")?;
            for phrase in bank
                .phrases()
                .iter()
                .filter(|p| p.kind == SoundKind::Speech)
            {
                match resolver.resolve(source, AudioChannel::Speech, name, &phrase.filename) {
                    Ok(Some(_)) => return Ok(()),
                    Ok(None) => {}
                    Err(e) => last = e,
                }
            }
            return Err(format!("{last} Prior team assignment retained."));
        }
        if !self
            .bank_choices()
            .iter()
            .any(|s| s.eq_ignore_ascii_case(name))
        {
            return Err("This bank is not durably saved or available in original data. Prior assignment retained.".to_owned());
        }
        let source = self.source.as_ref().ok_or("Choose original data first.")?;
        let prefix = if name.eq_ignore_ascii_case("Default") {
            "Data/Wav/Speech/".to_owned()
        } else {
            format!("Data/Wav/Speech/{name}/")
        };
        let mut last = "The original bank has no available speech sounds.".to_owned();
        for info in source
            .files()
            .filter(|f| {
                f.path
                    .to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase())
                    && f.path.to_ascii_lowercase().ends_with(".wav")
                    && !f.path[prefix.len()..].contains('/')
            })
            .take(256)
        {
            let result = source
                .open_stream(&info.path, MAX_CUE_BYTES)
                .string_err()
                .and_then(|stream| {
                    let length = stream.info().bytes;
                    let input = AudioInput::new(stream, length, AudioFormat::Wav).string_err()?;
                    validate_cue_input(AudioChannel::Speech, input).string_err()
                });
            match result {
                Ok(_) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(format!("{last} Prior bank/team assignments retained."))
    }
    pub(super) fn assign_bank_and_return(&mut self) {
        let result = self
            .bank_panel
            .selected
            .ok_or_else(|| "Choose a saved user bank first.".to_owned())
            .and_then(|id| {
                let name = self
                    .bank_panel
                    .editor
                    .saved_library()
                    .bank(id)?
                    .assignment_name();
                Ok(name)
            });
        match result {
            Ok(name) => match self.validate_bank_assignment(&name) {
                Ok(()) => {
                    self.bank_panel.pending_assignment = Some(name);
                    self.back();
                }
                Err(e) => self.bank_panel.message = e,
            },
            Err(e) => self.bank_panel.message = e,
        }
    }
}
