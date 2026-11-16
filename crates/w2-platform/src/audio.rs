//! Portable presentation audio: retained settings, bounded voices and an
//! injectable device boundary. No original event IDs or simulation rules.
//!
//! `audio` enables the Rodio host adapter. Requests prepare one owned stream
//! synchronously; there is no cue request queue or filesystem lookup. Explicit
//! device opening uses a cancellable worker that retains its stream ownership.
//! The caller supplies resolved readers and schedules preparation appropriately.
//! Music is streamed, never collected. Codec errors hidden by Rodio as normal
//! iterator EOF cannot all be distinguished from completion; no such guarantee
//! is made. Device callbacks publish only an atomic loss flag.

use crate::audio_settings::{AudioChannel, AudioSettings};
use std::fmt;
use std::io::{Read, Seek};

pub const MAX_INPUT_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_CUE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_EFFECT_VOICES: usize = 8;
pub const MAX_SPEECH_VOICES: usize = 4;
pub const MAX_ORIGINAL_VOICES: usize = 8;
pub const MAX_ACTIVE_VOICES: usize =
    1 + MAX_EFFECT_VOICES + MAX_SPEECH_VOICES + MAX_ORIGINAL_VOICES;
/// Mixer registrations include stopped queues awaiting device drainage.
pub const MAX_OUTSTANDING_SOURCES: usize = MAX_ACTIVE_VOICES + 1;
pub const MAX_CHANNELS: u16 = 8;
pub const MAX_SAMPLE_RATE: u32 = 192_000;
pub const MAX_MUSIC_SECONDS: u64 = 1800;
pub const MAX_CUE_SECONDS: u64 = 120;

pub trait AudioReader: Read + Seek + Send {}
impl<T: Read + Seek + Send> AudioReader for T {}

/// Validate a cue's initial decode on its retained reader before registration.
/// The returned input still streams; no device is opened or sample cache built.
pub fn validate_cue_input(
    channel: AudioChannel,
    input: AudioInput,
) -> Result<AudioInput, AudioError> {
    if channel == AudioChannel::Music || input.declared_bytes() > MAX_CUE_BYTES {
        return Err(AudioError::InputLimit);
    }
    host::validate_input(channel, input).map_err(AudioError::Backend)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFormat {
    Wav,
    Vorbis,
    Flac,
}

impl AudioFormat {
    /// The format named by a file extension (`.wav`, `.ogg` or `.flac`).
    pub fn from_path(path: &str) -> Option<Self> {
        let (_, extension) = path.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "wav" => Some(Self::Wav),
            "ogg" => Some(Self::Vorbis),
            "flac" => Some(Self::Flac),
            _ => None,
        }
    }
}

pub struct AudioInput {
    reader: Box<dyn AudioReader>,
    declared_bytes: u64,
    format: AudioFormat,
}

impl AudioInput {
    pub fn new(
        reader: impl AudioReader + 'static,
        declared_bytes: u64,
        format: AudioFormat,
    ) -> Result<Self, AudioError> {
        if declared_bytes == 0 || declared_bytes > MAX_INPUT_BYTES {
            return Err(AudioError::InputLimit);
        }
        Ok(Self {
            reader: Box::new(reader),
            declared_bytes,
            format,
        })
    }

