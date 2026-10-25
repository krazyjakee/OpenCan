//! Normal-client fixed-step host and typed input owner for the sole MatchCore.

mod action_replay;
mod classic;
mod host;
mod hud;
mod input;
mod network;
pub(in crate::hotseat_match) mod presentation;
pub(in crate::hotseat_match) use presentation::PreparedSprites;
#[cfg(test)]
pub(in crate::hotseat_match) use presentation::synthetic_font_style_bytes;
pub(in crate::hotseat_match) use presentation::{
    FontInkStyle, MAX_FONT_STYLE_BYTES, font_resource,
};
mod replay;
pub use replay::{ReplayDivergence, ReplayReport, replay_headlessly};

use super::controls::physical_slot;
use super::{
    MatchAction, MatchCommand, MatchCore, MatchTargetRequest, MatchTickReceipt,
    PreparedHotseatStart,
};
use crate::cue_audio::producer::{MovementAudioCommit, MovementAudioProjection};
use crate::desktop::hotseat::{
    ActiveWorm, HotseatAction, HotseatHud, HotseatOutcome, HotseatResult, HotseatRuntime, HudTeam,
    HudWeapon, TurnNotice,
};
use crate::desktop::{Control, GameInput, InputCommand, InputContext};
use crate::fixed_step::{MAX_STEPS_PER_PUMP, STEP_INTERVAL};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use w2_app::{ReportId, SessionId};
use w2_sim::hotseat_match::{TurnOutcome, TurnPhase};
use w2_sim::worm_movement::MAX_MOVEMENT_ACTIONS;
use w2_ui as ui;

/// Retained accepted-command prefix. It equals the replay codec's command
/// bound (`w2_replay::Limits::commands`), so no longer prefix could be encoded
/// or reviewed. Base visits are accepted every 20 ms, including menu time, so
/// a legal match can pass it. Admission never consults it; see
/// [`AcceptedHistory`].
pub const MAX_ACCEPTED_COMMANDS: usize = 262_144;

