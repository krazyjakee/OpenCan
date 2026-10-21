use super::*;
use crate::StringErr;
use std::io::Cursor;
use w2_platform::audio::{AudioFormat, AudioInput, validate_cue_input};

impl DesktopShell {
    pub(super) fn preview_candidate_bank_sound(&mut self) {
        let result = (|| {
            let source = self
                .bank_panel
                .user_source
                .clone()
                .ok_or("Inspect a user sound folder first.")?;
            let path = AssetPath::parse(&self.bank_panel.user_file)
                .string_err()?
                .as_str()
                .to_owned();
            let channel = self
                .bank_panel
                .selected
                .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                .and_then(|b| b.phrases().get(self.bank_panel.phrase))
                .map_or(AudioChannel::Speech, |p| match p.kind {
                    SoundKind::Speech => AudioChannel::Speech,
                    SoundKind::Effect => AudioChannel::Effects,
                });
            self.worker.bank_sound_bytes(source, path.clone())?;
            Ok::<_, String>((channel, path))
        })();
        match result {
            Ok((channel, path)) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.bank_panel.pending = Some(Operation::CandidatePreview { channel, path });
                self.remember_bank_operation();
                self.bank_panel.message =
                    "Validating the candidate WAV without changing the phrase…".to_owned();
            }
            Err(e) => self.bank_panel.message = e,
        }
    }
    pub(super) fn preview_bank_sound(&mut self) {
        if let Err(e) = self.bank_panel.commit_fields() {
            self.bank_panel.message = e;
            return;
        }
        let result = (|| {
            let bank = self
                .bank_panel
                .editor
                .library()
                .bank(self.bank_panel.selected.ok_or("Choose a bank first.")?)?;
            let phrase = bank
                .phrases()
                .get(self.bank_panel.phrase)
                .ok_or("Choose a phrase first.")?;
            let channel = match phrase.kind {
                SoundKind::Speech => AudioChannel::Speech,
                SoundKind::Effect => AudioChannel::Effects,
            };
            let default = (phrase.kind == SoundKind::Speech)
                .then(|| format!("Data/Wav/Speech/{}", phrase.filename));
            Ok::<_, String>((
                channel,
                bank.sound(phrase.kind, &phrase.filename)
                    .cloned()
                    .ok_or("The phrase has no sound.")?,
                default,
            ))
        })();
        match result {
            Ok((channel,Sound::User(bytes),_))=>{self.play_bank_bytes(channel,bytes);}
            Ok((channel,Sound::Original(path),default))=>{
                let path=path.as_str().to_owned();let default=default.filter(|p|p!=&path);
                let result=self.source.clone().ok_or_else(|| "Choose the original game-data folder first.".to_owned()).and_then(|s|self.worker.bank_sound_bytes(s,path.clone()));
                match result{Ok(())=>{self.worker.bind_owner(self.job_owner_stamp());self.bank_panel.pending=Some(Operation::Preview{channel,path,default,first_error:None});self.remember_bank_operation();},Err(e)=>self.bank_panel.message=e}
            }
            Ok((_,Sound::Missing,_))=>self.bank_panel.message="This phrase is removed from the user bank. Undo or replace it; saved bank/team assignments are unchanged.".to_owned(),
            Err(e)=>self.bank_panel.message=e,
        }
    }
    pub(super) fn play_bank_bytes(&mut self, channel: AudioChannel, bytes: Arc<[u8]>) -> bool {
        let result = crate::bank_library::validate_pcm_wav(&bytes).and_then(|_| {
            let input = AudioInput::new(
                Cursor::new(bytes.clone()),
                bytes.len() as u64,
                AudioFormat::Wav,
            )
            .string_err()?;
            let input = validate_cue_input(channel, input).string_err()?;
            self.audio.replace(channel, input).string_err()
        });
        match result {
            Ok(_) => {
                self.bank_panel.preview_playing = Some(channel);
                self.bank_panel.message =
                    "Edited sound preview playing with your applied audio settings.".to_owned();
                true
            }
            Err(e) => {
                self.bank_panel.message =
                    format!("{e} Prior valid playback and bank assignments retained.");
                false
            }
        }
    }
    pub(super) fn stop_bank_preview(&mut self) {
        let pending = matches!(
            self.bank_panel.pending,
            Some(Operation::Preview { .. } | Operation::CandidatePreview { .. })
        );
        if pending {
            self.worker.cancel();
            self.bank_panel.pending = None;
            self.bank_panel.frontend.operation_owner = None;
        }
        let channel = self.bank_panel.preview_playing.take();
        if let Some(channel) = channel {
            self.audio.stop(channel);
        }
        if pending || channel.is_some() {
            self.bank_panel.message = "Edited sound preview stopped.".to_owned();
        }
    }
}
