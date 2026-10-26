//! Presentation replay entry, return and sampled-clock integration.

use super::*;

///An observation of the single retained live presentation host. Playback
///mirrors it for painting; recorded game packets never become clock owners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ActionReplayPresentation {
    state: presentation::ReplayPresentationState,
}

/// A trusted in-process copy of complete live authority, captured at the
/// accepted action ingress before its ordinary work. This is never a decoder
/// for external snapshots and is not a replacement for full replay validation.
/// One current candidate, one turn start and one completed clip may retain
/// this bounded state.
pub(crate) struct ActionReplayAnchor {
    core: Box<MatchCore>,
    epoch: u64,
    next_receipt: u64,
    input_ordinal: Option<u64>,
    pending: Vec<AcceptedMatchCommand>,
    held: [bool; 12],
    pointer_aim: i8,
    requested_pause: bool,
    menu_pause: Option<bool>,
    accepted: super::AcceptedHistory,
    sprites: PreparedSprites,
    environment: presentation::EnvironmentBaseCheckpoint,
}
impl ActionReplayAnchor {
    pub(crate) fn tick(&self) -> u64 {
        self.core.movement().next_tick().0
    }
    pub(crate) fn restore(&self) -> Result<NormalHotseatRuntime, String> {
        let core = self.core.clone();
        let mut presentation =
            presentation::MatchPresentation::new_reusing(&core, Some(&self.sprites))?;
        presentation.restore_environment_base_checkpoint(self.environment.clone());
        Ok(NormalHotseatRuntime {
            core,
            epoch: self.epoch,
            next_receipt: self.next_receipt,
            input_ordinal: self.input_ordinal,
            pending: self.pending.clone(),
            held: self.held,
            pointer_aim: self.pointer_aim,
            requested_pause: self.requested_pause,
            menu_pause: self.menu_pause,
            available: true,
            graphics_failed: false,
            origin: Instant::now(),
            last_sample: Duration::ZERO,
            elapsed_debt: Duration::ZERO,
            last_receipt: None,
            accepted: self.accepted.clone(),
            presentation,
            fault: None,
            frontend_demo_seconds: 0,
            audio_projection: None,
            audio_commits: VecDeque::new(),
            description_commits: VecDeque::new(),
            cursor_effects: Vec::new(),
            music: None,
            music_status_pending: false,
            recording: None,
            action_history: crate::action_replay::ActionHistory::default(),
            presentation_replay_owned: false,
            action_replay_origin: None,
            environment_replay_driven: true,
            action_replay_anchor: None,
            turn_replay_anchor: None,
        })
    }
}

impl NormalHotseatRuntime {
    pub(crate) fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    #[cfg(test)]
    pub(crate) fn inject_fault(&mut self, error: &str) {
        self.fault = Some(error.to_owned());
    }
    pub(crate) fn capture_action_replay_anchor(&self) -> Result<ActionReplayAnchor, String> {
        // Keep the existing decoded-resource bound. Core collections already
        // retain their normal actor/command/capacity guards; no new registry,
        // simulation visit, clock, filesystem read or RNG call occurs here.
        if self.core.resources.action_replay_retained_bytes()?
            > crate::action_replay::MAX_PREPARED_BYTES
        {
            return Err("Action replay anchor exceeds its resource-copy limit.".into());
        }
        Ok(ActionReplayAnchor {
            core: self.core.clone(),
            epoch: self.epoch,
            next_receipt: self.next_receipt,
            input_ordinal: self.input_ordinal,
            pending: self.pending.clone(),
            held: self.held,
            pointer_aim: self.pointer_aim,
            requested_pause: self.requested_pause,
            menu_pause: self.menu_pause,
            accepted: self.accepted.clone(),
            sprites: self.prepared_sprites(),
            environment: self.presentation.environment_base_checkpoint(),
        })
    }

