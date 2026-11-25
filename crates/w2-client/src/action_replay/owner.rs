mod preparation;
use super::{CompletedAction, Playback};
use crate::cue_audio::producer::MovementAudioCommit;
use crate::desktop::hotseat::{HotseatAction, HotseatHud, HotseatResult, HotseatRuntime};
use crate::desktop::{InputCommand, InputContext};
use crate::hotseat_match::{NormalHotseatRuntime, PreparedHotseatStart};
use preparation::{PlaybackSlot, ReplayPreparation};
use std::sync::Arc;
use std::time::{Duration, Instant};
use w2_app::SessionId;
use w2_ui as ui;

#[derive(Clone)]
pub(crate) struct ReplayClip {
    pub(crate) range: CompletedAction,
    log: Arc<w2_replay::ReplayLog>,
    encoded_override: Option<Arc<[u8]>>,
    anchor: Option<(
        Arc<crate::hotseat_match::ActionReplayAnchor>,
        std::sync::Weak<w2_replay::ReplayLog>,
    )>,
}
impl ReplayClip {
    pub(crate) fn from_encoded(
        range: CompletedAction,
        log: Arc<w2_replay::ReplayLog>,
        bytes: Arc<[u8]>,
    ) -> Self {
        Self {
            range,
            log,
            encoded_override: Some(bytes),
            anchor: None,
        }
    }
    pub(crate) fn encode_bytes(&self) -> Result<Vec<u8>, String> {
        self.log
            .encode(w2_replay::Limits::default())
            .map_err(|error| format!("Could not encode action replay: {error}"))
    }
    pub(crate) fn capture(
        range: CompletedAction,
        runtime: &NormalHotseatRuntime,
    ) -> Result<Self, String> {
        if range.start >= range.end
            || range.end - range.start > super::MAX_ACTION_TICKS
            || range.end > super::MAX_PREPARATION_TICKS
        {
            return Err("The completed action is outside the bounded replay window.".into());
        }
        let anchored = runtime
            .action_replay_anchor
            .as_ref()
            .is_some_and(|anchor| anchor.tick() == range.start);
        let log = Arc::new(runtime.capture_action_clip_log(range.start, anchored)?);
        if log
            .snapshots()
            .last()
            .is_none_or(|snapshot| snapshot.tick != range.end)
        {
            return Err("The completed action is outside the bounded replay window.".into());
        }
        //The exact human ingress anchor, else the latest turn start at or
        //before this action: playback replays only the recorded remainder.
        let anchor = runtime
            .action_replay_anchor
            .as_ref()
            .filter(|anchor| anchor.tick() == range.start)
            .or_else(|| {
                runtime
                    .turn_replay_anchor
                    .as_ref()
                    .filter(|anchor| anchor.tick() <= range.start)
            })
            .map(|anchor| (Arc::clone(anchor), Arc::downgrade(&log)));
        Ok(Self {
            range,
            log,
            anchor,
            encoded_override: None,
        })
    }
    fn prepare(
        &self,
        origin: &Arc<PreparedHotseatStart>,
        prepare: impl FnOnce(PreparedHotseatStart) -> Result<NormalHotseatRuntime, String>,
    ) -> Result<Playback, String> {
        if let Some(bytes) = &self.encoded_override {
            return Playback::from_runtime_bytes(prepare((**origin).clone())?, bytes);
        }
        let log = &self.log;
        if let Some((anchor, identity)) = &self.anchor
            && identity
                .upgrade()
                .is_some_and(|original| Arc::ptr_eq(log, &original))
        {
            // An immutable clip from this exact live state is trusted. A new
            // decoded/replaced/mutated log can never reuse its opaque anchor.
            return Playback::from_trusted_anchor(anchor.restore()?, (**log).clone());
        }
        Playback::from_runtime_log(prepare((**origin).clone())?, (**log).clone())
    }
}

pub(crate) fn capture_origin(
    start: &PreparedHotseatStart,
) -> Result<Arc<PreparedHotseatStart>, String> {
    if start.resources.action_replay_retained_bytes()? > super::MAX_PREPARED_BYTES {
        return Err("Action replay preparation exceeds the 64 MiB resource-copy limit.".into());
    }
    Ok(Arc::new(start.clone()))
}

