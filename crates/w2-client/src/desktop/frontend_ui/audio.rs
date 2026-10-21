//! Optional frontend cues share the filesystem lane, CRT stream and Effects service.
use super::*;
use crate::source::FrontendWaveformCue;
use w2_platform::audio::AudioInput;

struct Request {
    source: Arc<NativeDirectory>,
    root: Option<PathBuf>,
    revision: u64,
    view: View,
    cue: FrontendWaveformCue,
    id: u64,
    cancelled: bool,
    allow_navigation: bool,
    focus: Option<(ui::Context, ui::Id)>,
}

impl Request {
    fn restore_focus(&self, desktop: &DesktopShell) {
        // Loading a cue temporarily disables controls sharing the file lane.
        // Restore only the same page/source's relinquished focus; a newer
        // pointer, keyboard or semantic focus owner always wins.
        if self.matches(desktop)
            && self.view == desktop.shell.view()
            && let Some((ctx, id)) = &self.focus
            && ctx.memory(|memory| memory.focused().is_none())
        {
            ctx.memory_mut(|memory| memory.request_focus(*id));
        }
    }

    fn matches(&self, desktop: &DesktopShell) -> bool {
        !self.cancelled
            && self.root == desktop.selected_root
            && self.revision == desktop.discovery_revision
            && (self.allow_navigation || self.view == desktop.shell.view())
            && desktop
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &self.source))
    }
}

#[derive(Default)]
pub(super) struct Waveforms {
    sequence: u64,
    queued: Option<Request>,
    pending: Option<Request>,
}

impl DesktopShell {
    /// Record intent only. Terrain transactions retain the sole worker until
    /// all their stages finish. A newer cue replaces an undispatched cue.
    pub(in crate::desktop) fn request_frontend_waveform(&mut self, event: u32) {
        // Selection precedes the path/playback gate in41f99f. Even missing
        // audio data or an absent device cannot undo its one selected CRT draw.
        let random = self.frontend_random_snapshot();
        let selection = w2_content::frontend_waveform::random_waveform_variant(event, 1, random);
        let Some(cue) = FrontendWaveformCue::from_variant(event, selection.selection) else {
            return;
        };
        if !self.commit_frontend_random(random, selection.random) {
            self.audio_message =
                "Frontend cue lost its random-stream ownership; prior audio retained.".to_owned();
            return;
        }
        let Some(source) = self.source.clone() else {
            self.audio_message =
                "Frontend cue unavailable: choose an original data folder.".to_owned();
            return;
        };
        let Some(id) = self.menu_panel.waveforms.sequence.checked_add(1) else {
            self.audio_message = "Frontend audio request limit reached.".to_owned();
            return;
        };
        self.menu_panel.waveforms.sequence = id;
        self.menu_panel.waveforms.queued = Some(Request {
            source,
            cue,
            id,
            root: self.selected_root.clone(),
            revision: self.discovery_revision,
            view: self.shell.view(),
            cancelled: false,
            allow_navigation: false,
            focus: None,
        });
        // Only a previous audio load is cancelled, never a terrain/data job.
        if let Some(pending) = self.menu_panel.waveforms.pending.as_mut() {
            pending.cancelled = true;
            self.worker.cancel();
        }
    }

    /// Original async button sounds continue across the navigation they cause.
    /// Source/root/revision cancellation and the one audio worker stay intact;
    /// this does not relax view ownership for other frontend audio producers.
    pub(in crate::desktop) fn request_frontend_control_waveform(&mut self, event: u32) {
        let previous = self.menu_panel.waveforms.sequence;
        self.request_frontend_waveform(event);
        if self.menu_panel.waveforms.sequence != previous
            && let Some(request) = self.menu_panel.waveforms.queued.as_mut()
        {
            request.allow_navigation = true;
        }
    }

    pub(in crate::desktop) fn cancel_frontend_waveform(&mut self) {
        self.menu_panel.waveforms.queued = None;
        if let Some(pending) = self.menu_panel.waveforms.pending.as_mut() {
            pending.cancelled = true;
            self.worker.cancel();
        }
    }

    pub(super) fn maintain_frontend_waveforms(&mut self, ctx: &ui::Context) {
        if self
            .menu_panel
            .waveforms
            .queued
            .as_ref()
            .is_some_and(|request| !request.matches(self))
        {
            self.cancel_frontend_waveform();
        }
        if self
            .menu_panel
            .waveforms
            .pending
            .as_ref()
            .is_some_and(|request| !request.matches(self))
        {
            if let Some(request) = self.menu_panel.waveforms.pending.as_mut() {
                request.cancelled = true;
            }
            self.worker.cancel();
        }
        //A pointer-down cue must not acquire the file worker between press and
        //default release activation: that would disable Start/sample controls.
        //The intent/RNG is already recorded; load after the gesture completes.
        if self
            .menu_panel
            .waveforms
            .queued
            .as_ref()
            .is_some_and(|request| request.allow_navigation)
            && ctx.input(|input| {
                input.pointer.button_down(ui::PointerButton::Primary)
                    || input.pointer.button_released(ui::PointerButton::Primary)
            })
        {
            return;
        }
        if self.worker.busy()
            || self.menu_panel.waveforms.pending.is_some()
            || !self.terrain_frontend_audio_ready()
        {
            return;
        }
        let Some(mut request) = self.menu_panel.waveforms.queued.take() else {
            return;
        };
        request.focus = ctx
            .memory(|memory| memory.focused())
            .map(|id| (ctx.clone(), id));
        match self
            .worker
            .frontend_waveform(request.source.clone(), request.cue, request.id)
        {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.menu_panel.waveforms.pending = Some(request);
            }
            Err(error) => self.audio_message = format!("Frontend cue could not load: {error}"),
        }
    }

    /// Consume only this audio load's failure; Setup and terrain diagnostics
    /// must not be replaced by an optional presentation failure.
    pub(in crate::desktop) fn finish_frontend_waveform_poll(
        &mut self,
        result: &WorkerPoll,
    ) -> bool {
        if self.menu_panel.waveforms.pending.is_none() {
            return false;
        }
        let message = match result {
            WorkerPoll::Finished(Err(error)) => format!("Frontend cue could not load: {error}"),
            WorkerPoll::Cancelled => "Frontend cue loading cancelled.".to_owned(),
            _ => return false,
        };
        if let Some(pending) = self.menu_panel.waveforms.pending.take() {
            pending.restore_focus(self);
        }
        self.audio_message = message;
        true
    }

    pub(in crate::desktop) fn accept_frontend_waveform(
        &mut self,
        cue: FrontendWaveformCue,
        request: u64,
        input: AudioInput,
        _info: AssetInfo,
    ) {
        if self
            .menu_panel
            .waveforms
            .pending
            .as_ref()
            .is_none_or(|pending| pending.id != request || pending.cue != cue)
        {
            return;
        }
        let pending = self
            .menu_panel
            .waveforms
            .pending
            .take()
            .expect("matching frontend audio request");
        if !pending.matches(self) {
            return;
        }
        pending.restore_focus(self);
        // Existing Effects gain/mute and device policy apply. Replacement
        // prepares the new voice before retiring any previous playback.
        match self.audio.replace(AudioChannel::Effects, input) {
            Ok(()) => self.audio_message = format!("Playing frontend cue: {}", cue.path()),
            Err(error) => {
                self.audio_message =
                    format!("Frontend cue could not play: {error}. Previous playback retained.")
            }
        }
    }
}