    /// Share checked immutable atlases with isolated playback. The returned
    /// constructor owns no live runtime, device handle, clock, RNG or source.
    pub(crate) fn action_replay_preparer(
        &self,
    ) -> impl FnOnce(PreparedHotseatStart) -> Result<Self, String> + Send + 'static {
        let sprites = self.prepared_sprites();
        move |start| Self::new_reusing(start, Some(&sprites))
    }

    pub(crate) fn begin_action_replay_presentation(&mut self) -> Result<(), String> {
        if !self.core.configuration.match_menu_scope.local_commands() {
            return Err("Replay presentation requires the admitted ordinary offline host.".into());
        }
        self.presentation.snap_motion();
        self.presentation.begin_replay_presentation()
    }

    pub(crate) fn action_replay_presentation(&self) -> ActionReplayPresentation {
        ActionReplayPresentation {
            state: self.presentation.replay_presentation_state(),
        }
    }

    pub(crate) fn mirror_action_replay_presentation(&mut self, state: ActionReplayPresentation) {
        self.presentation.set_replay_presentation_state(state.state);
    }

    pub(crate) fn action_replay_preparation_complete(&mut self) {
        self.presentation.replay_preparation_complete();
    }

    pub(crate) fn action_replay_scene_exposed(&self) -> bool {
        self.presentation.replay_scene_exposed()
    }

    pub(crate) fn action_replay_entry_waiting(&self) -> bool {
        self.presentation
            .replay_entry_waiting(self.core.forced_draw())
    }

    ///Exactly the replay owner's existing sample. Keep this live presentation
    ///owner, including remainder/owed tokens, while its authoritative core is
    ///frozen; playback receives only a read-only mirror for drawing.
    pub(crate) fn advance_action_replay_host(&mut self, elapsed: Duration) {
        self.presentation
            .replay_overlay_elapsed(elapsed, self.core.forced_draw());
    }

    pub(crate) fn can_leave_for_action_replay(&self) -> bool {
        self.has_action_replay_return_capacity()
            && !self.held.iter().any(|held| *held)
            && self.pointer_aim == 0
            && self.core.turn.active.is_none_or(|active| {
                !matches!(
                    self.core.controls.shooting[physical_slot(active)].phase,
                    w2_sim::hotseat_match::ShotPhase::Charging
                        | w2_sim::hotseat_match::ShotPhase::BeforeLaunch
                )
            })
    }
    fn has_action_replay_return_capacity(&self) -> bool {
        self.pending
            .iter()
            .all(|command| command.action == AcceptedMatchAction::Input(GameInput::Cancel))
            && self.next_receipt.checked_add(1).is_some()
    }
    pub(crate) fn can_leave_at_action_replay_boundary(&self) -> bool {
        self.has_action_replay_return_capacity()
            && self
                .last_receipt
                .as_ref()
                .is_some_and(|receipt| receipt.action_replay_boundary.is_some())
    }
    pub(crate) fn reset_action_replay_clock(&mut self) {
        self.last_sample = self.origin.elapsed();
        self.elapsed_debt = Duration::ZERO;
        self.presentation.snap_motion();
    }
    pub(crate) fn discard_action_replay_audio(&mut self) {
        self.audio_commits.clear();
    }
    ///Playback publishes through a copy of the live producer: the same
    ///session, source and roster banks, so its cues reach the same owner.
    pub(crate) fn adopt_action_replay_audio(&mut self, live: &Self) {
        self.audio_projection = live.audio_projection.clone();
        self.audio_commits.clear();
    }
    ///Leave replay presentation without the Cancel a stopped match refuses.
    pub(crate) fn abandon_action_replay(&mut self) {
        self.reset_action_replay_clock();
        self.presentation.finish_replay_presentation();
    }
    pub(crate) fn finish_action_replay(&mut self, focused: bool) -> Result<(), String> {
        self.accept(AcceptedMatchAction::Input(GameInput::Cancel), None)?;
        self.available = focused;
        self.reset_action_replay_clock();
        //Complete only already-admitted host tokens before abandoning an
        //asynchronous entry. This cannot add a clock sample or a game packet.
        self.advance_action_replay_host(Duration::ZERO);
        self.presentation.finish_replay_presentation();
        Ok(())
    }

    ///Playback's ordinary work must not count a second fixed presentation
    ///interval: its existing owner already supplied the real base interval.
    pub(crate) fn advance_action_replay_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        self.advance_ticks_inner(ticks, false)
    }

    pub(crate) fn copy_view_preferences(&mut self, source: &Self) {
        self.presentation
            .copy_view_preferences(&source.presentation);
    }
    pub(crate) fn sample_action_replay_motion(
        &mut self,
        debt: Duration,
        interval: Duration,
        paused: bool,
    ) {
        self.presentation.sample_motion(debt, interval, paused);
    }
    pub(crate) fn presentation_redraw_interval(&self) -> Duration {
        self.presentation.redraw_interval()
    }
    pub(crate) fn draw_action_replay(&mut self, ui: &mut ui::Ui) -> Result<(), String> {
        self.presentation.target_input_enabled(false);
        let clock = self.clock_state();
        self.presentation
            .draw_replay_with_clock(ui, &self.core, clock)?;
        self.presentation.frame_time(self.origin.elapsed());
        Ok(())
    }
}
