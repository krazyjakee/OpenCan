//! Controller cues in the same normal audio scope, without a fabricated worm
//! or registry entity identity. Native handles never enter canonical gameplay.
use super::*;
use crate::StringErr;
use crate::hotseat_match::{
    EnvelopeAudioHost, EnvironmentLoop, synchronize_crowd_audio, synchronize_envelope_audio,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvironmentPlayback {
    pub tick: TickIndex,
    pub words: [u32; 5],
    pub path: AssetPath,
    pub handle: Option<u32>,
    pub voice_slot: Option<usize>,
}

#[derive(Clone)]
pub(super) struct EnvironmentAudioSnapshot {
    pub gain: i32,
    pub effects: Vec<[u32; 5]>,
    ///426e10's presentation crowd volume (zero stops both crowd loops).
    pub crowd: i32,
}

pub(super) fn registered_environment_filename(words: [u32; 5]) -> Option<&'static str> {
    match words {
        [0x10003, 10, 0x10000, _, 0] => Some("NukePart1.wav"),
        [0x10004, 10, 0x10000, _, 0] => Some("NukePart2.wav"),
        [0x3e, 8, 0x10000, 0x10000, 0] => Some("SuddenDeath.wav"),
        [0x53, 8, 0x10000, 0x10000, 0] => Some("CursorSelect.wav"),
        [0x54, 8, 0x10000, 0x10000, 0] => Some("WarningBeep.wav"),
        //443ea0 chat editor and 446f8b/447ba1/447f35 match menu: 0x20000
        //keeps these interface sounds out of master gain.
        [0x20050, 8, 0x10000, 0x10000, 0] => Some("KeyClick.wav"),
        [0x20051, 8, 0x10000, 0x10000, 0] => Some("KeyErase.wav"),
        [0x20053, 8, 0x10000, 0x10000, 0] => Some("CursorSelect.wav"),
        [0x20054, 8, 0x10000, 0x10000, 0] => Some("WarningBeep.wav"),
        [0x10001, 9, 0x10000, _, 0] => Some("CrowdPart1.wav"),
        [0x10002, 9, 0x10000, _, 0] => Some("CrowdPart2.wav"),
        _ => None,
    }
}

struct Host<'a, B: AudioBackend> {
    original: &'a mut OriginalAudio,
    handles: &'a mut [Option<u32>; 4],
    resolver: Option<&'a BankAudioResolver>,
    audio: &'a mut AudioService<B>,
    source: &'a NativeDirectory,
    tick: TickIndex,
    results: &'a mut Vec<Result<EnvironmentPlayback, String>>,
}

fn loop_index(which: EnvironmentLoop) -> usize {
    match which {
        EnvironmentLoop::First => 0,
        EnvironmentLoop::Second => 1,
        EnvironmentLoop::CrowdFirst => 2,
        EnvironmentLoop::CrowdSecond => 3,
    }
}

impl<B: AudioBackend> Host<'_, B> {
    fn play(&mut self, words: [u32; 5]) -> Result<EnvironmentPlayback, String> {
        let filename = registered_environment_filename(words)
            .ok_or("The committed environmental audio request is unsupported.")?;
        let path = AssetPath::parse(&format!("Data/Wav/Effects/{filename}")).string_err()?;
        let (path, input) = match self
            .resolver
            .map(|resolver| resolver.resolve(self.source, AudioChannel::Effects, "", filename))
            .transpose()?
            .flatten()
        {
            Some(resolved) => (
                resolved.path,
                validate_cue_input(AudioChannel::Effects, resolved.input).string_err()?,
            ),
            None => {
                let input = validated_input(self.source, &path, AudioChannel::Effects)?;
                (path, input)
            }
        };
        let cue = RegisteredCue {
            sample: words[0] as u16,
            channel: AudioChannel::Effects,
            input,
        };
        let request = SoundRequestWords {
            flags_and_id: words[0],
            word_2: words[1],
            word_3: words[2],
            word_4: words[3],
            word_5: words[4],
        };
        let (handle, voice_slot) = if words[0] & 0x10000 != 0 {
            (
                Some(
                    self.original
                        .play_handle(self.audio, request, cue)
                        .string_err()?,
                ),
                None,
            )
        } else {
            (
                None,
                Some(self.original.play(self.audio, request, cue).string_err()?),
            )
        };
        Ok(EnvironmentPlayback {
            tick: self.tick,
            words,
            path,
            handle,
            voice_slot,
        })
    }
}

impl<B: AudioBackend> EnvelopeAudioHost for Host<'_, B> {
    type Handle = u32;
    fn handle(&self, which: EnvironmentLoop) -> Option<u32> {
        self.handles[loop_index(which)]
    }
    fn set_handle(&mut self, which: EnvironmentLoop, handle: Option<u32>) {
        self.handles[loop_index(which)] = handle;
    }
    fn start_loop(
        &mut self,
        effect: u32,
        kind: u32,
        left: u32,
        right: u32,
        final_word: u32,
    ) -> Option<u32> {
        let result = self.play([effect, kind, left, right, final_word]);
        let handle = result.as_ref().ok().and_then(|result| result.handle);
        self.results.push(result);
        handle
    }
    fn set_gain(&mut self, handle: u32, gain: u32) {
        if let Err(error) = self
            .original
            .set_handle_coefficient(self.audio, handle, gain as i32)
        {
            self.results.push(Err(error.to_string()));
        }
    }
    fn stop_loop(&mut self, handle: u32) {
        if let Err(error) = self.original.release(self.audio, handle) {
            self.results.push(Err(error.to_string()));
        }
    }
}

impl CueAudio {
    pub(super) fn present_crowd<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        tick: TickIndex,
        gain: i32,
    ) -> Vec<Result<EnvironmentPlayback, String>> {
        let mut results = Vec::new();
        let mut host = Host {
            original: &mut self.original,
            handles: &mut self.environment_handles,
            resolver: self.bank_resolver.as_deref(),
            audio,
            source,
            tick,
            results: &mut results,
        };
        //Reuse the current four-slot owner: crowd2/3 and nuclear0/1.
        //Polling and committed snapshots therefore cannot start duplicate loops.
        synchronize_crowd_audio(gain, &mut host);
        results
    }

    pub(super) fn present_environment<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        tick: TickIndex,
        snapshot: &EnvironmentAudioSnapshot,
    ) -> Vec<Result<EnvironmentPlayback, String>> {
        let mut results = Vec::new();
        let mut host = Host {
            original: &mut self.original,
            handles: &mut self.environment_handles,
            resolver: self.bank_resolver.as_deref(),
            audio,
            source,
            tick,
            results: &mut results,
        };
        //Core water/envelope precedes derived settled-controller announcement.
        //Use the same order after commit, with no authoritative state mutation.
        synchronize_envelope_audio(snapshot.gain, &mut host);
        synchronize_crowd_audio(snapshot.crowd, &mut host);
        for words in &snapshot.effects {
            let result = host.play(*words);
            host.results.push(result);
        }
        results
    }
}
