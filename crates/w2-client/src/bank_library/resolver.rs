//! Immutable host audio override. Never accesses commands, physics, ticks or RNG.
use super::{BankLibrary, Sound, SoundKind, validate_filename};
use crate::StringErr;
use std::io::Cursor;
use w2_assets::{AssetPath, native::NativeDirectory};
use w2_platform::audio::{AudioFormat, AudioInput, MAX_CUE_BYTES, validate_cue_input};
use w2_platform::audio_settings::AudioChannel;

#[derive(Clone, Debug)]
pub struct BankAudioResolver {
    pub(crate) library: BankLibrary,
}
pub struct ResolvedBankAudio {
    pub input: AudioInput,
    pub path: AssetPath,
}
impl BankAudioResolver {
    pub fn new(library: BankLibrary) -> Result<Self, String> {
        // Constructor is a host admission boundary even outside UI adoption.
        library.to_bytes()?;
        for bank in library.banks() {
            for ((kind, _), sound) in &bank.sounds {
                if let Sound::User(bytes) = sound {
                    let channel = match kind {
                        SoundKind::Speech => AudioChannel::Speech,
                        SoundKind::Effect => AudioChannel::Effects,
                    };
                    let input = AudioInput::new(
                        Cursor::new(bytes.clone()),
                        bytes.len() as u64,
                        AudioFormat::Wav,
                    )
                    .string_err()?;
                    validate_cue_input(channel, input).string_err()?;
                }
            }
        }
        Ok(Self { library })
    }
    pub fn resolve(
        &self,
        source: &NativeDirectory,
        channel: AudioChannel,
        bank: &str,
        filename: &str,
    ) -> Result<Option<ResolvedBankAudio>, String> {
        let Some(bank) = self.library.named(bank) else {
            return Ok(None);
        };
        validate_filename(filename)?;
        let kind = match channel {
            AudioChannel::Speech => SoundKind::Speech,
            AudioChannel::Effects => SoundKind::Effect,
            AudioChannel::Music => return Ok(None),
        };
        let Some(sound) = bank.sound(kind, filename) else {
            // No effects override means the existing original effect. A selected
            // owned speech bank lacking the phrase remains assigned but reports it.
            return if kind == SoundKind::Effect {
                Ok(None)
            } else {
                Err(format!(
                    "Saved bank {} has no phrase {filename}.",
                    bank.name()
                ))
            };
        };
        let logical = match kind {
            SoundKind::Speech => format!("Data/Wav/Speech/{}/{filename}", bank.assignment_name()),
            SoundKind::Effect => format!("Data/Wav/Effects/{filename}"),
        };
        let (input, path) = match sound {
            Sound::Missing => {
                return Err(format!(
                    "The selected bank {} has removed {filename}; assignment retained.",
                    bank.name()
                ));
            }
            Sound::User(bytes) => {
                super::validate_pcm_wav(bytes)?;
                (
                    AudioInput::new(
                        Cursor::new(bytes.clone()),
                        bytes.len() as u64,
                        AudioFormat::Wav,
                    )
                    .string_err()?,
                    AssetPath::parse(&logical).string_err()?,
                )
            }
            Sound::Original(path) => {
                let stream = source
                    .open_stream(path.as_str(), MAX_CUE_BYTES)
                    .string_err()?;
                let length = stream.info().bytes;
                (
                    AudioInput::new(stream, length, AudioFormat::Wav).string_err()?,
                    path.clone(),
                )
            }
        };
        let input = validate_cue_input(channel, input).string_err()?;
        Ok(Some(ResolvedBankAudio { input, path }))
    }
}
