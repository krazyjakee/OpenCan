//! Explicit source-bound playlist mapping and opaque load completion.
//! The runtime requests status observations; this module invents no cadence.
use super::*;
use crate::StringErr;
use std::sync::Arc;
use w2_platform::audio::{AudioError, BackendError, MAX_INPUT_BYTES};
use w2_platform::original_audio::playlist::{MAX_PLAYLIST_TRACKS, MusicLoadRequest, MusicPlaylist};

pub struct SourceMusicPlaylist {
    session: w2_app::SessionId,
    source: Arc<NativeDirectory>,
    playlist: MusicPlaylist,
    assets: Vec<(u32, AssetPath)>,
    frontend: bool,
    repeat: bool,
    may_restart: bool,
}
impl SourceMusicPlaylist {
    pub fn new(
        session: w2_app::SessionId,
        source: Arc<NativeDirectory>,
        open: u32,
        tracks: &[u32],
        index: i32,
        assets: Vec<(u32, AssetPath)>,
    ) -> Result<Self, String> {
        if assets.len() > MAX_PLAYLIST_TRACKS
            || assets.iter().enumerate().any(|(i, (word, path))| {
                assets[..i].iter().any(|(prior, _)| prior == word) || format(path).is_err()
            })
            || tracks
                .iter()
                .any(|word| !assets.iter().any(|(id, _)| word == id))
        {
            return Err(
                "Music needs distinct full track identities mapped to checked WAV/OGG files."
                    .to_owned(),
            );
        }
        let playlist = MusicPlaylist::new(open, tracks, index).string_err()?;
        Ok(Self {
            session,
            source,
            playlist,
            assets,
            frontend: false,
            repeat: true,
            may_restart: false,
        })
    }
    ///47e700 supplies one CD track and its actual repeat flag. The existing
    ///portable music-file mapping and backend completion replace CD transport.
    pub fn results(
        session: w2_app::SessionId,
        source: Arc<NativeDirectory>,
        track: u8,
        repeat: bool,
        path: AssetPath,
    ) -> Result<Self, String> {
        let mut owner = Self::new(
            session,
            source,
            1,
            &[u32::from(track)],
            0,
            vec![(u32::from(track), path)],
        )?;
        owner.frontend = true;
        owner.repeat = repeat;
        Ok(owner)
    }
    pub fn frontend_poll_requested(&self) -> bool {
        self.frontend && self.repeat && self.may_restart
    }
    pub fn belongs_to(&self, session: w2_app::SessionId, source: &Arc<NativeDirectory>) -> bool {
        self.session == session && Arc::ptr_eq(&self.source, source)
    }
    #[cfg(test)]
    pub fn playlist(&self) -> &MusicPlaylist {
        &self.playlist
    }
    pub fn begin_current(&mut self) -> Result<Option<MusicLoadRequest>, String> {
        self.playlist.begin_current().string_err()
    }
    /// The exact opaque request is checked before any file read. Failure consumes
    /// this request while retaining its already committed original playlist index.
    pub fn complete<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        request: MusicLoadRequest,
    ) -> Result<bool, String> {
        if self.playlist.pending() != Some(request) {
            return Ok(false);
        }
        let input = (|| {
            let path = self
                .assets
                .iter()
                .find(|(word, _)| *word == request.track_word())
                .map(|(_, path)| path)
                .ok_or("Music track has no checked asset mapping.")?;
            let format = format(path)?;
            let stream = self
                .source
                .open_stream(path.as_str(), MAX_INPUT_BYTES)
                .string_err()?;
            let bytes = stream.info().bytes;
            AudioInput::new(stream, bytes, format).string_err()
        })();
        let outcome = match input {
            Ok(input) => self
                .playlist
                .complete(audio, request, Ok(input))
                .string_err(),
            Err(error) => {
                let _ = self.playlist.complete(
                    audio,
                    request,
                    Err(AudioError::Backend(BackendError::InputRead)),
                );
                Err(error)
            }
        };
        //A missing or muted Results file must not cause one filesystem retry
        //per UI callback. Only successfully started repeating tracks can poll.
        self.may_restart = matches!(&outcome, Ok(true));
        outcome
    }
    pub fn start<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) -> Result<bool, String> {
        let Some(request) = self.begin_current()? else {
            return Ok(false);
        };
        self.complete(audio, request)
    }
    pub fn observe_status<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
    ) -> Result<bool, String> {
        if self.frontend && (!self.repeat || !self.may_restart) {
            return Ok(false);
        }
        let Some(request) = self.playlist.begin_next_from_audio(audio).string_err()? else {
            return Ok(false);
        };
        self.complete(audio, request)
    }
    pub fn stop<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        self.playlist.stop(audio);
    }
}
fn format(path: &AssetPath) -> Result<AudioFormat, String> {
    match path
        .as_str()
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("wav") => Ok(AudioFormat::Wav),
        Some("ogg") => Ok(AudioFormat::Vorbis),
        _ => Err("Music must reference a checked WAV or OGG file.".to_owned()),
    }
}
