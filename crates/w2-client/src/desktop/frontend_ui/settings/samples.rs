//! Captured207 Play/Repeat consumer. The original four-resource cycle and loop
//! toggle use the existing source cache and AudioService preview admission.
use super::*;

#[derive(Default)]
pub(super) struct Samples {
    pub(super) repeat: bool,
    next: usize,
    active: Option<(Arc<NativeDirectory>, bool)>,
    retry_focus: Option<(Arc<NativeDirectory>, ui::Id)>,
}

impl Samples {
    pub(super) fn looping(&self) -> bool {
        self.active.as_ref().is_some_and(|(_, looping)| *looping)
    }
}

impl DesktopShell {
    pub(in crate::desktop::frontend_ui) fn original_samples_ready(&self) -> bool {
        self.source
            .as_ref()
            .zip(self.menu_panel.source.as_ref())
            .is_some_and(|(source, accepted)| Arc::ptr_eq(source, accepted))
            && crate::frontend_menu::SAMPLE_IDS
                .iter()
                .all(|id| self.menu_panel.samples.contains_key(id))
    }

    pub(in crate::desktop::frontend_ui) fn stop_original_samples(&mut self) {
        if self.menu_panel.settings.samples.active.take().is_some() {
            self.audio.stop(AudioChannel::Effects);
            self.audio_message = "Frontend samples stopped.".to_owned();
        }
    }

    pub(in crate::desktop::frontend_ui) fn maintain_original_samples(&mut self) {
        if self
            .menu_panel
            .settings
            .samples
            .retry_focus
            .as_ref()
            .is_some_and(|(source, _)| {
                // Retry lives in the Audio levels extension; leaving it drops the handoff.
                self.shell.view() != View::Settings
                    || self.menu_panel.settings.tab != Tab::Levels
                    || !self
                        .source
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(source, current))
            })
        {
            self.menu_panel.settings.samples.retry_focus = None;
        }
        if self
            .menu_panel
            .settings
            .samples
            .active
            .as_ref()
            .is_some_and(|(source, _)| {
                self.shell.view() != View::Settings
                    || self.menu_panel.settings.tab != Tab::Audio
                    || !self
                        .source
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(source, current))
            })
        {
            self.stop_original_samples();
        }
        if self.menu_panel.settings.samples.active.is_some()
            && self.audio.status().active_voices[AudioChannel::Effects.index()] == 0
        {
            self.menu_panel.settings.samples.active = None;
        }
    }

    pub(in crate::desktop::frontend_ui) fn restore_sample_retry_focus(
        &mut self,
        ctx: &ui::Context,
        play_enabled: bool,
    ) -> bool {
        let Some((source, caller)) = &self.menu_panel.settings.samples.retry_focus else {
            return false;
        };
        let owns_source = self
            .source
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(source, current));
        let focus = ctx.memory(|memory| memory.focused());
        if !owns_source || focus.is_some_and(|focused| focused != *caller) {
            self.menu_panel.settings.samples.retry_focus = None;
            return false;
        }
        if self.audio_retry_requested {
            return false;
        }
        if matches!(
            self.audio.status().device,
            DeviceStatus::Unavailable | DeviceStatus::Lost
        ) {
            // A failed retry leaves the same conservative action in place.
            self.menu_panel.settings.samples.retry_focus = None;
            return false;
        }
        if !play_enabled {
            return false;
        }
        self.menu_panel.settings.samples.retry_focus = None;
        true
    }

    pub(in crate::desktop::frontend_ui) fn request_original_sample_retry(
        &mut self,
        caller: ui::Id,
    ) {
        if let Some(source) = self.source.clone() {
            self.menu_panel.settings.samples.retry_focus = Some((source, caller));
            self.audio_retry_requested = true;
        }
    }

    pub(in crate::desktop::frontend_ui) fn toggle_original_samples(&mut self) {
        if self.menu_panel.settings.samples.looping() {
            self.stop_original_samples();
            return;
        }
        if self.worker.busy() {
            return;
        }
        if !self.original_samples_ready() {
            self.audio_message = "Original frontend samples are missing or belong to another data root. Retry artwork import in Data and controls.".to_owned();
            return;
        }
        let Some(source) = self.source.clone() else {
            return;
        };
        let index = self.menu_panel.settings.samples.next;
        let id = crate::frontend_menu::SAMPLE_IDS[index];
        let Some(bytes) = self.menu_panel.samples.get(&id).cloned() else {
            self.audio_message =
                "Original frontend samples are missing. Retry artwork import in Data and controls."
                    .to_owned();
            return;
        };
        // Captured407f8a advances the four-resource cycle for a Play request,
        // including a failed playback. Stop/toggling Repeat never advances it.
        self.menu_panel.settings.samples.next =
            (index + 1) % crate::frontend_menu::SAMPLE_IDS.len();
        let input = w2_platform::audio::AudioInput::new(
            std::io::Cursor::new(bytes.clone()),
            bytes.len() as u64,
            w2_platform::audio::AudioFormat::Wav,
        );
        let looping = self.menu_panel.settings.samples.repeat;
        let result = input.and_then(|input| {
            if looping {
                self.audio.replace_looped(AudioChannel::Effects, input)
            } else {
                self.audio.replace(AudioChannel::Effects, input)
            }
        });
        match result {
            Ok(()) => {
                self.menu_panel.settings.samples.active = Some((source, looping));
                self.audio_message = if looping { "Playing frontend samples repeatedly. Use Stop samples or change Repeat to stop." }
                    else { "Playing frontend sample." }.to_owned();
            }
            Err(error) => {
                self.audio_message =
                    format!("Frontend sample could not play: {error}. Previous playback retained.")
            }
        }
    }
}