/// Accepted commands are a replay/review record, not match authority. Every
/// command is still admitted and counted after the retained prefix is full;
/// only full-history consumers (replay export and action review, whose
/// recording reaches the same codec bound) report unavailability.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AcceptedHistory {
    retained: Vec<AcceptedMatchCommand>,
    total: u64,
    last: Option<AcceptedMatchCommand>,
}
impl AcceptedHistory {
    fn push(&mut self, command: AcceptedMatchCommand) {
        if self.retained.len() < MAX_ACCEPTED_COMMANDS {
            self.retained.push(command);
        }
        self.total += 1;
        self.last = Some(command);
    }
    pub(crate) fn commands(&self) -> &[AcceptedMatchCommand] {
        &self.retained
    }
    /// Every accepted command, including those past the retained prefix.
    pub(crate) fn total(&self) -> u64 {
        self.total
    }
    fn checkpoint(&self) -> (usize, u64, Option<AcceptedMatchCommand>) {
        (self.retained.len(), self.total, self.last)
    }
    fn restore(&mut self, (length, total, last): (usize, u64, Option<AcceptedMatchCommand>)) {
        self.retained.truncate(length);
        self.total = total;
        self.last = last;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptedMatchAction {
    Input(GameInput),
    Hud(HotseatAction),
    ///The same explicit3ed event is recorded even while ordinary work pauses.
    EnvironmentBase(Option<[i32; 2]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcceptedMatchCommand {
    pub tick: w2_sim::TickIndex,
    pub receipt: u64,
    pub input_ordinal: Option<u64>,
    pub epoch: u64,
    pub action: AcceptedMatchAction,
}

pub(crate) use action_replay::ActionReplayAnchor;

pub struct NormalHotseatRuntime {
    // The installed owner contains all48 physical slots; keep it off UI/replay stacks.
    pub(super) core: Box<MatchCore>,
    pub(super) epoch: u64,
    pub(super) next_receipt: u64,
    pub(super) input_ordinal: Option<u64>,
    pub(super) pending: Vec<AcceptedMatchCommand>,
    pub(super) held: [bool; 12],
    /// Modern pointer aim held up (1), down (-1) or not at all (0).
    pub(super) pointer_aim: i8,
    pub(super) requested_pause: bool,
    menu_pause: Option<bool>,
    available: bool,
    graphics_failed: bool,
    origin: Instant,
    last_sample: Duration,
    elapsed_debt: Duration,
    last_receipt: Option<MatchTickReceipt>,
    accepted: AcceptedHistory,
    presentation: presentation::MatchPresentation,
    fault: Option<String>,
    ///The frontend demo GAME+0xcd0 word; ordinary player matches keep zero.
    frontend_demo_seconds: u16,
    pub(super) audio_projection: Option<MovementAudioProjection>,
    audio_commits: VecDeque<MovementAudioCommit>,
    description_commits: VecDeque<crate::cue_audio::producer::MatchDescriptionCommit>,
    ///412706/412726 targeting-cursor clicks through the world sound service
    ///(priority8, unity words): presentation only, delivered with the next
    ///committed audio snapshot and never part of match state.
    cursor_effects: Vec<[u32; 5]>,
    ///438720's playlist, delivered once when the match starts.
    music: Option<crate::cue_audio::music::SourceMusicPlaylist>,
    ///438fd0 polls the music owner at every actual turn start.
    music_status_pending: bool,
    recording: Option<replay::Recording>,
    pub(crate) action_history: crate::action_replay::ActionHistory,
    pub(crate) presentation_replay_owned: bool,
    pub(crate) action_replay_origin: Option<Result<std::sync::Arc<PreparedHotseatStart>, String>>,
    environment_replay_driven: bool,
    pub(crate) action_replay_anchor: Option<std::sync::Arc<action_replay::ActionReplayAnchor>>,
    ///The same trusted copy at the latest turn-owner change. Actions armed by
    ///committed damage (every CPU action) have no human ingress anchor; their
    ///preparation resumes here instead of re-simulating the whole match.
    pub(crate) turn_replay_anchor: Option<std::sync::Arc<action_replay::ActionReplayAnchor>>,
}

impl NormalHotseatRuntime {
    pub(crate) fn replay_crowd_target(&self) -> i32 {
        self.presentation.crowd_target()
    }

    pub(crate) fn adopt_replay_crowd_target(&mut self, target: i32) {
        self.presentation.adopt_replay_crowd_target(target);
    }

    pub fn new(start: PreparedHotseatStart) -> Result<Self, String> {
        Self::new_reusing(start, None)
    }

    pub(super) fn prepared_sprites(&self) -> PreparedSprites {
        self.presentation.prepared_sprites()
    }

    pub(super) fn new_reusing(
        start: PreparedHotseatStart,
        sprites: Option<&PreparedSprites>,
    ) -> Result<Self, String> {
        let core = Box::new(MatchCore::new(start));
        let presentation = match sprites {
            None => presentation::MatchPresentation::new(&core)?,
            Some(sprites) => presentation::MatchPresentation::new_reusing(&core, Some(sprites))?,
        };
        let recording = Some(replay::Recording::new(&core, 50)?);
        Ok(Self {
            core,
            epoch: 0,
            next_receipt: 1,
            input_ordinal: None,
            pending: Vec::new(),
            held: [false; 12],
            pointer_aim: 0,
            requested_pause: false,
            menu_pause: None,
            available: true,
            graphics_failed: false,
            origin: Instant::now(),
            last_sample: Duration::ZERO,
            elapsed_debt: Duration::ZERO,
            last_receipt: None,
            accepted: AcceptedHistory::default(),
            presentation,
            fault: None,
            frontend_demo_seconds: 0,
            audio_projection: None,
            audio_commits: VecDeque::new(),
            description_commits: VecDeque::new(),
            cursor_effects: Vec::new(),
            music: None,
            music_status_pending: false,
            recording,
            action_history: crate::action_replay::ActionHistory::default(),
            presentation_replay_owned: false,
            action_replay_origin: None,
            environment_replay_driven: false,
            action_replay_anchor: None,
            turn_replay_anchor: None,
        })
    }
    pub fn core(&self) -> &MatchCore {
        &self.core
    }

    ///One immutable observation of successful committed state for both normal
    ///and replay drawing. Owns no clock, controller copy, health or RNG state.
    pub(crate) fn clock_state(&self) -> crate::desktop::match_ui::ClockState {
        crate::desktop::match_ui::ClockState::observed(
            self.core.round_statistics.attribution_owner(),
            self.core.turn.turn_ms,
            self.core.clock_controls(),
        )
    }

    /// The retained prefix; complete while the accepted total equals its length.
    pub fn accepted_commands(&self) -> &[AcceptedMatchCommand] {
        self.accepted.commands()
    }
    pub fn paused(&self) -> bool {
        self.core.configuration.match_menu_scope.local_commands()
            && (self.requested_pause || !self.available || self.graphics_failed)
    }
    pub fn input_context(&self) -> InputContext {
        InputContext {
            tick: self.core.movement().next_tick(),
            epoch: self.epoch,
            paused: self.paused(),
        }
    }
    pub fn computer_turn(&self) -> bool {
        self.core
            .turn
            .active
            .is_some_and(|(team, _)| self.core.configuration.cpu_team(team))
    }
    fn accept(
        &mut self,
        action: AcceptedMatchAction,
        input_ordinal: Option<u64>,
    ) -> Result<(), String> {
        self.accept_impl(action, input_ordinal, true).map(|_| ())
    }

    fn accept_impl(
        &mut self,
        action: AcceptedMatchAction,
        input_ordinal: Option<u64>,
        record: bool,
    ) -> Result<Option<super::engine::BaseEventReceipt>, String> {
        // A failed owner admits no further commands, including local Draw or
        // pause requests. Keep its original failure for the Quit/restart path.
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        debug_assert!(record || matches!(action, AcceptedMatchAction::EnvironmentBase(_)));
        let human_only = match action {
            AcceptedMatchAction::Input(
                GameInput::Cancel
                | GameInput::Release(_)
                | GameInput::ClassicFire(false)
                | GameInput::PointerAim(0)
                | GameInput::Press(Control::Pause),
            ) => false,
            AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) => shortcut.gameplay(),
            AcceptedMatchAction::Input(_) => true,
            //444270 reads typed words whoever owns the turn.
            AcceptedMatchAction::Hud(
                HotseatAction::ForceDraw
                | HotseatAction::RequestSuddenDeath
                | HotseatAction::SetPaused(_)
                | HotseatAction::ActivateCheat(_),
            )
            | AcceptedMatchAction::EnvironmentBase(_) => false,
            AcceptedMatchAction::Hud(_) => true,
        };
        //A controller3fa Fire is not the outgoing computer worm's control.
        let controller_fire = self.core.parachute_release_available()
            && matches!(
                action,
                AcceptedMatchAction::Input(GameInput::Press(Control::Fire))
                    | AcceptedMatchAction::Input(GameInput::ClassicFire(true))
                    | AcceptedMatchAction::Hud(HotseatAction::BeginCharge)
            );
        if self.computer_turn() && human_only && !controller_fire {
            return Err(
                "This team is computer-controlled. Gameplay controls resume on a human turn."
                    .into(),
            );
        }
        //447460 rejects both requests when311c is nonzero. Enforce this at
        //the shared command ingress, including recorded/forged commands; UI
        //disabled states cannot grant local authority to a network client.
        if !self.core.configuration.match_menu_scope.local_commands()
            && matches!(
                action,
                AcceptedMatchAction::Hud(
                    HotseatAction::ForceDraw
                        | HotseatAction::RequestSuddenDeath
                        | HotseatAction::SetPaused(_)
                ) | AcceptedMatchAction::Input(
                    GameInput::Press(Control::Pause) | GameInput::Release(Control::Pause)
                )
            )
        {
            return Err(
                "Local draw, sudden death and pause commands are unavailable in network play."
                    .into(),
            );
        }
        let cancel = action == AcceptedMatchAction::Input(GameInput::Cancel);
        let queue_cost = |action| match action {
            AcceptedMatchAction::EnvironmentBase(_) => 0,
            AcceptedMatchAction::Input(GameInput::Shortcut(
                crate::desktop::Shortcut::AttachedWeapon,
            ))
            | AcceptedMatchAction::Input(GameInput::Press(Control::Skip))
            | AcceptedMatchAction::Hud(HotseatAction::Skip | HotseatAction::Surrender) => 2,
            _ => 1,
        };
        let queued: usize = self
            .pending
            .iter()
            .map(|command| queue_cost(command.action))
            .sum();
        if !cancel && queued + queue_cost(action) > MAX_MOVEMENT_ACTIONS - 3 {
            return Err("The match command capacity has been reached.".to_owned());
        }
        let next = self
            .next_receipt
            .checked_add(1)
            .ok_or("Match receipt order exhausted.")?;
        let base_serial = if matches!(action, AcceptedMatchAction::EnvironmentBase(_)) {
            Some(
                self.core
                    .movement()
                    .next_tick()
                    .0
                    .checked_add(next)
                    .ok_or("The base presentation serial is exhausted.")?,
            )
        } else {
            None
        };
        let command = AcceptedMatchCommand {
            tick: self.core.movement().next_tick(),
            receipt: self.next_receipt,
            input_ordinal,
            epoch: self.epoch,
            action,
        };
        let mut base_receipt = None;
        match action {
            AcceptedMatchAction::EnvironmentBase(emission) => {
                if input_ordinal.is_some() {
                    return Err("Environment base events have no input router ordinal.".to_owned());
                }
                let expected = self.presentation.environment_next_emission(&self.core);
                if emission.is_some() != expected.is_some()
                    || emission.is_some_and(|[x, kind]| {
                        x & 0xffff != 0
                            || !(-256..=2175).contains(&(x >> 16))
                            || !(1..=4).contains(&kind)
                    })
                {
                    return Err(
                        "Environment base record is outside its checked scene caller.".to_owned(),
                    );
                }
                if !self.environment_replay_driven && emission != expected {
                    return Err(
                        "Environment base emission does not match its retained scene caller."
                            .to_owned(),
                    );
                }
                base_receipt = Some(self.presentation.environment_base_visit(
                    &mut self.core,
                    !self.environment_replay_driven,
                    emission,
                )?);
            }
            AcceptedMatchAction::Hud(HotseatAction::ForceDraw) => {
                if input_ordinal.is_some() {
                    return Err("Match menu actions have no input ordinal.".into());
                }
                self.core.force_draw()?;
                self.presentation.snap_motion();
                self.pending.clear();
                self.held.fill(false);
                self.pointer_aim = 0;
            }
            AcceptedMatchAction::Hud(HotseatAction::RequestSuddenDeath) => {
                if input_ordinal.is_some() {
                    return Err("Match menu actions have no input ordinal.".into());
                }
                self.core.request_sudden_death()?;
            }
            AcceptedMatchAction::Hud(HotseatAction::ActivateCheat(code)) => {
                if input_ordinal.is_some() {
                    return Err("Typed cheat words have no input ordinal.".into());
                }
                self.core.activate_cheat(code)?;
            }
            AcceptedMatchAction::Hud(HotseatAction::SetPaused(paused)) => self.set_paused(paused),
            AcceptedMatchAction::Input(GameInput::Press(Control::Pause)) => {
                self.set_paused(!self.requested_pause)
            }
            AcceptedMatchAction::Input(GameInput::Release(Control::Pause)) => {}
            _ => {
                if cancel {
                    // Abandon gameplay gestures and queued firing, while
                    // retaining already admitted nonfiring HUD choices. Pad
                    // acquisition/focus cancellation must not erase the human
                    // target immediately before the same runtime's Fire.
                    self.pending.retain(|command| {
                        matches!(
                            command.action,
                            AcceptedMatchAction::Hud(
                                HotseatAction::SelectWeapon(_)
                                    | HotseatAction::SetTarget(_)
                                    | HotseatAction::SetStrikeDirection(_)
                                    | HotseatAction::SetGirderVariant(_)
                                    | HotseatAction::SetBounce(_)
                            )
                        ) || matches!(command.action,
                            AcceptedMatchAction::Input(GameInput::Shortcut(shortcut))
                                if shortcut.fuse().is_some() || shortcut.category().is_some())
                    });
                }
                self.pending.push(command);
            }
        }
        self.next_receipt = next;
        self.accepted.push(command);
        //The router order belongs to the same acceptance: the action replay
        //anchor below copies it, and a stale value diverged every playback.
        if input_ordinal.is_some() {
            self.input_ordinal = input_ordinal;
        }
        if record && !matches!(action, AcceptedMatchAction::EnvironmentBase(_)) {
            if matches!(
                action,
                AcceptedMatchAction::Hud(HotseatAction::SetPaused(_))
                    | AcceptedMatchAction::Input(GameInput::Press(Control::Pause))
            ) {
                //The accepted control can be followed by a draw in this same
                //frame, before the next host logic call samples its pause.
                self.presentation.snap_motion();
            }
            self.presentation.input_time(self.origin.elapsed());
        }
        if record {
            self.record_accepted(command);
            let mut history_command = command;
            //History observes the same contextual producer; the recorded
            //command keeps its original classic identity for full playback.
            if matches!(
                command.action,
                AcceptedMatchAction::Input(GameInput::ClassicFire(true))
            ) && !self.classic_attached()
                || matches!(
                    command.action,
                    AcceptedMatchAction::Input(GameInput::Shortcut(
                        crate::desktop::Shortcut::AttachedWeapon
                    ))
                ) && self.classic_attached()
            {
                history_command.action = AcceptedMatchAction::Hud(HotseatAction::BeginCharge);
            }
            let previous = self.action_history.candidate_start();
            self.action_history
                .accepted(history_command, self.core.turn.revision);
            if self.action_history.candidate_start() != previous {
                self.action_replay_anchor = if self.recording.is_some()
                    && self.action_history.candidate_start() == Some(command.tick.0)
                {
                    self.capture_action_replay_anchor()
                        .ok()
                        .map(std::sync::Arc::new)
                } else {
                    None
                };
            }
        }
        if record && let (Some(receipt), Some(serial)) = (&base_receipt, base_serial) {
            self.publish_base_audio(receipt, serial);
        }
        Ok(base_receipt)
    }
    ///Publish only a committed base journal, in FIFO order before its work
    ///receipt. A failed provisional base/work pair never reaches this owner.
    fn publish_base_audio(&mut self, receipt: &super::engine::BaseEventReceipt, serial: u64) {
        if let Some(projection) = &self.audio_projection {
            let mut commit = projection.capture_base_with_common_cues(
                self.core.movement(),
                receipt.tick,
                &receipt.requests,
                crate::cue_audio::producer::MatchCueSidecars {
                    fire_effects: &receipt.fire_effects,
                    entity_effects: &receipt.entity_effects,
                    entity_sources: &[],
                    common_cues: &receipt.common_cues,
                },
            );
            //The base visit advanced426e10's crowd; the envelope gain is
            //unchanged authoritative state, re-synchronized idempotently.
            let effects = core::mem::take(&mut self.cursor_effects);
            commit.capture_environment(
                self.core.environment_envelope.gain,
                &effects,
                self.presentation.crowd_volume(),
            );
            commit.set_presentation_serial(serial);
            if self.description_commits.len() == 64 {
                self.description_commits.pop_front();
            }
            self.description_commits.push_back(commit.descriptions());
            self.audio_commits.push_back(commit);
        }
    }

    fn change_match_menu(&mut self, open: bool) -> Result<(), String> {
        if self.fault.is_some() {
            // Keep the read-only menu/Quit path available when no further
            // command can be admitted. A faulted runtime must not cancel,
            // pause, resume or clear its failed transaction through this UI.
            if open {
                self.menu_pause.get_or_insert(self.requested_pause);
            } else {
                self.menu_pause = None;
            }
            return Ok(());
        }
        let local = self.core.configuration.match_menu_scope.local_commands();
        if open {
            if self.menu_pause.is_none() {
                let previous = self.requested_pause;
                //Both overlays abandon held charge. Only local play pauses. Router
                //capture is excluded independently while either menu is open.
                self.accept(AcceptedMatchAction::Input(GameInput::Cancel), None)?;
                if local {
                    self.accept(
                        AcceptedMatchAction::Hud(HotseatAction::SetPaused(true)),
                        None,
                    )?;
                }
                self.menu_pause = Some(previous);
            }
        } else if let Some(previous) = self.menu_pause {
            if local {
                self.accept(
                    AcceptedMatchAction::Hud(HotseatAction::SetPaused(previous)),
                    None,
                )?;
            }
            self.menu_pause = None;
        }
        Ok(())
    }
    fn set_paused(&mut self, paused: bool) {
        // Account for time already active before changing effective pause.
        self.sample(self.origin.elapsed());
        self.requested_pause = paused;
    }
    fn sample(&mut self, now: Duration) {
        // Focus, graphics and pause callbacks share this sampling boundary.
        // None may queue another environment visit after a failed transaction.
        if self.fault.is_some() {
            return;
        }
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        if let Some(elapsed) = now.checked_sub(self.last_sample) {
            // One gap this long is a system suspension or a stopped process,
            // not an overload stall: resume where play stopped rather than
            // fast-forwarding minutes of debt and scene visits. Ordinary
            // stalls below it keep their full debt (#99, handheld suspend).
            const SUSPEND_GAP: Duration = Duration::from_secs(5);
            if elapsed > SUSPEND_GAP {
                self.last_sample = now;
                return;
            }
            // Playback admits the recorded base packets. Sampling a pause or
            // focus transition must not queue a second, unrecorded RNG visit.
            if !self.environment_replay_driven && self.available && !self.graphics_failed {
                self.presentation.environment_elapsed(elapsed);
            }
            if !self.paused() {
                self.elapsed_debt = self.elapsed_debt.saturating_add(elapsed);
            }
            self.last_sample = now;
            //446de4's natural result is274=3:442ef0 still dispatches3ed
            //and446a60 after ordinary work has finished. Confirmed Draw is
            //274=2:the same base admission continues, without446a60's INC.
            //Use these actual outcome producers, not a TurnPhase alias.
            if self.core.turn.outcome.is_some()
                && let Err(error) = self.environment_without_work()
            {
                self.fault = Some(error);
            }
        }
    }

    ///442ef0 tests the signed shared9dd8 word BEFORE dispatching the next
    ///outer visit.600 < word/50 first holds at30050; work ticks are unrelated.
    fn frontend_demo_expired(&self) -> bool {
        self.frontend_demo_seconds != 0
            && self.core.turn.outcome.is_none()
            && self
                .presentation
                .outer_presentation_counter(&self.core)
                .is_ok_and(|word| i32::from(self.frontend_demo_seconds) < (word as i32) / 50)
    }

    fn environment_before_work(&mut self) -> Result<(), String> {
        if self.presentation.has_environment_base_visit() {
            let emission = self.presentation.environment_next_emission(&self.core);
            self.accept(AcceptedMatchAction::EnvironmentBase(emission), None)?;
            self.presentation.consume_environment_base_visit();
        }
        Ok(())
    }

    fn environment_without_work(&mut self) -> Result<(), String> {
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        //The same host debt/cap is used for menu time. Recording these visits
        //lets the ordinary replay driver reproduce30c8 without a second clock.
        for _ in 0..12 {
            if self.frontend_demo_expired() || !self.presentation.has_environment_base_visit() {
                break;
            }
            self.environment_before_work()?;
        }
        Ok(())
    }

    /// Deterministic acceptance entry point. It samples no host clock and uses
    /// the same command processor and commit path as `logic`.
    pub fn advance_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        self.advance_ticks_inner(ticks, true)
    }

    fn advance_ticks_inner(
        &mut self,
        ticks: u32,
        fixed_presentation_time: bool,
    ) -> Result<u32, String> {
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        if ticks > 10_000 {
            return Err("The requested match step batch is too large.".to_owned());
        }
        let mut completed = 0;
        for _ in 0..ticks {
            if self.frontend_demo_expired()
                || self.paused()
                || self.core.turn.phase == TurnPhase::Complete
            {
                break;
            }
            if fixed_presentation_time {
                self.presentation.queue_environment_base_visit();
            }
            self.advance_one()?;
            completed += 1;
            if self.presentation_replay_owned && self.action_history.has_automatic_request() {
                break;
            }
        }
        Ok(completed)
    }

    ///413200 reads the team's current worm through the415af0 mode mirror.
    fn backflip_suppressed_413200(&self, active: Option<usize>) -> bool {
        active
            .and_then(|slot| self.core.movement().actors()[slot].as_ref())
            .is_some_and(|actor| {
                super::engine::cheats::backflip_suppressed_413200(
                    actor.words().body.contact.landing.entry.word_8c,
                    self.core.controls.cheat_shared,
                )
            })
    }

    fn advance_one(&mut self) -> Result<(), String> {
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        let next_epoch = self
            .epoch
            .checked_add(1)
            .ok_or("Match input owner exhausted.")?;
        // Resolving retains the outgoing turn identity until its mandatory
        // work finishes. A removed worm's held controls cannot target its hole.
        let active = self.core.turn.active.map(physical_slot).filter(|slot| {
            self.core.movement().actors()[*slot].is_some()
                && !self.core.configuration.cpu_team((*slot / 8 + 1) as u8)
        });
        let mut held = self.held;
        let mut pointer_aim = self.pointer_aim;
        let mut commands = Vec::new();
        let mut release_parachutes = false;
        for accepted in &self.pending {
            if accepted.epoch != self.epoch {
                continue;
            }
            let mut action = None;
            let mut attached_release = false;
            match accepted.action {
                AcceptedMatchAction::EnvironmentBase(_) => {
                    unreachable!("base dispatch is immediate, not a pending input")
                }
                AcceptedMatchAction::Input(input) => match input {
                    GameInput::Shortcut(shortcut) => {
                        if shortcut == crate::desktop::Shortcut::AttachedWeapon
                            && self.classic_attached()
                        {
                            action = Some(MatchAction::BeginCharge);
                            attached_release = true;
                        } else {
                            action = self.classic_action(shortcut, accepted.receipt)?;
                        }
                    }
                    GameInput::ClassicFire(pressed) => {
                        let was_held = held[index(Control::Fire)];
                        held[index(Control::Fire)] = pressed && !self.classic_attached();
                        action = if pressed && !was_held {
                            Some(if self.classic_attached() {
                                MatchAction::Movement(0x405)
                            } else {
                                MatchAction::BeginCharge
                            })
                        } else if !pressed && was_held {
                            Some(MatchAction::ReleaseFire)
                        } else {
                            None
                        };
                    }
                    GameInput::Press(control) => {
                        // The router emits fresh Press-only edges for one-shot
                        // controls. Only continuous controls retain a Release
                        // lifecycle; suppressing repeated discrete Press edges
                        // loses real double taps and repeated menu choices.
                        let continuous = matches!(
                            control,
                            Control::WalkLeft
                                | Control::WalkRight
                                | Control::AimUp
                                | Control::AimDown
                                | Control::Fire
                        );
                        let was_held = continuous && held[index(control)];
                        if continuous {
                            held[index(control)] = true;
                        }
                        if !was_held {
                            action = match control {
                                Control::WalkLeft => Some(MatchAction::Movement(0x403)),
                                Control::WalkRight => Some(MatchAction::Movement(0x404)),
                                Control::Jump => Some(MatchAction::Movement(0x405)),
                                Control::Backflip => (!self.backflip_suppressed_413200(active))
                                    .then_some(MatchAction::Movement(0x406)),
                                Control::PreviousWeapon | Control::NextWeapon => {
                                    Some(MatchAction::CycleWeapon)
                                }
                                Control::Fuse => Some(MatchAction::CycleFuse),
                                Control::LowBounce => Some(MatchAction::SetBounce(false)),
                                Control::HighBounce => Some(MatchAction::SetBounce(true)),
                                Control::Fire => Some(MatchAction::BeginCharge),
                                Control::Skip => Some(MatchAction::Skip),
                                Control::AimUp | Control::AimDown | Control::Pause => None,
                            };
                        }
                    }
                    GameInput::Release(control) => {
                        //Discrete choices never own held state. Keep the
                        //published twelve-slot canonical held projection;
                        //new bounce controls have no synthetic Release effect.
                        let was_held = control.held() && held[index(control)];
                        if control.held() {
                            held[index(control)] = false;
                        }
                        if control == Control::Fire && was_held {
                            action = Some(MatchAction::ReleaseFire);
                        }
                    }
                    GameInput::Cancel => {
                        held.fill(false);
                        pointer_aim = 0;
                        action = Some(MatchAction::Cancel);
                    }
                    GameInput::PointerAim(direction) => pointer_aim = direction,
                },
                AcceptedMatchAction::Hud(hud) => {
                    action = match hud {
                        HotseatAction::SelectWeapon(id) => self
                            .core
                            .configuration
                            .weapons
                            .iter()
                            .position(|weapon| weapon.id == id)
                            .map(MatchAction::SelectWeapon),
                        HotseatAction::SetTarget(request) => self
                            .core
                            .checked_human_target(request.position)
                            .map(MatchAction::SetTarget),
                        HotseatAction::SetStrikeDirection(direction) => {
                            Some(MatchAction::SetStrikeDirection(direction))
                        }
                        HotseatAction::SetGirderVariant(variant) => {
                            Some(MatchAction::SetGirderVariant(variant))
                        }
                        HotseatAction::AimUp => Some(MatchAction::Aim {
                            up: true,
                            down: false,
                        }),
                        HotseatAction::AimDown => Some(MatchAction::Aim {
                            up: false,
                            down: true,
                        }),
                        HotseatAction::CycleWorm => Some(MatchAction::CycleWorm),
                        HotseatAction::CycleFuse => Some(MatchAction::CycleFuse),
                        HotseatAction::SetBounce(high) => Some(MatchAction::SetBounce(high)),
                        HotseatAction::BeginCharge => Some(MatchAction::BeginCharge),
                        HotseatAction::ReleaseFire => Some(MatchAction::ReleaseFire),
                        HotseatAction::Skip => Some(MatchAction::Skip),
                        HotseatAction::Surrender => Some(MatchAction::Surrender),
                        HotseatAction::SetPaused(_)
                        | HotseatAction::ForceDraw
                        | HotseatAction::RequestSuddenDeath
                        | HotseatAction::ActivateCheat(_) => None,
                    }
                }
            }
            //439c80/3ec turns this SAME Fire edge into3fa and consumes the
            //key while the controller, not a worm, holds turn-crate input.
            if action == Some(MatchAction::BeginCharge)
                && !attached_release
                && self.core.parachute_release_available()
            {
                release_parachutes = true;
                held[index(Control::Fire)] = false;
                action = None;
            }
            if let (Some(actor_slot), Some(action)) = (active, action) {
                // Modern abandonment first releases the old owner's charge.
                // This is the same explicit Cancel operation used for focus
                // loss; it cannot synthesize a Fire release for the next worm.
                if matches!(action, MatchAction::Skip | MatchAction::Surrender) {
                    commands.push(MatchCommand {
                        actor_slot,
                        action: MatchAction::Cancel,
                    });
                    held.fill(false);
                    pointer_aim = 0;
                }
                commands.push(MatchCommand { actor_slot, action });
                if attached_release {
                    commands.push(MatchCommand {
                        actor_slot,
                        action: MatchAction::ReleaseFire,
                    });
                }
            }
        }
        if let Some(actor_slot) = active {
            if held[index(Control::WalkLeft)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Movement(0x3ff),
                });
            }
            if held[index(Control::WalkRight)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Movement(0x400),
                });
            }
            if held[index(Control::AimUp)] || held[index(Control::AimDown)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Aim {
                        up: held[index(Control::AimUp)],
                        down: held[index(Control::AimDown)],
                    },
                });
            } else if pointer_aim != 0 {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::PointerAim {
                        up: pointer_aim > 0,
                        down: pointer_aim < 0,
                    },
                });
            }
        }
        //Ephemeral identities, not retained actor/health state. Only a later
        //successful commit can publish a removal description; failed work
        //drops this observation without an event, RNG draw or canonical write.
        let presentation_presence: [Option<[u32; 2]>; 48] = core::array::from_fn(|slot| {
            self.core.movement().actors()[slot].as_ref().map(|actor| {
                let entry = actor.words().body.contact.landing.entry;
                [entry.word_134, entry.word_138]
            })
        });
        let previous_owner = self.core.turn.active;
        //A live before-work base visit and its RNG/history are provisional
        //until this ordinary work transaction succeeds. Menu-only visits are
        //independent admissions. A failed work call must retain every owner.
        let resulting_receipt = self
            .next_receipt
            .checked_add(u64::from(self.presentation.has_environment_base_visit()))
            .ok_or("The work presentation receipt is exhausted.")?;
        let work_serial = self
            .core
            .movement()
            .next_tick()
            .0
            .checked_add(1)
            .and_then(|tick| tick.checked_add(resulting_receipt))
            .ok_or("The work presentation serial is exhausted.")?;
        let base_serial = work_serial - 1;
        let staged_base = if self.presentation.has_environment_base_visit() {
            let core = self.core.environment_base_checkpoint();
            let scene = self.presentation.environment_base_checkpoint();
            let history = self.accepted.checkpoint();
            let next = self.next_receipt;
            let revision = self.core.turn.revision;
            let emission = self.presentation.environment_next_emission(&self.core);
            let base_receipt =
                self.accept_impl(AcceptedMatchAction::EnvironmentBase(emission), None, false)?;
            Some((core, scene, history, next, revision, base_receipt))
        } else {
            None
        };
        let replay_checkpoint = self.prepare_replay_checkpoint();
        //The queued3fa is delivered before this tick's live3ea dispatch.
        if release_parachutes {
            self.core.release_crate_parachutes();
        }
        let receipt = match self
            .core
            .advance_commands_with_camera(&commands, self.presentation.replay_scene_exposed())
        {
            Ok(receipt) => receipt,
            Err(error) => {
                if let Some((core, scene, history, next, _, _)) = staged_base {
                    self.core.restore_environment_base_checkpoint(core);
                    self.presentation.restore_environment_base_checkpoint(scene);
                    self.accepted.restore(history);
                    self.next_receipt = next;
                }
                return Err(error);
            }
        };
        if let Some((_, _, _, _, revision, base_receipt)) = staged_base {
            let command = self
                .accepted
                .last
                .ok_or("The base visit has no accepted command.")?;
            self.record_accepted(command);
            self.action_history.accepted(command, revision);
            if let Some(receipt) = &base_receipt {
                self.publish_base_audio(receipt, base_serial);
            }
            self.presentation.consume_environment_base_visit();
        }
        self.presentation.committed_motion(&self.core, &receipt);
        self.presentation.work_time(self.origin.elapsed());
        self.presentation.environment_work_visit(&self.core);
        self.presentation.clock_work_visit(receipt.clock);
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        self.commit_replay_checkpoint(replay_checkpoint);
        self.pending.clear();
        self.held = held;
        self.pointer_aim = pointer_aim;
        if self.core.turn.active != previous_owner {
            self.epoch = next_epoch;
            self.held.fill(false);
            self.pointer_aim = 0;
        }
        let action_replay_armed = self
            .core
            .turn
            .active
            .map(physical_slot)
            .is_some_and(|slot| {
                matches!(
                    self.core.controls.shooting[slot].phase,
                    w2_sim::hotseat_match::ShotPhase::Charging
                        | w2_sim::hotseat_match::ShotPhase::BeforeLaunch
                ) || (
                    //0x43ad14: with turn time4d8 remaining, 43aa40 asks
                    //0x415d90/0x403c60 for the retained owner; true calls the
                    //same45bf10 arming as a charged shot.
                    self.core.turn.turn_ms != 0
                        && self.core.movement().actors()[slot]
                            .as_ref()
                            .is_some_and(|actor| {
                                w2_sim::hotseat_match::owner_mode_ends_control(
                                    actor.words().body.contact.landing.entry.word_8c,
                                )
                            })
                )
            });
        if let Some(range) = self.action_history.committed(
            &receipt,
            self.core.movement().next_tick().0,
            self.core.turn.revision,
            self.core.turn.phase,
            action_replay_armed,
        ) && self.recording.is_some()
        {
            match crate::action_replay::ReplayClip::capture(range, self) {
                Ok(clip) => {
                    self.action_history.clip = Some(clip);
                    self.action_history.error = None;
                }
                Err(error) => {
                    self.action_history.capture_failed();
                    self.action_history.error = Some(error);
                }
            }
        }
        //After any clip capture: a turn ending on this same commit must still
        //resume from the previous turn's anchor, at or before its start.
        //The first activation (no previous owner) is no closer than origin.
        if previous_owner.is_some()
            && self.core.turn.active != previous_owner
            && self.recording.is_some()
        {
            self.turn_replay_anchor = self
                .capture_action_replay_anchor()
                .ok()
                .map(std::sync::Arc::new);
            if let (Some(anchor), Some(recording)) = (&self.turn_replay_anchor, &mut self.recording)
            {
                recording.forget_checkpoints_before(anchor.tick());
            }
        }
        if let Some(projection) = &self.audio_projection {
            let entity_sources: Vec<_> = self
                .core
                .projectiles()
                .iter()
                .enumerate()
                .filter_map(|(slot, entry)| {
                    //Every live registry body owns its virtual48/413c00 handle12c
                    //(crate, mine, oil drum and mode3 contact cues) until it is
                    //removed. Animals' movement loops and the descriptor primary
                    //loops (436210) also keep a committed looping handle.
                    entry.map(|entry| {
                        (
                            super::engine::projectile_key(slot),
                            entry.order,
                            entry.animal_loop.is_some(),
                        )
                    })
                })
                .chain(
                    self.core
                        .graves()
                        .iter()
                        .enumerate()
                        .filter(|(_, grave)| grave.is_some())
                        .map(|(slot, _)| (super::engine::grave_key(slot), 0, false)),
                )
                .collect();
            let mut audio_commit = projection.capture_match_with_common_cues(
                self.core.movement(),
                &receipt.movement,
                &receipt.requests,
                &self.core.controls.firearm_loop,
                crate::cue_audio::producer::MatchCueSidecars {
                    fire_effects: &receipt.fire_effects,
                    entity_effects: &receipt.entity_effects,
                    entity_sources: &entity_sources,
                    common_cues: &receipt.common_cues,
                },
            );
            audio_commit.set_presentation_serial(work_serial);
            let tool_coefficients: [Option<i32>; 48] = core::array::from_fn(|slot| {
                (self.core.controls.selection_present[slot]
                    && self.core.controls.firearm_loop[slot]
                    && self.core.configuration.weapons[self.core.controls.selected_weapons[slot]]
                        .terrain_tool
                        .is_some()
                    && matches!(
                        self.core.controls.tool_loop_words[slot][0],
                        0x10015 | 0x10034
                    ))
                .then_some(self.core.controls.tool_loop_volume[slot])
            });
            projection.capture_tool_loop_coefficients(&mut audio_commit, &tool_coefficients);
            let mut effects = receipt.environment_effects.clone();
            effects.append(&mut self.cursor_effects);
            audio_commit.capture_environment(
                self.core.environment_envelope.gain,
                &effects,
                self.presentation.crowd_volume(),
            );
            let removed_actors = presentation_presence
                .iter()
                .enumerate()
                .filter_map(|(slot, identity)| {
                    self.core.movement().actors()[slot]
                        .is_none()
                        .then_some(*identity)
                        .flatten()
                })
                .collect::<Vec<_>>();
            audio_commit.capture_gameplay(&receipt, &removed_actors);
            // Bounded UI observations survive deliberate audio discard when
            // action replay opens. They never enter canonical state/replay.
            if self.description_commits.len() == 64 {
                self.description_commits.pop_front();
            }
            self.description_commits
                .push_back(audio_commit.descriptions());
            self.audio_commits.push_back(audio_commit);
        }
        if receipt.terrain_changed {
            self.presentation.terrain_changed();
        }
        if matches!(
            receipt.turn,
            w2_sim::hotseat_match::TurnEffect::Started { .. }
        ) {
            self.music_status_pending = true;
        }
        self.last_receipt = Some(receipt);
        Ok(())
    }
}

fn index(control: Control) -> usize {
    match control {
        Control::WalkLeft => 0,
        Control::WalkRight => 1,
        Control::Jump => 2,
        Control::Backflip => 3,
        Control::AimUp => 4,
        Control::AimDown => 5,
        Control::PreviousWeapon => 6,
        Control::NextWeapon => 7,
        Control::Fuse => 8,
        Control::Fire => 9,
        Control::Skip => 10,
        Control::Pause => 11,
        Control::LowBounce => 12,
        Control::HighBounce => 13,
    }
}
