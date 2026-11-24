//! Normal-client fixed-step host and typed input owner for the sole MatchCore.

mod accept;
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
pub use replay::{ReplayDivergence, ReplayReport};
mod step;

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
}
