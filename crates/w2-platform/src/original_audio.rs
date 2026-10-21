//! Presentation-owned original eight-slot allocation and 32-handle lifecycle.
//! Receivers supply registered, resolved readers; this module owns no paths,
//! simulation state, RNG or event scheduling.

pub mod playlist;

use crate::audio::{AudioBackend, AudioError, AudioInput, AudioService, AudioVoice};
use crate::audio_settings::AudioChannel;
use crate::gain_plan::{self, GainVoiceWords};
use crate::sound_plan::SoundRequestWords;
use crate::voice_gain::{self, GainIndexError};
use crate::voice_plan::{
    self, ORIGINAL_VOICE_SLOTS as VOICE_SLOTS, SoundPlanError as PlanError, VoiceSlotWords,
};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceWords {
    pub present: bool,
    pub priority: i32,
    pub flags: u32,
    pub coefficient: i32,
    pub base_frequency: i32,
    pub handle: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalAudioError {
    Audio(AudioError),
    Numeric(PlanError),
    Gain(GainIndexError),
    UnregisteredSample,
    InvalidChannel,
    NoVoice,
    NoHandle,
    InvalidHandle(u32),
}
impl fmt::Display for OriginalAudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Audio(error) => error.fmt(f),
            Self::Numeric(error) => write!(f, "Unsupported original audio request: {error:?}"),
            Self::Gain(error) => write!(f, "Unsupported original gain index: {}", error.0),
            Self::UnregisteredSample => {
                f.write_str("Audio sample does not match its registered source.")
            }
            Self::InvalidChannel => f.write_str("Original cues require Effects or Speech."),
            Self::NoVoice => f.write_str("All original voices have higher priority."),
            Self::NoHandle => f.write_str("All original presentation handles are retained."),
            Self::InvalidHandle(handle) => {
                write!(f, "Presentation handle {handle} is not allocated.")
            }
        }
    }
}
impl std::error::Error for OriginalAudioError {}
impl From<AudioError> for OriginalAudioError {
    fn from(value: AudioError) -> Self {
        Self::Audio(value)
    }
}
impl From<PlanError> for OriginalAudioError {
    fn from(value: PlanError) -> Self {
        Self::Numeric(value)
    }
}
impl From<GainIndexError> for OriginalAudioError {
    fn from(value: GainIndexError) -> Self {
        Self::Gain(value)
    }
}

pub struct RegisteredCue {
    pub sample: u16,
    pub channel: AudioChannel,
    pub input: AudioInput,
}

pub struct OriginalAudio {
    voices: [VoiceWords; VOICE_SLOTS],
    stored_gain: i32,
    mappings: [Option<usize>; 32],
    allocated: [bool; 32],
    free: [u8; 32],
    free_count: usize,
}
impl Default for OriginalAudio {
    fn default() -> Self {
        Self {
            voices: [VoiceWords {
                priority: -1,
                ..VoiceWords::default()
            }; VOICE_SLOTS],
            stored_gain: 65536,
            mappings: [None; 32],
            allocated: [false; 32],
            free: core::array::from_fn(|i| i as u8),
            free_count: 32,
        }
    }
}
impl OriginalAudio {
    pub fn voices(&self) -> &[VoiceWords; VOICE_SLOTS] {
        &self.voices
    }
    pub fn stored_gain(&self) -> i32 {
        self.stored_gain
    }
    pub fn available_handles(&self) -> usize {
        self.free_count
    }

