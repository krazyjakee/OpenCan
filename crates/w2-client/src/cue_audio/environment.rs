//! Controller cues in the same normal audio scope, without a fabricated worm
//! or registry entity identity. Native handles never enter canonical gameplay.
use super::*;
use crate::StringErr;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvironmentLoop {
    First,
    Second,
    ///426e10's victory/replay crowd loops (+460/+464), priority9.
    CrowdFirst,
    CrowdSecond,
}

impl EnvironmentLoop {
    const fn effect(self) -> u32 {
        match self {
            Self::First => 0x10003,
            Self::Second => 0x10004,
            Self::CrowdFirst => 0x10001,
            Self::CrowdSecond => 0x10002,
        }
    }

    const fn slot(self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
            Self::CrowdFirst => 2,
            Self::CrowdSecond => 3,
        }
    }
}

struct Host<'a, B: AudioBackend> {
    original: &'a mut OriginalAudio,
    handles: &'a mut [Option<u32>; 4],
    resolver: Option<&'a BankAudioResolver>,
    byte_cache: &'a mut CueByteCache,
    audio: &'a mut AudioService<B>,
    source: &'a NativeDirectory,
    tick: TickIndex,
    results: &'a mut Vec<Result<EnvironmentPlayback, String>>,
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
                let input =
                    self.byte_cache
                        .validated_input(self.source, &path, AudioChannel::Effects)?;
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

    fn synchronize_envelope(&mut self, gain: i32) {
        self.synchronize_loops([EnvironmentLoop::First, EnvironmentLoop::Second], 10, gain);
    }

    ///426e10: a nonzero crowd volume starts each missing loop at priority9 or
    ///updates its gain through45bfa0; zero stops both handles and clears them.
    fn synchronize_crowd(&mut self, volume: i32) {
        self.synchronize_loops(
            [EnvironmentLoop::CrowdFirst, EnvironmentLoop::CrowdSecond],
            9,
            volume,
        );
    }

    fn synchronize_loops(&mut self, loops: [EnvironmentLoop; 2], kind: u32, gain: i32) {
        for which in loops {
            let slot = which.slot();
            let handle = self.handles[slot];
            if gain != 0 {
                if let Some(handle) = handle {
                    if let Err(error) = self
                        .original
                        .set_handle_coefficient(self.audio, handle, gain)
                    {
                        self.results.push(Err(error.to_string()));
                    }
                } else {
                    let result = self.play([which.effect(), kind, 0x10000, gain as u32, 0]);
                    self.handles[slot] = result.as_ref().ok().and_then(|result| result.handle);
                    self.results.push(result);
                }
            } else {
                if let Some(handle) = handle
                    && let Err(error) = self.original.release(self.audio, handle)
                {
                    self.results.push(Err(error.to_string()));
                }
                self.handles[slot] = None;
            }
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
            byte_cache: &mut self.byte_cache,
            audio,
            source,
            tick,
            results: &mut results,
        };
        //Reuse the current four-slot owner: crowd2/3 and nuclear0/1.
        //Polling and committed snapshots therefore cannot start duplicate loops.
        host.synchronize_crowd(gain);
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
            byte_cache: &mut self.byte_cache,
            audio,
            source,
            tick,
            results: &mut results,
        };
        //Core water/envelope precedes derived settled-controller announcement.
        //Use the same order after commit, with no authoritative state mutation.
        host.synchronize_envelope(snapshot.gain);
        host.synchronize_crowd(snapshot.crowd);
        for words in &snapshot.effects {
            let result = host.play(*words);
            host.results.push(result);
        }
        results
    }
}
