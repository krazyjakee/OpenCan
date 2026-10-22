//! Common audio progress and explicit outgoing-owner removal for the desktop.
//! Parent owns lifecycle callpoints; this module infers no cue, bank, pause,
//! playlist scheduling or producer identity from UI/HUD/input state.

use super::*;
use crate::cue_audio::CueAudio;
use w2_platform::audio::DeviceStatus;
use w2_platform::original_audio::playlist::MusicPlaylist;

impl DesktopShell {
    /// Request the non-blocking device open without a user action, unless
    /// every channel is muted, output is ready or an open is in progress.
    /// `maintain_audio` performs it on the next frame; a failure keeps the
    /// existing message and Retry stays available for a lost device.
    pub(super) fn request_automatic_audio(&mut self) {
        let settings = self.audio.settings();
        if !self.audio_autostart
            || self.audio.opening()
            || self.audio.status().device == DeviceStatus::Ready
            || AudioChannel::ALL
                .iter()
                .all(|channel| settings.channel(*channel).muted())
        {
            return;
        }
        self.audio_retry_requested = true;
        self.audio_message = "Opening audio output…".to_owned();
    }

    /// Parent invokes once before both Match/Results and legacy hosted-session
    /// early returns, preserving the existing retry/update/repaint behavior.
    /// A lost device (a disconnected headset, a stream the system ended) is
    /// reopened without a user action, every few seconds until it returns.
    fn reopen_lost_audio(&mut self, ctx: &ui::Context) {
        const REOPEN_DELAY: Duration = Duration::from_secs(3);
        let device = self.audio.status().device;
        let lost = device == DeviceStatus::Lost
            || (self.audio_reopen_at.is_some() && device == DeviceStatus::Unavailable);
        if !lost {
            if !self.audio.opening() {
                self.audio_reopen_at = None;
            }
            return;
        }
        let now = std::time::Instant::now();
        let due = *self.audio_reopen_at.get_or_insert(now + REOPEN_DELAY);
        if now >= due && !self.audio.opening() {
            self.audio_reopen_at = Some(now + REOPEN_DELAY);
            self.request_automatic_audio();
        }
        ctx.request_repaint_after(due.saturating_duration_since(now).max(REOPEN_DELAY / 10));
    }

    pub(super) fn maintain_audio(&mut self, ctx: &ui::Context) {
        self.reopen_lost_audio(ctx);
        if std::mem::take(&mut self.audio_retry_requested) {
            self.audio_message = match self.audio.begin_retry() {
                Ok(true) => "Opening audio output…".to_owned(),
                Ok(false) => "Audio output ready.".to_owned(),
                Err(error) => error.to_string(),
            };
        }
        let opening = self.audio.opening();
        self.present_hotseat_audio();
        let status = self.audio.update();
        if opening && !self.audio.opening() {
            if status.device == DeviceStatus::Ready {
                // Every voice ended with the old device; restart the music.
                self.menu.audio.music_on = false;
                self.audio_reopened = true;
            }
            self.audio_message = status.last_error.map_or_else(
                || "Audio output ready.".to_owned(),
                |error| error.to_string(),
            );
        }
        if self.audio.opening() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if status.active_voices.iter().any(|count| *count > 0) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Release actual outgoing owners before dropping or successfully replacing
    /// their runtime. Failed preparation/rematch must retain these owners.
    /// The caller owns the session binding; this helper stores no duplicate
    /// scope and infers neither a cue producer nor pause/resume from navigation.
    /// Audio settings and device suspension remain on the existing service.
    pub fn release_audio_scope(
        &mut self,
        cues: &mut CueAudio,
        playlist: &mut Option<MusicPlaylist>,
    ) {
        cues.stop(&mut self.audio);
        *cues = CueAudio::default();
        if let Some(mut playlist) = playlist.take() {
            playlist.stop(&mut self.audio);
        }
    }
}