    pub fn declared_bytes(&self) -> u64 {
        self.declared_bytes
    }
    pub fn format(&self) -> AudioFormat {
        self.format
    }
    pub fn into_parts(self) -> (Box<dyn AudioReader>, u64, AudioFormat) {
        (self.reader, self.declared_bytes, self.format)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendError {
    DeviceUnavailable,
    DeviceLost,
    InvalidStream,
    EmptyStream,
    InvalidChannels,
    InvalidSampleRate,
    DurationLimit,
    InputLengthMismatch,
    InputRead,
    InputBudget,
    ChangedFormat,
    NonFiniteSample,
    RequestLimit,
    UnsupportedPlayback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioError {
    InputLimit,
    VoiceLimit,
    DeviceUnavailable,
    Backend(BackendError),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputLimit => {
                f.write_str("Audio source exceeds the supported byte limit or is empty.")
            }
            Self::VoiceLimit => {
                f.write_str("Audio channel has reached its bounded voice capacity.")
            }
            Self::DeviceUnavailable => {
                f.write_str("Audio output is unavailable; retry the device explicitly.")
            }
            Self::Backend(error) => f.write_str(match error {
                BackendError::DeviceUnavailable => {
                    "Audio output is unavailable. Check your device and retry."
                }
                BackendError::DeviceLost => "Audio output was lost. Retry your device.",
                BackendError::InvalidStream => {
                    "Could not decode this file. Choose a supported PCM WAV, OGG Vorbis or FLAC file."
                }
                BackendError::EmptyStream => "This audio file contains no samples.",
                BackendError::InvalidChannels => "Audio must have between one and eight channels.",
                BackendError::InvalidSampleRate => {
                    "Audio must use a sample rate from 1 Hz through 192 kHz."
                }
                BackendError::DurationLimit => {
                    "This audio file exceeds the allowed playback duration."
                }
                BackendError::InputLengthMismatch => {
                    "The audio file length changed. Inspect your data folder again."
                }
                BackendError::InputRead => {
                    "The audio file could not be read or changed during playback."
                }
                BackendError::InputBudget => "This audio file exceeds the bounded decoding work.",
                BackendError::ChangedFormat => {
                    "The audio format changed during playback. Choose another file."
                }
                BackendError::NonFiniteSample => "This audio file contains invalid samples.",
                BackendError::RequestLimit => {
                    "Previous audio requests are still finishing. Wait before retrying."
                }
                BackendError::UnsupportedPlayback => {
                    "This original frequency or loop request is unsupported by the audio backend."
                }
            }),
        }
    }
}
impl std::error::Error for AudioError {}

pub trait AudioVoice {
    fn set_gain(&mut self, gain: f32);
    fn pause(&mut self);
    fn resume(&mut self);
    fn stop(&mut self);
    fn finished(&self) -> bool;
    fn failure(&self) -> Option<BackendError>;
    fn sample_rate(&self) -> Option<u32> {
        None
    }
    fn set_frequency(&mut self, _frequency: i32) -> Result<(), BackendError> {
        Err(BackendError::UnsupportedPlayback)
    }
}

pub trait AudioBackend {
    type Voice: AudioVoice;
    fn open(&mut self) -> Result<(), BackendError>;
    /// Legacy/custom backends may finish immediately. The normal Rodio
    /// backend overrides this with its nonblocking device-owner worker.
    /// True means pending; false means already open.
    fn begin_open(&mut self) -> Result<bool, BackendError> {
        self.open()?;
        Ok(false)
    }
    fn poll_open(&mut self) -> Option<Result<(), BackendError>> {
        None
    }
    fn close(&mut self);
    fn device_lost(&self) -> bool;
    /// Return a PAUSED voice only after metadata and first-sample validation.
    /// Errors must not disturb existing voices. The service owns activation.
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError>;
    fn prepare_looped(
        &mut self,
        _channel: AudioChannel,
        _input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        Err(BackendError::UnsupportedPlayback)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceStatus {
    Unavailable,
    Ready,
    Suspended,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioStatus {
    pub device: DeviceStatus,
    pub active_voices: [usize; 3],
    pub last_error: Option<AudioError>,
}

struct Active<V> {
    channel: AudioChannel,
    voice: V,
    gain_factor: f32,
    original_slot: Option<usize>,
    retain_finished: bool,
}

pub struct AudioService<B: AudioBackend> {
    backend: B,
    settings: AudioSettings,
    device: DeviceStatus,
    last_error: Option<AudioError>,
    voices: Vec<Active<B::Voice>>,
    opening: bool,
    pending_suspended: bool,
    cues_held: bool,
}

impl<B: AudioBackend> AudioService<B> {
    pub fn new(backend: B, settings: AudioSettings) -> Self {
        Self {
            backend,
            settings,
            device: DeviceStatus::Unavailable,
            last_error: None,
            voices: Vec::with_capacity(MAX_ACTIVE_VOICES),
            opening: false,
            pending_suspended: false,
            cues_held: false,
        }
    }

    pub fn settings(&self) -> AudioSettings {
        self.settings
    }

    pub fn apply_settings(&mut self, settings: AudioSettings) {
        self.settings = settings;
        for active in &mut self.voices {
            active
                .voice
                .set_gain(settings.channel(active.channel).gain() * active.gain_factor);
        }
    }

    pub fn status(&self) -> AudioStatus {
        let mut active_voices = [0; 3];
        for active in &self.voices {
            active_voices[active.channel.index()] += 1;
        }
        AudioStatus {
            device: self.device,
            active_voices,
            last_error: self.last_error,
        }
    }

    /// Drain completed/failed voices and observe loss on the caller's update.
    /// Settings survive output loss; neither this method nor resume reopens it.
    pub fn update(&mut self) -> AudioStatus {
        if self.opening
            && let Some(result) = self.backend.poll_open()
        {
            self.opening = false;
            match result {
                Ok(()) => {
                    self.device = if self.pending_suspended {
                        DeviceStatus::Suspended
                    } else {
                        DeviceStatus::Ready
                    };
                    self.last_error = None;
                }
                Err(error) => {
                    self.backend.close();
                    self.device = DeviceStatus::Unavailable;
                    self.last_error = Some(AudioError::Backend(error));
                }
            }
        }
        if matches!(self.device, DeviceStatus::Ready | DeviceStatus::Suspended)
            && self.backend.device_lost()
        {
            self.release_output();
            self.device = DeviceStatus::Lost;
            self.last_error = Some(AudioError::Backend(BackendError::DeviceLost));
        } else {
            self.voices.retain_mut(|active| {
                if let Some(error) = active.voice.failure() {
                    self.last_error = Some(AudioError::Backend(error));
                    active.voice.stop();
                    false
                } else {
                    active.retain_finished || !active.voice.finished()
                }
            });
        }
        self.status()
    }

    /// Explicit nonblocking request used by the normal desktop. Polling and
    /// settings/voice admission stay on this owner; no device object moves
    /// between threads. Repeated requests share the one in-flight attempt.
    pub fn begin_retry(&mut self) -> Result<bool, AudioError> {
        self.update();
        if matches!(self.device, DeviceStatus::Ready | DeviceStatus::Suspended) {
            return Ok(false);
        }
        if self.opening {
            return Ok(true);
        }
        match self.backend.begin_open() {
            Ok(pending) => {
                self.opening = pending;
                if !pending {
                    self.device = if self.pending_suspended {
                        DeviceStatus::Suspended
                    } else {
                        DeviceStatus::Ready
                    };
                    self.last_error = None;
                }
                Ok(pending)
            }
            Err(error) => {
                self.backend.close();
                self.device = DeviceStatus::Unavailable;
                let error = AudioError::Backend(error);
                self.last_error = Some(error);
                Err(error)
            }
        }
    }
    pub fn opening(&self) -> bool {
        self.opening
    }
    /// Explicit retry only. A healthy existing stream/paused session is retained.
    pub fn retry(&mut self) -> Result<(), AudioError> {
        self.update();
        if self.opening {
            return Err(AudioError::Backend(BackendError::RequestLimit));
        }
        if matches!(self.device, DeviceStatus::Ready | DeviceStatus::Suspended) {
            return Ok(());
        }
        match self.backend.open() {
            Ok(()) => {
                self.device = DeviceStatus::Ready;
                self.last_error = None;
                Ok(())
            }
            Err(error) => {
                self.backend.close();
                self.device = DeviceStatus::Unavailable;
                let error = AudioError::Backend(error);
                self.last_error = Some(error);
                Err(error)
            }
        }
    }

    /// One synchronous request, no queue. Capacity/bytes are checked before
    /// decoding. Music replacement uses at most one extra PAUSED preparation;
    /// the previous valid voice is stopped only after preparation succeeds.
    pub fn play(&mut self, channel: AudioChannel, input: AudioInput) -> Result<(), AudioError> {
        self.admit(channel, input, channel == AudioChannel::Music, false)
    }

    /// Replace this channel only after the new stream has prepared successfully.
    /// Used by single-cue previews; this is not original voice stealing/priority.
    pub fn replace(&mut self, channel: AudioChannel, input: AudioInput) -> Result<(), AudioError> {
        self.admit(channel, input, true, false)
    }

    /// A looping single-cue preview through the same bounded admission owner.
    /// Failed preparation preserves the previous voice; original per-handle
    /// allocation, frequency and priority semantics remain separate.
    pub fn replace_looped(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<(), AudioError> {
        self.admit(channel, input, true, true)
    }

    fn admit(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
        replace: bool,
        looping: bool,
    ) -> Result<(), AudioError> {
        self.update();
        let reject = if !matches!(self.device, DeviceStatus::Ready | DeviceStatus::Suspended) {
            Some(AudioError::DeviceUnavailable)
        } else if channel != AudioChannel::Music && input.declared_bytes > MAX_CUE_BYTES {
            Some(AudioError::InputLimit)
        } else {
            let count = self
                .voices
                .iter()
                .filter(|active| active.channel == channel && active.original_slot.is_none())
                .count();
            match channel {
                AudioChannel::Effects if !replace && count >= MAX_EFFECT_VOICES => {
                    Some(AudioError::VoiceLimit)
                }
                AudioChannel::Speech if !replace && count >= MAX_SPEECH_VOICES => {
                    Some(AudioError::VoiceLimit)
                }
                _ => None,
            }
        };
        if let Some(error) = reject {
            self.last_error = Some(error);
            return Err(error);
        }
        let prepared = if looping {
            self.backend.prepare_looped(channel, input)
        } else {
            self.backend.prepare(channel, input)
        };
        let mut voice = prepared.map_err(|error| {
            let error = AudioError::Backend(error);
            self.last_error = Some(error);
            error
        })?;
        // A device may fail during preparation. Recheck before replacing music.
        if self.backend.device_lost() {
            voice.stop();
            self.update();
            return Err(AudioError::Backend(BackendError::DeviceLost));
        }
        voice.set_gain(self.settings.channel(channel).gain());
        if replace {
            self.stop(channel);
        }
        if self.runs(channel) {
            voice.resume();
        }
        self.voices.push(Active {
            channel,
            voice,
            gain_factor: 1.0,
            original_slot: None,
            retain_finished: false,
        });
        self.last_error = None;
        Ok(())
    }

    pub(crate) fn require_output(&mut self) -> Result<(), AudioError> {
        self.update();
        if matches!(self.device, DeviceStatus::Ready | DeviceStatus::Suspended) {
            Ok(())
        } else {
            Err(AudioError::DeviceUnavailable)
        }
    }

    pub(crate) fn prepare_original(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
        looping: bool,
    ) -> Result<B::Voice, AudioError> {
        self.require_output()?;
        if channel == AudioChannel::Music || input.declared_bytes > MAX_CUE_BYTES {
            return Err(AudioError::InputLimit);
        }
        let result = if looping {
            self.backend.prepare_looped(channel, input)
        } else {
            self.backend.prepare(channel, input)
        };
        result.map_err(|error| {
            let error = AudioError::Backend(error);
            self.last_error = Some(error);
            error
        })
    }

    pub(crate) fn activate_original(
        &mut self,
        slot: usize,
        channel: AudioChannel,
        mut voice: B::Voice,
        gain_factor: f32,
        retain_finished: bool,
    ) -> Result<(), AudioError> {
        if self.backend.device_lost() {
            voice.stop();
            self.update();
            return Err(AudioError::Backend(BackendError::DeviceLost));
        }
        assert!(slot < MAX_ORIGINAL_VOICES);
        assert!(!self.original_present(slot));
        voice.set_gain(self.settings.channel(channel).gain() * gain_factor);
        if self.runs(channel) {
            voice.resume();
        }
        self.voices.push(Active {
            channel,
            voice,
            gain_factor,
            original_slot: Some(slot),
            retain_finished,
        });
        self.last_error = None;
        Ok(())
    }

    pub(crate) fn original_present(&self, slot: usize) -> bool {
        self.voices
            .iter()
            .any(|active| active.original_slot == Some(slot))
    }

    pub(crate) fn original_finished(&self, slot: usize) -> Option<bool> {
        self.voices
            .iter()
            .find(|active| active.original_slot == Some(slot))
            .map(|active| active.voice.finished())
    }

    pub(crate) fn set_original_gain(&mut self, slot: usize, gain: f32) {
        if let Some(active) = self
            .voices
            .iter_mut()
            .find(|active| active.original_slot == Some(slot))
        {
            active.gain_factor = gain;
            active
                .voice
                .set_gain(self.settings.channel(active.channel).gain() * gain);
        }
    }

    pub(crate) fn stop_original(&mut self, slot: usize) {
        self.voices.retain_mut(|active| {
            if active.original_slot == Some(slot) {
                active.voice.stop();
                false
            } else {
                true
            }
        });
    }

    pub fn stop(&mut self, channel: AudioChannel) {
        self.voices.retain_mut(|active| {
            if active.channel == channel {
                active.voice.stop();
                false
            } else {
                true
            }
        });
    }

    /// Suspend pauses current and newly prepared voices; resume uses the same
    /// healthy output and does not restart completed or lost streams.
    pub fn suspend(&mut self) {
        self.pending_suspended = true;
        self.update();
        if self.device == DeviceStatus::Ready {
            for active in &mut self.voices {
                active.voice.pause();
            }
            self.device = DeviceStatus::Suspended;
        }
    }

    pub fn resume(&mut self) {
        self.pending_suspended = false;
        self.update();
        if self.device == DeviceStatus::Suspended {
            self.device = DeviceStatus::Ready;
            for index in 0..self.voices.len() {
                if self.runs(self.voices[index].channel) {
                    self.voices[index].voice.resume();
                }
            }
        }
    }

    /// Pause Effects and Speech, current and newly prepared, while Music keeps
    /// playing. The original game's CD music never paused with the match.
    pub fn hold_cues(&mut self) {
        self.cues_held = true;
        for active in &mut self.voices {
            if active.channel != AudioChannel::Music {
                active.voice.pause();
            }
        }
    }

    pub fn release_cues(&mut self) {
        self.cues_held = false;
        if self.device == DeviceStatus::Ready {
            for active in &mut self.voices {
                if active.channel != AudioChannel::Music {
                    active.voice.resume();
                }
            }
        }
    }

    fn runs(&self, channel: AudioChannel) -> bool {
        self.device == DeviceStatus::Ready && !(self.cues_held && channel != AudioChannel::Music)
    }

    fn release_output(&mut self) {
        for active in &mut self.voices {
            active.voice.stop();
        }
        self.voices.clear();
        self.backend.close();
    }
}

impl<B: AudioBackend> Drop for AudioService<B> {
    fn drop(&mut self) {
        self.release_output();
    }
}

mod host;

pub use host::{MAX_IO_OPERATIONS, RodioBackend, RodioVoice, STREAM_BUFFER_BYTES};

#[cfg(test)]
mod tests;