/// Original replay reload1/4 gates gameplay at normal/quarter rate. Replay
/// cues play at their own rate, so no device rate or live clock is changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplaySpeed {
    #[default]
    Normal,
    Quarter,
}
impl ReplaySpeed {
    fn tick_millis(self) -> u64 {
        match self {
            Self::Normal => 20,
            Self::Quarter => 80,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayCommand {
    View,
    Request,
    Cancel,
    SetPaused(bool),
    SetSpeed(ReplaySpeed),
    FastForward,
    SetFastForward(bool),
    FocusRestored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayStatus {
    pub available: bool,
    pub manual_available: bool,
    pub manual_pending: bool,
    pub viewing: bool,
    pub preparing: bool,
    pub paused: bool,
    pub speed: ReplaySpeed,
    pub fast_forwarding: bool,
    pub tick: u64,
    pub total: u64,
    pub message: String,
    pub restore_focus: bool,
}

struct Viewing {
    clip: ReplayClip,
    playback: PlaybackSlot,
    preparation: Option<ReplayPreparation>,
    range: CompletedAction,
    preparing: bool,
    paused: bool,
    speed: ReplaySpeed,
    fast_forward: bool,
    held_fast_forward: bool,
    last_sample: Instant,
    debt: Duration,
}

/// The actual desktop factory installs this owner around its normal runtime.
/// Only the isolated playback receives replay commands and advances ticks.
pub(crate) struct ActionReplayRuntime {
    pub(super) live: NormalHotseatRuntime,
    origin: Result<Arc<PreparedHotseatStart>, String>,
    viewing: Option<Viewing>,
    message: String,
    focused: bool,
    restore_focus: bool,
    retired_preparation: Option<ReplayPreparation>,
    #[cfg(test)]
    pub(in crate::action_replay) deterministic_preparation: bool,
}
impl ActionReplayRuntime {
    pub(crate) fn new(mut live: NormalHotseatRuntime) -> Self {
        live.presentation_replay_owned = true;
        let origin = live.action_replay_origin.take().unwrap_or_else(|| {
            Err("This runtime has no immutable initial replay preparation.".into())
        });
        Self {
            live,
            origin,
            viewing: None,
            message: String::new(),
            focused: true,
            restore_focus: false,
            retired_preparation: None,
            #[cfg(test)]
            deterministic_preparation: false,
        }
    }
    #[cfg(test)]
    pub(crate) fn live_core(&self) -> &crate::hotseat_match::MatchCore {
        self.live.core()
    }
    #[cfg(test)]
    pub(crate) fn live_fault(&self) -> Option<&str> {
        self.live.fault()
    }
    #[cfg(test)]
    pub(crate) fn inject_live_fault(&mut self, error: &str) {
        self.live.inject_fault(error);
    }
    fn status(&self) -> ReplayStatus {
        let view = self.viewing.as_ref();
        let source_error = self
            .origin
            .as_ref()
            .err()
            .cloned()
            .or_else(|| self.live.action_history.error.clone())
            .unwrap_or_default();
        ReplayStatus {
            available: !self
                .retired_preparation
                .as_ref()
                .is_some_and(|job| !job.finished())
                && self.origin.is_ok()
                && self.live.action_history.clip.is_some()
                && self.live.can_leave_for_action_replay(),
            manual_available: view.is_none()
                && self.origin.is_ok()
                && self
                    .live
                    .action_history
                    .manual_available(self.live.core().movement().next_tick().0 as u32),
            manual_pending: self.live.action_history.manual_requested,
            viewing: view.is_some(),
            preparing: view.is_some_and(|view| view.preparing),
            paused: view.is_some_and(|view| view.paused),
            speed: view.map_or(ReplaySpeed::Normal, |view| view.speed),
            fast_forwarding: view.is_some_and(|view| view.fast_forward || view.held_fast_forward),
            tick: view.map_or(0, |view| {
                let tick = if view.playback.ready() {
                    view.playback.tick()
                } else {
                    view.preparation
                        .as_ref()
                        .map_or(0, ReplayPreparation::progress)
                };
                tick.saturating_sub(view.range.start)
            }),
            total: view.map_or(0, |view| view.range.end - view.range.start),
            message: if !source_error.is_empty() {
                source_error
            } else {
                self.message.clone()
            },
            restore_focus: self.restore_focus,
        }
    }
    fn command(&mut self, command: ReplayCommand) -> Result<(), String> {
        match command {
            ReplayCommand::View => self.open_replay(false),
            ReplayCommand::Request => {
                if self.viewing.is_some() {
                    return Err("Action replay is already open.".into());
                }
                let counter = self.live.core().movement().next_tick().0 as u32;
                self.live.action_history.request_manual(counter)?;
                self.message = "Replay requested for this action's settled boundary.".into();
                Ok(())
            }
            ReplayCommand::Cancel => self.finish("Returned to live match.".into()),
            ReplayCommand::SetPaused(paused) => {
                self.sample_view_presentation();
                let view = self.viewing.as_mut().ok_or("Action replay is not open.")?;
                view.paused = paused;
                view.debt = Duration::ZERO;
                Ok(())
            }
            ReplayCommand::SetSpeed(speed) => {
                self.sample_view_presentation();
                let view = self.viewing.as_mut().ok_or("Action replay is not open.")?;
                view.speed = speed;
                view.debt = Duration::ZERO;
                Ok(())
            }
            ReplayCommand::FastForward => {
                self.viewing
                    .as_mut()
                    .ok_or("Action replay is not open.")?
                    .fast_forward = true;
                Ok(())
            }
            ReplayCommand::SetFastForward(held) => {
                let view = self.viewing.as_mut().ok_or("Action replay is not open.")?;
                view.held_fast_forward = held && self.focused;
                Ok(())
            }
            ReplayCommand::FocusRestored => {
                self.restore_focus = false;
                Ok(())
            }
        }
    }
    pub(crate) fn export_replay_bytes(&self) -> Result<Vec<u8>, String> {
        let clip = self
            .viewing
            .as_ref()
            .map(|view| &view.clip)
            .or(self.live.action_history.clip.as_ref())
            .ok_or("No completed action replay is available to save.")?;
        clip.encode_bytes()
    }
    pub(crate) fn load_replay_bytes(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if self.viewing.is_some() {
            return Err("Close the active replay before loading another replay.".into());
        }
        if let Some(error) = self.live.fault() {
            return Err(format!("The match stopped with an error: {error}"));
        }
        if !self.live.can_leave_for_action_replay() {
            return Err(
                "Finish the live shot and release gameplay controls before loading a replay."
                    .into(),
            );
        }
        if self
            .retired_preparation
            .as_ref()
            .is_some_and(|job| !job.finished())
        {
            return Err(
                "Previous replay preparation is finishing cancellation; retry shortly.".into(),
            );
        }
        if let Err(error) = &self.origin {
            return Err(error.clone());
        }
        let expected_header = self.live.core().replay_header()?;
        let log = Playback::decode_log(&bytes, expected_header)?;
        let final_tick = log
            .snapshots()
            .last()
            .ok_or("Replay has no final snapshot.")?
            .tick;
        if final_tick == 0 {
            return Err("Replay has no recorded ticks to play.".into());
        }
        let start = log
            .snapshots()
            .first()
            .map(|snapshot| snapshot.tick)
            .filter(|&first| first < final_tick)
            .unwrap_or_else(|| final_tick.saturating_sub(super::MAX_ACTION_TICKS));
        let range = CompletedAction {
            start,
            end: final_tick,
        };
        let clip = ReplayClip::from_encoded(range, Arc::new(log), Arc::from(bytes));
        self.start_viewing(clip, "Saved action replay · live match frozen".into())
    }
    fn open_replay(&mut self, original_boundary: bool) -> Result<(), String> {
        if self.viewing.is_some() {
            return Err("Action replay is already open.".into());
        }
        if let Some(error) = self.live.fault() {
            return Err(format!("The match stopped with an error: {error}"));
        }
        if original_boundary {
            if !self.live.can_leave_at_action_replay_boundary() {
                return Err("The original action boundary is no longer available.".into());
            }
        } else if !self.live.can_leave_for_action_replay() {
            return Err(
                "Finish the live shot and release gameplay controls before opening action replay."
                    .into(),
            );
        }
        if self
            .retired_preparation
            .as_ref()
            .is_some_and(|job| !job.finished())
        {
            return Err(
                "Previous replay preparation is finishing cancellation; retry shortly.".into(),
            );
        }
        if let Err(error) = &self.origin {
            return Err(error.clone());
        }
        let clip = self
            .live
            .action_history
            .clip
            .clone()
            .ok_or("No completed action is recorded yet.")?;
        let message = self.live.action_history.last_completed_metrics.map_or_else(
            || "Action replay · live match frozen".into(),
            |metrics| {
                format!(
                    "Action replay · {} damage · {} kills · live match frozen",
                    metrics.damage, metrics.kills
                )
            },
        );
        self.start_viewing(clip, message)
    }
    fn start_viewing(&mut self, clip: ReplayClip, message: String) -> Result<(), String> {
        self.retired_preparation = None;
        let origin = self.origin.as_ref().map_err(Clone::clone)?;
        let range = clip.range;
        #[cfg(test)]
        let inline = self.deterministic_preparation;
        #[cfg(not(test))]
        let inline = false;
        let prepare = self.live.action_replay_preparer();
        let (mut playback, preparation) = if inline {
            (PlaybackSlot(Some(clip.prepare(origin, prepare)?)), None)
        } else {
            (
                PlaybackSlot(None),
                Some(ReplayPreparation::spawn(
                    Arc::clone(origin),
                    clip.clone(),
                    prepare,
                )?),
            )
        };
        //The single live host retains9dd8/312c and the sampled remainder;
        //the origin-reconstructed playback mirrors only that presentation.
        self.live.begin_action_replay_presentation()?;
        if playback.ready() {
            playback
                .runtime
                .mirror_action_replay_presentation(self.live.action_replay_presentation());
            playback.runtime.copy_view_preferences(&self.live);
            playback.runtime.adopt_action_replay_audio(&self.live);
        }
        self.live.action_history.take_automatic_request();
        self.viewing = Some(Viewing {
            clip,
            playback,
            preparation,
            range,
            preparing: true,
            paused: false,
            speed: ReplaySpeed::Normal,
            fast_forward: false,
            held_fast_forward: false,
            last_sample: Instant::now(),
            debt: Duration::ZERO,
        });
        self.live.discard_action_replay_audio();
        self.live.reset_action_replay_clock();
        self.message = message;
        Ok(())
    }
    fn admit_automatic(&mut self) {
        if self.viewing.is_none()
            && self.live.action_history.take_automatic_request()
            && let Err(error) = self.open_replay(true)
        {
            //Original request consumption is one-shot. A bounded capture or
            //entry failure keeps the normal match with an explicit diagnostic.
            self.message = format!("Action replay could not start: {error}");
        }
    }
    fn finish(&mut self, message: String) -> Result<(), String> {
        if self.viewing.is_some() {
            self.sample_view_presentation();
        }
        self.finish_sampled(message)
    }

    ///Shared return transaction after the existing host sample, allowing the
    ///same boundary to be exercised with an explicit zero elapsed interval.
    fn finish_sampled(&mut self, mut message: String) -> Result<(), String> {
        if self.viewing.is_some() {
            //One existing accepted Cancel abandons stale gestures on return;
            //it never synthesizes ReleaseFire or advances the frozen core.
            //Keep input suppression if a future admission change invalidates
            //the reserved return capacity, rather than resuming stale input.
            if let Err(error) = self.live.finish_action_replay(self.focused) {
                if self.live.fault().is_none() {
                    if let Some(view) = &mut self.viewing {
                        view.paused = true;
                        view.preparing = false;
                    }
                    self.message = format!("Replay is stopped safely: {error}");
                    return Err(error);
                }
                //A live match that stopped with an error admits nothing,
                //including this Cancel. Holding the replay open would loop
                //on "Preparing replay…"; close it so the live owner shows
                //its own error, and keep no further input.
                self.live.abandon_action_replay();
                message = format!("{message} The match stopped with an error: {error}");
            }
            //The same live presentation already owns every host visit. Never
            //overwrite its pending tokens/remainder with a playback snapshot.
            if let Some(job) = self
                .viewing
                .as_mut()
                .and_then(|view| view.preparation.take())
            {
                job.cancel();
                self.retired_preparation = Some(job);
            }
            self.viewing = None;
            self.restore_focus = true;
        }
        self.message = message;
        Ok(())
    }

    ///Pause/speed/focus/return boundaries use the existing viewing sample,
    ///preserving presentation remainder while deliberately discarding only
    ///the published66 ordinary-work debt.
    fn sample_view_presentation(&mut self) {
        let Some(view) = &mut self.viewing else {
            return;
        };
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(view.last_sample);
        view.last_sample = now;
        if self.focused {
            self.live.advance_action_replay_host(elapsed);
            if view.playback.ready() {
                view.playback
                    .runtime
                    .mirror_action_replay_presentation(self.live.action_replay_presentation());
            }
        }
    }
    fn pump_view(&mut self, elapsed: Duration) -> Result<(), String> {
        let Some(view) = &mut self.viewing else {
            return Ok(());
        };
        if !self.focused {
            return Ok(());
        }
        //This same sampled host interval also owns the entry fade while origin
        //preparation works independently. Zero-time preparation/FastForward
        //cannot manufacture host tokens, regardless of its ordinary work budget.
        self.live.advance_action_replay_host(elapsed);
        if let Some(job) = &view.preparation {
            let Some(result) = job.poll() else {
                return Ok(());
            };
            //The job has delivered its only result; never poll its closed
            //channel again (that read as "stopped unexpectedly" every frame).
            if let Some(job) = view.preparation.take() {
                self.retired_preparation = Some(job);
            }
            let mut playback = result?;
            playback.runtime.copy_view_preferences(&self.live);
            playback.runtime.adopt_action_replay_audio(&self.live);
            self.live.action_replay_preparation_complete();
            playback
                .runtime
                .mirror_action_replay_presentation(self.live.action_replay_presentation());
            view.playback = PlaybackSlot(Some(playback));
            view.preparing = false;
            view.debt = Duration::ZERO;
            return Ok(());
        }
        view.playback
            .runtime
            .mirror_action_replay_presentation(self.live.action_replay_presentation());
        //The clip start is restored only at full black. Advancing behind the
        //fade-out played the first ~30 ticks unseen, so hold it until then.
        if view.paused || !view.preparing && self.live.action_replay_entry_waiting() {
            view.debt = Duration::ZERO;
            return Ok(());
        }
        let (budget, until) = if view.preparing {
            (super::MAX_TICKS_PER_PUMP, view.range.start)
        } else if view.fast_forward || view.held_fast_forward {
            (super::MAX_TICKS_PER_PUMP, view.range.end)
        } else {
            view.debt = view
                .debt
                .saturating_add(elapsed)
                .min(Duration::from_millis(1_280));
            let tick_millis = view.speed.tick_millis();
            let ticks = (view.debt.as_millis() / u128::from(tick_millis))
                .min(u128::from(super::MAX_TICKS_PER_PUMP)) as u32;
            if ticks == 0 && view.playback.tick() < view.range.end {
                return Ok(());
            }
            (ticks.max(1), view.range.end)
        };
        #[cfg(test)]
        let wall_budget = if self.deterministic_preparation {
            Duration::MAX
        } else {
            Duration::from_millis(3)
        };
        #[cfg(not(test))]
        let wall_budget = Duration::from_millis(3);
        let advanced = view.playback.pump_timed(budget, until, wall_budget)?;
        //Seeking to the clip start and fast-forward are silent; normal and
        //quarter-speed playback keep every committed cue.
        if view.preparing || view.fast_forward || view.held_fast_forward {
            view.playback.runtime.discard_action_replay_audio();
        }
        //Viewed423 changes root118; only live20ms host tokens ramp root114.
        self.live
            .adopt_replay_crowd_target(view.playback.runtime.replay_crowd_target());
        if !view.preparing && !view.fast_forward && !view.held_fast_forward {
            view.debt = view.debt.saturating_sub(Duration::from_millis(
                u64::from(advanced) * view.speed.tick_millis(),
            ));
        }
        if let Some(report) = view.playback.report() {
            if let Some(divergence) = &report.divergence {
                return Err(format!(
                    "Action replay differs at tick {} ({:?}).",
                    divergence.tick, divergence.field
                ));
            }
            return self.finish("Action replay finished; returned to live match.".into());
        }
        if view.preparing && view.playback.tick() >= view.range.start {
            view.preparing = false;
            view.debt = Duration::ZERO;
            self.live.action_replay_preparation_complete();
            view.playback
                .runtime
                .mirror_action_replay_presentation(self.live.action_replay_presentation());
        }
        Ok(())
    }
}

impl HotseatRuntime for ActionReplayRuntime {
    #[cfg(test)]
    fn observe_test_state(
        &self,
    ) -> Result<
        (
            crate::hotseat_match::CanonicalProjection,
            Vec<crate::hotseat_match::AcceptedMatchCommand>,
        ),
        String,
    > {
        // Observe the same retained live owner through the installed replay
        // wrapper. No admission, sampling, replay seek or command is performed.
        self.live.observe_test_state()
    }
    #[cfg(test)]
    fn advance_test_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        self.admit_automatic();
        if self.viewing.is_some() {
            return Ok(0);
        }
        let completed = self.live.advance_ticks(ticks)?;
        self.admit_automatic();
        Ok(completed)
    }
    fn activated(&mut self, session: SessionId) {
        self.live.activated(session);
    }
    //While viewing, only the playback's cues are heard; the desktop gives
    //each side a fresh cue owner as the replay opens and closes.
    fn drain_audio(&mut self, present: &mut dyn FnMut(&MovementAudioCommit)) {
        match &mut self.viewing {
            None => self.live.drain_audio(present),
            Some(view) if view.playback.ready() => view.playback.runtime.drain_audio(present),
            Some(_) => {}
        }
    }
    fn drain_descriptions(
        &mut self,
        present: &mut dyn FnMut(&crate::cue_audio::producer::MatchDescriptionCommit),
    ) {
        self.live.drain_descriptions(present);
    }
    fn crowd_gain(&self) -> Option<(w2_sim::TickIndex, i32)> {
        self.live.crowd_gain()
    }
    //The match menu's cursor cues reach the live owner through this; the
    //trait's default dropped them in every live match.
    fn presentation_effect(&mut self, words: [u32; 5]) {
        if self.viewing.is_none() {
            HotseatRuntime::presentation_effect(&mut self.live, words);
        }
    }

    fn set_frontend_demo_limit(&mut self, seconds: u16) {
        self.live.set_frontend_demo_limit(seconds);
    }
    fn frontend_demo_expired(&self) -> bool {
        self.live.frontend_demo_expired()
    }

    fn audio_paused(&self) -> Option<bool> {
        match &self.viewing {
            Some(view) => Some(view.paused || !self.focused),
            None => self.live.audio_paused(),
        }
    }
    fn configure_music(&mut self, playlist: crate::cue_audio::music::SourceMusicPlaylist) {
        HotseatRuntime::configure_music(&mut self.live, playlist);
    }
    // The live owner keeps the original playlist and its turn-start polls;
    // a viewed replay advances no live turn and therefore requests none.
    fn take_music(&mut self) -> Option<crate::cue_audio::music::SourceMusicPlaylist> {
        HotseatRuntime::take_music(&mut self.live)
    }
    fn music_status_requested(&mut self) -> bool {
        HotseatRuntime::music_status_requested(&mut self.live)
    }
    fn presentation_focus(&mut self, focused: bool) {
        //The desktop reports focus every frame. Only a change is a playback
        //boundary; sampling and clearing the debt on every report kept the
        //viewed clip from ever accumulating one tick.
        if self.viewing.is_some() && focused == self.focused {
            return;
        }
        if self.viewing.is_some() {
            self.sample_view_presentation();
        }
        self.focused = focused;
        if self.viewing.is_none() {
            self.live.presentation_focus(focused);
        } else if let Some(view) = &mut self.viewing {
            view.debt = Duration::ZERO;
            if !focused {
                view.held_fast_forward = false;
            }
        }
    }
    fn input_context(&self) -> Option<InputContext> {
        if self.viewing.is_some() || self.live.action_history.has_automatic_request() {
            None
        } else {
            Some(self.live.input_context())
        }
    }
    fn submit_input(&mut self, command: InputCommand) -> Result<(), String> {
        if self.viewing.is_some() {
            return Err("Gameplay input is suppressed during action replay.".into());
        }
        self.live.submit_input(command)
    }
    fn capture_input(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        if self.viewing.is_none() {
            self.live.capture_input(ctx, input);
        }
    }
    fn logic(&mut self, ctx: &ui::Context) {
        if let Some(view) = &mut self.viewing {
            let now = Instant::now();
            let elapsed = now.saturating_duration_since(view.last_sample);
            view.last_sample = now;
            if let Err(error) = self.pump_view(elapsed) {
                let _ = self.finish(error);
            }
            if let Some(view) = &self.viewing {
                ctx.request_repaint_after(if view.playback.ready() {
                    view.playback.runtime.presentation_redraw_interval()
                } else {
                    Duration::from_millis(16)
                });
            }
        } else {
            self.admit_automatic();
            if self.viewing.is_none() {
                self.live.logic(ctx);
                self.admit_automatic();
            }
        }
    }
    fn draw_status(&mut self, ui: &mut ui::Ui) {
        if self.viewing.is_none() {
            self.live.draw_status(ui);
        }
    }
    fn draw_match_menu_marker(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.live.draw_match_menu_marker(painter, position)
    }
    fn draw(&mut self, ui: &mut ui::Ui) {
        if let Some(view) = &mut self.viewing {
            if !view.playback.ready() {
                if let Err(error) = self.live.draw_action_replay(ui) {
                    let _ = self.finish(error);
                }
                return;
            }
            view.playback
                .runtime
                .mirror_action_replay_presentation(self.live.action_replay_presentation());
            //Before445bf0's proved restore, continue painting frozen live.
            //Never expose the reconstructed origin/preparation frame.
            view.playback.runtime.sample_action_replay_motion(
                view.debt,
                Duration::from_millis(view.speed.tick_millis()),
                view.paused
                    || !self.focused
                    || view.preparing
                    || view.fast_forward
                    || view.held_fast_forward,
            );
            let result = if view.preparing || !self.live.action_replay_scene_exposed() {
                self.live.draw_action_replay(ui)
            } else {
                view.playback.runtime.draw_action_replay(ui)
            };
            if let Err(error) = result {
                let _ = self.finish(error);
            }
        } else {
            self.live.draw(ui);
        }
    }
    fn graphics_unavailable(&mut self) {
        if self.viewing.is_some() {
            let _ =
                self.finish("Action replay stopped because graphics became unavailable.".into());
        }
        self.live.graphics_unavailable();
    }
    fn hud(&self) -> HotseatHud {
        let mut hud = self.live.hud();
        if self.viewing.is_some() {
            hud.paused = true;
        }
        hud
    }
    fn weapon_icon(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        self.live.weapon_icon(weapon)
    }
    fn weapon_icon_variant(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
        highlighted: bool,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        self.live.weapon_icon_variant(weapon, highlighted)
    }
    fn paint_weapon_palette_text(
        &self,
        painter: &ui::Painter,
        selector: u8,
        text: &[u8],
        origin: ui::Pos2,
        scale: f32,
    ) -> Result<ui::Rect, String> {
        self.live
            .paint_weapon_palette_text(painter, selector, text, origin, scale)
    }
    fn weapon_icon_diagnostic(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> Option<&str> {
        self.live.weapon_icon_diagnostic(weapon)
    }
    fn weapon_delay(&self, weapon: w2_formats::game_weapon_dispatch::GameWeaponId) -> Option<i32> {
        self.live.weapon_delay(weapon)
    }
    fn action(&mut self, action: HotseatAction) -> Result<(), String> {
        if self.viewing.is_some() {
            return Err("Gameplay actions are suppressed during action replay.".into());
        }
        self.live.action(action)
    }
    //Every live match runs inside this wrapper, so without this the trait's
    //default turned typed cheat words off everywhere (#58).
    fn cheat_codes_enabled(&self) -> bool {
        self.viewing.is_none() && self.live.cheat_codes_enabled()
    }
    fn classic_view(&mut self, shortcut: crate::desktop::Shortcut) -> Result<(), String> {
        if shortcut == crate::desktop::Shortcut::CycleDetail {
            //Detail is fixed at the maximum for live and replay drawing alike.
            return Ok(());
        }
        if let Some(view) = &mut self.viewing {
            if view.preparing || !self.live.action_replay_scene_exposed() {
                return Err("The replay scene is still being prepared.".into());
            }
            return view.playback.runtime.classic_view(shortcut);
        }
        self.live.classic_view(shortcut)
    }
    fn classic_overlay_changed(&mut self, open: bool) {
        self.live.classic_overlay_changed(open);
    }
    fn weapon_palette_changed(&mut self, open: bool) {
        self.live.weapon_palette_changed(open);
    }
    fn weapon_palette_fraction(&self) -> Option<i32> {
        self.live.weapon_palette_fraction()
    }
    fn draw_weapon_palette_pointer(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.live.draw_weapon_palette_pointer(painter, position)
    }

    fn classic_direction_available(&self) -> bool {
        self.viewing.is_none() && self.live.classic_direction_available()
    }
    fn result(&self) -> Option<HotseatResult> {
        self.live.result()
    }
    fn results_music_track(&self, series_winner: Option<w2_app::TeamId>) -> Option<(u8, bool)> {
        self.live.results_music_track(series_winner)
    }
    fn terminal_report(&self) -> Option<w2_app::round_series::results::RoundReport> {
        self.live.terminal_report()
    }
    fn terminal_statistics(&self) -> Option<Vec<w2_app::round_series::WormRoundDamage>> {
        self.live.terminal_statistics()
    }
    fn terminal_worm_health(&self) -> Option<Vec<crate::round_series::WormCompetitionHealth>> {
        self.live.terminal_worm_health()
    }
    fn terminal_inventory(&self) -> Option<Vec<w2_app::round_series::TeamRoundInventory>> {
        self.live.terminal_inventory()
    }
    fn terminal_outcome_health(&self) -> Option<Vec<w2_app::round_series::TeamRoundHealth>> {
        self.live.terminal_outcome_health()
    }
    fn terminal_forced_draw(&self) -> bool {
        self.live.terminal_forced_draw()
    }
    fn draw_request_available(&self) -> bool {
        self.viewing.is_none() && self.live.draw_request_available()
    }
    fn sudden_death_request_available(&self) -> bool {
        self.viewing.is_none() && self.live.sudden_death_request_available()
    }
    fn manual_worm_selection_available(&self) -> bool {
        self.viewing.is_none() && self.live.manual_worm_selection_available()
    }
    fn spent_rope(&self) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        self.viewing
            .is_none()
            .then(|| self.live.spent_rope())
            .flatten()
    }
    fn match_menu_changed(&mut self, open: bool) -> Result<(), String> {
        if self.viewing.is_some() {
            return Err("Match menu actions are suppressed during action replay.".into());
        }
        self.live.match_menu_changed(open)
    }
    fn terminal_series_rules(&self) -> Option<w2_app::round_series::OriginalSeriesRules> {
        self.live.terminal_series_rules()
    }
    fn action_replay_status(&self) -> Option<ReplayStatus> {
        Some(self.status())
    }
    fn action_replay_command(&mut self, command: ReplayCommand) -> Result<(), String> {
        self.command(command)
    }
    fn export_action_replay_bytes(&self) -> Result<Vec<u8>, String> {
        self.export_replay_bytes()
    }
    fn load_action_replay_bytes(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.load_replay_bytes(bytes)
    }
    fn removing(
        &mut self,
        session: SessionId,
    ) -> Option<crate::desktop::hotseat::HotseatAudioScope> {
        self.viewing = None;
        self.live.removing(session)
    }
}
