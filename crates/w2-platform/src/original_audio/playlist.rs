//! Caller-scheduled playlist consumer for the original `42ab50` status gate.
//! Track words are opaque: their resolution is owned by the caller. No path,
//! timer, simulation state, device retry or scheduler is owned here.

use crate::audio::{AudioBackend, AudioError, AudioInput, AudioService, DeviceStatus};
use crate::audio_settings::AudioChannel;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_PLAYLIST_TRACKS: usize = 32;
pub const STOPPED_MODE: u32 = 0x20d;
static NEXT_PLAYLIST_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicModeStatus {
    pub result: u32,
    pub mode: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicPlaylistError {
    TooManyTracks(usize),
    InvalidIndex(i32),
    CallbackSerialExhausted,
    Audio(AudioError),
}

impl fmt::Display for MusicPlaylistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyTracks(count) => {
                write!(f, "Playlist has {count} tracks; at most 32 are supported.")
            }
            Self::InvalidIndex(index) => write!(
                f,
                "Original playlist index {index} is outside its track array."
            ),
            Self::CallbackSerialExhausted => f.write_str("Music callback serial is exhausted."),
            Self::Audio(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for MusicPlaylistError {}
impl From<AudioError> for MusicPlaylistError {
    fn from(value: AudioError) -> Self {
        Self::Audio(value)
    }
}

/// Single-use asynchronous load identity. Stop/replacement invalidate it;
/// repeated completion cannot replace a newer voice. Fields cannot be forged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicLoadRequest {
    playlist_id: u64,
    serial: u64,
    index: i32,
    track_word: u32,
}
impl MusicLoadRequest {
    pub fn index(self) -> i32 {
        self.index
    }
    pub fn track_word(self) -> u32 {
        self.track_word
    }
}

pub struct MusicPlaylist {
    playlist_id: u64,
    open_word: u32,
    tracks: Vec<u32>,
    index: i32,
    serial: Option<u64>,
    pending: Option<MusicLoadRequest>,
}

impl MusicPlaylist {
    /// Preserve the caller's complete open word and signed current index.
    /// An unsupported index is diagnosed when its track is requested, so a
    /// wrapping advance can still recover an initially unusual index.
    pub fn new(open_word: u32, tracks: &[u32], index: i32) -> Result<Self, MusicPlaylistError> {
        Self::check_tracks(tracks)?;
        let playlist_id = NEXT_PLAYLIST_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| MusicPlaylistError::CallbackSerialExhausted)?;
        Ok(Self {
            playlist_id,
            open_word,
            tracks: tracks.to_vec(),
            index,
            serial: Some(0),
            pending: None,
        })
    }

    pub fn open_word(&self) -> u32 {
        self.open_word
    }
    pub fn index(&self) -> i32 {
        self.index
    }
    pub fn tracks(&self) -> &[u32] {
        &self.tracks
    }
    pub fn pending(&self) -> Option<MusicLoadRequest> {
        self.pending
    }

    fn check_tracks(tracks: &[u32]) -> Result<(), MusicPlaylistError> {
        if tracks.len() > MAX_PLAYLIST_TRACKS {
            Err(MusicPlaylistError::TooManyTracks(tracks.len()))
        } else {
            Ok(())
        }
    }

    fn invalidate(&mut self) {
        self.pending = None;
        self.serial = self.serial.and_then(|serial| serial.checked_add(1));
    }

    fn request(&mut self) -> Result<MusicLoadRequest, MusicPlaylistError> {
        let track_word = usize::try_from(self.index)
            .ok()
            .and_then(|index| self.tracks.get(index))
            .copied()
            .ok_or(MusicPlaylistError::InvalidIndex(self.index))?;
        self.invalidate();
        let serial = self
            .serial
            .ok_or(MusicPlaylistError::CallbackSerialExhausted)?;
        let request = MusicLoadRequest {
            playlist_id: self.playlist_id,
            serial,
            index: self.index,
            track_word,
        };
        self.pending = Some(request);
        Ok(request)
    }

    pub fn begin_current(&mut self) -> Result<Option<MusicLoadRequest>, MusicPlaylistError> {
        if self.open_word == 0 || self.tracks.is_empty() || self.pending.is_some() {
            return Ok(None);
        }
        self.request().map(Some)
    }

    /// Query only when both full-word original gates pass. Successful stopped
    /// status advances with wrapping addition and signed remainder. Store the
    /// resulting index BEFORE looking up/resolving/playing the next track.
    /// Pending asynchronous loading suppresses duplicate status callbacks.
    pub fn begin_next(
        &mut self,
        query: impl FnOnce() -> MusicModeStatus,
    ) -> Result<Option<MusicLoadRequest>, MusicPlaylistError> {
        if self.open_word == 0 || self.tracks.is_empty() || self.pending.is_some() {
            return Ok(None);
        }
        let status = query();
        if status.result != 0 || status.mode != STOPPED_MODE {
            return Ok(None);
        }
        self.index = self.index.wrapping_add(1) % self.tracks.len() as i32;
        self.request().map(Some)
    }

    /// Adapt explicit portable output observation to the original stopped gate.
    /// Suspended/lost/unavailable output cannot masquerade as natural completion.
    /// This method does not choose when the caller should observe completion.
    pub fn begin_next_from_audio<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
    ) -> Result<Option<MusicLoadRequest>, MusicPlaylistError> {
        self.begin_next(|| {
            let status = audio.update();
            MusicModeStatus {
                result: u32::from(status.device != DeviceStatus::Ready),
                mode: if status.active_voices[AudioChannel::Music.index()] == 0 {
                    STOPPED_MODE
                } else {
                    0x20e
                },
            }
        })
    }

    /// Consume a load result once before submitting actual Music playback.
    /// Failed source/preparation/device requests retain the advanced index.
    /// `false` is a stale/cancelled result and never touches output or settings.
    pub fn complete<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        request: MusicLoadRequest,
        input: Result<AudioInput, AudioError>,
    ) -> Result<bool, MusicPlaylistError> {
        if self.pending != Some(request) {
            return Ok(false);
        }
        self.pending = None;
        audio.play(AudioChannel::Music, input?)?;
        Ok(true)
    }

    pub fn start_current<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        load: impl FnOnce(u32) -> Result<AudioInput, AudioError>,
    ) -> Result<bool, MusicPlaylistError> {
        let Some(request) = self.begin_current()? else {
            return Ok(false);
        };
        self.complete(audio, request, load(request.track_word))
    }

    pub fn update_and_play<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        load: impl FnOnce(u32) -> Result<AudioInput, AudioError>,
    ) -> Result<bool, MusicPlaylistError> {
        let Some(request) = self.begin_next_from_audio(audio)? else {
            return Ok(false);
        };
        self.complete(audio, request, load(request.track_word))
    }

    pub fn stop<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        self.invalidate();
        self.open_word = 0;
        audio.stop(AudioChannel::Music);
    }

    /// Validate bounds before replacing the retained list. Stop prior Music and
    /// cancel its loader; starting the new current track is a separate request.
    pub fn replace<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        open_word: u32,
        tracks: &[u32],
        index: i32,
    ) -> Result<(), MusicPlaylistError> {
        Self::check_tracks(tracks)?;
        self.invalidate();
        audio.stop(AudioChannel::Music);
        self.open_word = open_word;
        self.tracks = tracks.to_vec();
        self.index = index;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioFormat, BackendError};
    use crate::audio_settings::{AudioSettings, ChannelSettings};
    use crate::test_audio::{FakeBackend, State};
    use std::cell::RefCell;
    use std::io::Cursor;
    use std::rc::Rc;

    fn input(valid: bool) -> AudioInput {
        AudioInput::new(
            Cursor::new(if valid { *b"yes" } else { *b"bad" }),
            3,
            AudioFormat::Vorbis,
        )
        .unwrap()
    }
    fn service() -> (AudioService<FakeBackend>, Rc<RefCell<State>>) {
        let state = Rc::new(RefCell::new(State {
            only_channel: Some(AudioChannel::Music),
            ..State::default()
        }));
        (
            AudioService::new(FakeBackend(Rc::clone(&state)), AudioSettings::default()),
            state,
        )
    }
    fn stopped() -> MusicModeStatus {
        MusicModeStatus {
            result: 0,
            mode: STOPPED_MODE,
        }
    }

    #[test]
    fn only_full_success_and_stopped_mode_advance_and_closed_empty_skip_queries() {
        for (open, tracks) in [(0, vec![7]), (1, vec![])] {
            let mut playlist = MusicPlaylist::new(open, &tracks, 0).unwrap();
            assert_eq!(playlist.begin_next(|| panic!("gated query")), Ok(None));
        }
        for status in [
            MusicModeStatus {
                result: 1,
                mode: STOPPED_MODE,
            },
            MusicModeStatus {
                result: 0x10000,
                mode: STOPPED_MODE,
            },
            MusicModeStatus {
                result: 0,
                mode: 0x20e,
            },
            MusicModeStatus {
                result: 0,
                mode: 0x10000 | STOPPED_MODE,
            },
        ] {
            let mut playlist = MusicPlaylist::new(0x8000_0000, &[7, 9], 0).unwrap();
            assert_eq!(playlist.begin_next(|| status), Ok(None));
            assert_eq!(playlist.index(), 0);
        }
        let mut playlist = MusicPlaylist::new(0x10000, &[0x1234_0007, u32::MAX], 0).unwrap();
        let request = playlist.begin_next(stopped).unwrap().unwrap();
        assert_eq!((playlist.index(), request.track_word()), (1, u32::MAX));
        assert_eq!(playlist.begin_next(|| panic!("pending query")), Ok(None));
    }

    #[test]
    fn wrapping_signed_remainder_is_stored_before_bounds_diagnostic() {
        let mut playlist = MusicPlaylist::new(1, &[7, 9, 11], i32::MAX).unwrap();
        assert_eq!(
            playlist.begin_next(stopped),
            Err(MusicPlaylistError::InvalidIndex(-2))
        );
        assert_eq!(playlist.index(), -2);
        assert_eq!(
            playlist.begin_current(),
            Err(MusicPlaylistError::InvalidIndex(-2))
        );
        assert_eq!(
            playlist.begin_next(stopped),
            Err(MusicPlaylistError::InvalidIndex(-1))
        );
        assert_eq!(playlist.begin_next(stopped).unwrap().unwrap().index(), 0);
        let mut playlist = MusicPlaylist::new(1, &[7, 9], 1).unwrap();
        assert_eq!(
            playlist.begin_next(stopped).unwrap().unwrap().track_word(),
            7
        );
        assert!(matches!(
            MusicPlaylist::new(1, &[0; 33], 0),
            Err(MusicPlaylistError::TooManyTracks(33))
        ));
    }

    #[test]
    fn advanced_index_survives_source_decode_and_unavailable_output_failures() {
        let (mut audio, state) = service();
        let mut playlist = MusicPlaylist::new(1, &[5, 0x8000_0009], 0).unwrap();
        let request = playlist.begin_next(stopped).unwrap().unwrap();
        assert_eq!((playlist.index(), request.track_word()), (1, 0x8000_0009));
        assert_eq!(
            playlist.complete(&mut audio, request, Err(AudioError::InputLimit)),
            Err(MusicPlaylistError::Audio(AudioError::InputLimit))
        );
        assert_eq!(playlist.index(), 1);
        let request = playlist.begin_current().unwrap().unwrap();
        assert_eq!(
            playlist.complete(&mut audio, request, Ok(input(true))),
            Err(MusicPlaylistError::Audio(AudioError::DeviceUnavailable))
        );
        assert_eq!(state.borrow().open_calls, 0);
        audio.retry().unwrap();
        let request = playlist.begin_current().unwrap().unwrap();
        assert_eq!(
            playlist.complete(&mut audio, request, Ok(input(false))),
            Err(MusicPlaylistError::Audio(AudioError::Backend(
                BackendError::InvalidStream
            )))
        );
        assert_eq!(playlist.index(), 1);
        assert_eq!(state.borrow().open_calls, 1);
        assert_eq!(
            playlist.complete(&mut audio, request, Ok(input(true))),
            Ok(false)
        );
    }

    #[test]
    fn stop_replacement_and_repeated_completion_cannot_play_stale_loads() {
        let (mut audio, state) = service();
        audio.retry().unwrap();
        let mut playlist = MusicPlaylist::new(1, &[7], 0).unwrap();
        let old = playlist.begin_current().unwrap().unwrap();
        playlist.stop(&mut audio);
        assert_eq!(
            playlist.complete(&mut audio, old, Ok(input(true))),
            Ok(false)
        );
        assert_eq!(playlist.begin_next(|| panic!("stopped query")), Ok(None));
        playlist
            .replace(&mut audio, u32::MAX, &[0x1000_0009], 0)
            .unwrap();
        let older = playlist.begin_current().unwrap().unwrap();
        playlist.replace(&mut audio, 1, &[11], 0).unwrap();
        let latest = playlist.begin_current().unwrap().unwrap();
        assert_eq!(
            playlist.complete(&mut audio, older, Ok(input(true))),
            Ok(false)
        );
        assert_eq!(
            playlist.complete(&mut audio, latest, Ok(input(true))),
            Ok(true)
        );
        assert_eq!(
            playlist.complete(&mut audio, latest, Ok(input(true))),
            Ok(false)
        );
        assert_eq!(state.borrow().preparations, 1);
        let mut another = MusicPlaylist::new(1, &[11], 0).unwrap();
        let another_request = another.begin_current().unwrap().unwrap();
        assert_eq!(
            another.complete(&mut audio, latest, Ok(input(true))),
            Ok(false)
        );
        assert_eq!(another.pending(), Some(another_request));
        assert_eq!(
            playlist.replace(&mut audio, 1, &[0; 33], 0),
            Err(MusicPlaylistError::TooManyTracks(33))
        );
        assert!(!state.borrow().voices[0].borrow().stopped);
        playlist.stop(&mut audio);
        assert!(state.borrow().voices[0].borrow().stopped);
    }

    #[test]
    fn explicit_completion_streams_next_track_with_retained_gain_and_no_device_retry() {
        let (mut audio, state) = service();
        audio.retry().unwrap();
        let settings = AudioSettings::default()
            .with_channel(AudioChannel::Music, ChannelSettings::new(37, true).unwrap());
        audio.apply_settings(settings);
        let mut playlist = MusicPlaylist::new(0x8000_0000, &[0x1234_0071, 0xffff_0082], 0).unwrap();
        assert_eq!(
            playlist.start_current(&mut audio, |track| {
                assert_eq!(track, 0x1234_0071);
                Ok(input(true))
            }),
            Ok(true)
        );
        assert_eq!(state.borrow().voices[0].borrow().gain, 0.0);
        assert_eq!(
            playlist.update_and_play(&mut audio, |_| panic!("playing")),
            Ok(false)
        );
        audio.suspend();
        state.borrow().voices[0].borrow_mut().finished = true;
        assert_eq!(
            playlist.update_and_play(&mut audio, |_| panic!("suspended")),
            Ok(false)
        );
        audio.resume();
        assert_eq!(
            playlist.update_and_play(&mut audio, |track| {
                assert_eq!(track, 0xffff_0082);
                Ok(input(true))
            }),
            Ok(true)
        );
        assert_eq!(playlist.index(), 1);
        assert_eq!(audio.settings(), settings);
        assert_eq!(state.borrow().voices[1].borrow().gain, 0.0);
        state.borrow_mut().lost = true;
        assert_eq!(
            playlist.update_and_play(&mut audio, |_| panic!("lost")),
            Ok(false)
        );
        assert_eq!(state.borrow().open_calls, 1);
        assert_eq!(audio.settings(), settings);
    }

    #[test]
    fn callback_serial_exhaustion_cancels_without_reusing_an_identity() {
        let (mut audio, _) = service();
        let mut playlist = MusicPlaylist::new(1, &[7], 0).unwrap();
        let old = playlist.begin_current().unwrap().unwrap();
        playlist.serial = Some(u64::MAX);
        playlist.stop(&mut audio);
        assert_eq!(
            playlist.complete(&mut audio, old, Ok(input(true))),
            Ok(false)
        );
        playlist.replace(&mut audio, 1, &[7], 0).unwrap();
        assert_eq!(
            playlist.begin_current(),
            Err(MusicPlaylistError::CallbackSerialExhausted)
        );
    }

    #[test]
    fn unrelated_cue_rejection_cannot_suppress_healthy_music_completion() {
        let (mut audio, state) = service();
        audio.retry().unwrap();
        let settings = AudioSettings::default().with_channel(
            AudioChannel::Music,
            ChannelSettings::new(43, false).unwrap(),
        );
        audio.apply_settings(settings);
        let mut playlist = MusicPlaylist::new(1, &[7, 9], 0).unwrap();
        assert_eq!(
            playlist.start_current(&mut audio, |_| Ok(input(true))),
            Ok(true)
        );
        state.borrow().voices[0].borrow_mut().finished = true;
        let oversized = AudioInput::new(
            Cursor::new([1]),
            crate::audio::MAX_CUE_BYTES + 1,
            AudioFormat::Wav,
        )
        .unwrap();
        assert_eq!(
            audio.play(AudioChannel::Effects, oversized),
            Err(AudioError::InputLimit)
        );
        assert_eq!(audio.status().last_error, Some(AudioError::InputLimit));
        assert_eq!(state.borrow().preparations, 1);
        assert_eq!(
            playlist.update_and_play(&mut audio, |track| {
                assert_eq!(track, 9);
                Ok(input(true))
            }),
            Ok(true)
        );
        assert_eq!(playlist.index(), 1);
        assert_eq!(audio.settings(), settings);
        assert_eq!(state.borrow().voices[1].borrow().gain, 0.43);
        assert_eq!(state.borrow().open_calls, 1);
    }
}
