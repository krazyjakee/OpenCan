//! Bank-owned domain operations on the existing one-job source service.
use super::*;
use crate::StringErr;
use std::io::Read;
use w2_assets::AssetPath;

impl SourceWorker {
    pub fn bank_audio_source(
        &mut self,
        root: PathBuf,
        original_roots: Vec<PathBuf>,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            job.checkpoint()?;
            let location=std::fs::canonicalize(&root).map_err(|e|e.to_string())?;
            for original in original_roots {
                if let Ok(original)=std::fs::canonicalize(original) && location.starts_with(original) {
                    return Err("Choose a user sound folder outside original game data. Supplied sounds can be retained as read-only bank references.".to_owned());
                }
            }
            let source=NativeDirectory::with_limits(&location,source_limits()).map_err(|e|e.to_string())?;
            job.checkpoint()?;
            Ok(Inspection::BankAudioSource { source:Arc::new(source),root:location })
        })
    }
    pub fn bank_sound_bytes(
        &mut self,
        source: Arc<NativeDirectory>,
        path: String,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            job.checkpoint()?;
            let checked = AssetPath::parse(&path).string_err()?;
            if !checked.as_str().to_ascii_lowercase().ends_with(".wav") {
                return Err("Choose a user PCM WAV file.".to_owned());
            }
            let mut stream = source
                .open_stream(
                    checked.as_str(),
                    crate::bank_library::MAX_SOUND_BYTES as u64,
                )
                .string_err()?;
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(stream.info().bytes as usize)
                .string_err()?;
            let mut chunk = [0; 64 * 1024];
            loop {
                job.checkpoint()?;
                let count = stream.read(&mut chunk).string_err()?;
                if count == 0 {
                    break;
                }
                bytes.extend_from_slice(&chunk[..count]);
            }
            job.checkpoint()?;
            crate::bank_library::validate_pcm_wav(&bytes)?;
            {
                // Reuse the supported decoder's initial-sample admission as
                // well as complete RIFF checks before accepting an edit.
                let retained: Arc<[u8]> = Arc::from(bytes.as_slice());
                let input = AudioInput::new(
                    std::io::Cursor::new(retained),
                    bytes.len() as u64,
                    AudioFormat::Wav,
                )
                .string_err()?;
                w2_platform::audio::validate_cue_input(AudioChannel::Speech, input).string_err()?;
            }
            job.checkpoint()?;
            Ok(Inspection::BankSoundBytes {
                path: checked.as_str().to_owned(),
                bytes,
            })
        })
    }
}