    /// Slot zero is a successful allocation. This entry preserves looping;
    /// callers of the one-shot wrapper pass sound_plan::sound_play_request.
    pub fn play<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        words: SoundRequestWords,
        cue: RegisteredCue,
    ) -> Result<usize, OriginalAudioError> {
        self.admit(audio, words, cue, false)
    }

    /// Original 43d830 checks free handle capacity before calling the allocator,
    /// then pops the constructor's ascending free array (first handle is 32).
    pub fn play_handle<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        words: SoundRequestWords,
        cue: RegisteredCue,
    ) -> Result<u32, OriginalAudioError> {
        if self.free_count == 0 {
            return Err(OriginalAudioError::NoHandle);
        }
        let slot = self.admit(audio, words, cue, true)?;
        self.free_count -= 1;
        let index = usize::from(self.free[self.free_count]);
        self.allocated[index] = true;
        self.mappings[index] = Some(slot);
        self.voices[slot].handle = Some(index as u8);
        Ok(index as u32 + 1)
    }

    fn admit<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        words: SoundRequestWords,
        cue: RegisteredCue,
        retain_finished: bool,
    ) -> Result<usize, OriginalAudioError> {
        self.update(audio);
        audio.require_output()?;
        let id = words.flags_and_id as u16;
        if !(1..500).contains(&id) || id != cue.sample {
            return Err(OriginalAudioError::UnregisteredSample);
        }
        if cue.channel == AudioChannel::Music {
            return Err(OriginalAudioError::InvalidChannel);
        }
        let allocation = voice_plan::allocate(
            self.voices.map(|voice| VoiceSlotWords {
                buffer_present: voice.present,
                priority: voice.priority,
                handle: voice.handle.map_or(-1, i32::from),
            }),
            words.word_2 as i32,
        )
        .ok_or(OriginalAudioError::NoVoice)?;
        let slot = allocation.slot;
        // Original selection stops/releases the stolen buffer BEFORE duplicate
        // preparation. A later decoder failure cannot resurrect it.
        if self.voices[slot].present {
            if let Some(handle) = self.voices[slot].handle {
                self.mappings[usize::from(handle)] = None;
            }
            audio.stop_original(slot);
            self.voices[slot].present = false;
        }
        let mut voice =
            audio.prepare_original(cue.channel, cue.input, words.flags_and_id & 0x10000 != 0)?;
        let configure = (|| {
            let rate = voice.sample_rate().ok_or(AudioError::Backend(
                crate::audio::BackendError::UnsupportedPlayback,
            ))?;
            let plan = voice_plan::parameters(words, rate as i32, self.stored_gain, 1)?;
            voice_gain::attenuation(plan.gain_table_index)?;
            voice
                .set_frequency(plan.frequency)
                .map_err(AudioError::Backend)?;
            Ok::<_, OriginalAudioError>(plan)
        })();
        let plan = match configure {
            Ok(plan) => plan,
            Err(error) => {
                voice.stop();
                return Err(error);
            }
        };
        audio.activate_original(
            slot,
            cue.channel,
            voice,
            voice_gain::linear_gain(voice_gain::attenuation(plan.gain_table_index)?),
            retain_finished,
        )?;
        self.voices[slot] = VoiceWords {
            present: true,
            priority: plan.priority,
            flags: plan.original.flags_and_id,
            coefficient: plan.gain_coefficient,
            base_frequency: plan.frequency_product,
            handle: None,
        };
        Ok(slot)
    }

    /// Completed handled buffers remain allocated until release or stealing,
    /// matching 43d550's +18 guard. Non-handled completed buffers are reclaimed.
    pub fn update<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        audio.update();
        for slot in 0..VOICE_SLOTS {
            if self.voices[slot].present && !audio.original_present(slot) {
                if let Some(handle) = self.voices[slot].handle {
                    self.mappings[usize::from(handle)] = None;
                }
                self.voices[slot].present = false;
                self.voices[slot].priority = -1;
                self.voices[slot].base_frequency = 0;
                self.voices[slot].coefficient = 0;
                self.voices[slot].handle = None;
            }
        }
    }

    pub fn finished<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        handle: u32,
    ) -> Result<bool, OriginalAudioError> {
        self.update(audio);
        let index = self.handle_index(handle)?;
        Ok(self.mappings[index].is_none_or(|slot| audio.original_finished(slot).unwrap_or(true)))
    }

    pub fn release<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        handle: u32,
    ) -> Result<(), OriginalAudioError> {
        let index = self.handle_index(handle)?;
        if let Some(slot) = self.mappings[index].take() {
            audio.stop_original(slot);
            let voice = &mut self.voices[slot];
            voice.present = false;
            voice.base_frequency = 0;
            voice.priority = -1;
            voice.handle = None;
        }
        self.allocated[index] = false;
        self.free[self.free_count] = index as u8;
        self.free_count += 1;
        Ok(())
    }

    fn handle_index(&self, handle: u32) -> Result<usize, OriginalAudioError> {
        let index = handle
            .checked_sub(1)
            .filter(|i| *i < 32)
            .ok_or(OriginalAudioError::InvalidHandle(handle))? as usize;
        if !self.allocated[index] {
            return Err(OriginalAudioError::InvalidHandle(handle));
        }
        Ok(index)
    }

    /// Update one existing handle's coefficient without changing master gain,
    /// frequency, another voice or the allocation/stealing policy. A stolen or
    /// finished handle remains allocated and has no buffer to update.
    pub fn set_handle_coefficient<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        handle: u32,
        coefficient: i32,
    ) -> Result<(), OriginalAudioError> {
        self.update(audio);
        let index = self.handle_index(handle)?;
        let Some(slot) = self.mappings[index] else {
            return Ok(());
        };
        let table_index = if self.voices[slot].flags & 0x20000 == 0 {
            gain_plan::coefficient_index(self.stored_gain, coefficient)
        } else {
            coefficient.wrapping_shl(6) >> 16
        };
        let gain = voice_gain::linear_gain(voice_gain::attenuation(table_index)?);
        self.voices[slot].coefficient = coefficient;
        audio.set_original_gain(slot, gain);
        Ok(())
    }

    pub fn set_gain<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        requested: i32,
    ) -> Result<(), OriginalAudioError> {
        self.update(audio);
        let plan = gain_plan::plan(
            self.stored_gain,
            requested,
            self.voices.map(|voice| GainVoiceWords {
                buffer_present: voice.present,
                flags: voice.flags,
                scale: voice.coefficient,
            }),
        );
        self.stored_gain = plan.stored_gain;
        for request in plan.requests.into_iter().flatten() {
            let gain = voice_gain::linear_gain(voice_gain::attenuation(request.table_index)?);
            audio.set_original_gain(request.slot, gain);
        }
        Ok(())
    }

    pub fn stop_all<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        for slot in 0..VOICE_SLOTS {
            audio.stop_original(slot);
        }
        *self = Self {
            stored_gain: self.stored_gain,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests;
