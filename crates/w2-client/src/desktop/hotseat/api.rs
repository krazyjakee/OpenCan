//! The engine-facing hotseat contract: HUD snapshot, runtime and factory.

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HudTeam {
    /// App draft identity, never an original raw team number.
    pub id: TeamId,
    pub name: String,
    pub health: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveWorm {
    pub team: TeamId,
    pub name: String,
    pub health: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HudWeapon {
    pub id: GameWeaponId,
    pub name: String,
    pub available: bool,
    ///Actual current team inventory; None when no turn owner is selected.
    pub ammunition: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnNotice {
    /// Caller presentation revision; not an original turn ID or tick number.
    pub revision: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotseatHud {
    pub teams: Vec<HudTeam>,
    pub active: Option<ActiveWorm>,
    pub weapons: Vec<HudWeapon>,
    pub selected_weapon: Option<GameWeaponId>,
    /// Formatted by the rule owner: units and sign conventions are not inferred.
    pub wind: String,
    pub time: String,
    pub aim: String,
    pub charge: String,
    pub fuse: String,
    pub paused: bool,
    pub turn_notice: Option<TurnNotice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotseatAction {
    SelectWeapon(GameWeaponId),
    SetTarget(crate::hotseat_match::MatchTargetRequest),
    SetStrikeDirection(i32),
    SetGirderVariant(i32),
    AimUp,
    AimDown,
    CycleFuse,
    SetBounce(bool),
    BeginCharge,
    ReleaseFire,
    SetPaused(bool),
    Skip,
    Surrender,
    ///Confirmed original match-menu actions.
    ForceDraw,
    RequestSuddenDeath,
    CycleWorm,
    ///A typed cheat word's `0x3f5` code (1..=7), recognised by the desktop's
    ///`444270` typing buffer; the runtime applies the original gates.
    ActivateCheat(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotseatOutcome {
    Winner(TeamId),
    Draw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotseatResult {
    pub report: ReportId,
    /// An authoritative engine result; this UI computes no winner from health.
    pub outcome: HotseatOutcome,
    pub summary: String,
}

/// Actual presentation owners returned by a departing runtime, when it has any.
/// The UI does not manufacture an owner, raw actor identity, bank or cue.
pub struct HotseatAudioScope {
    pub cues: crate::cue_audio::CueAudio,
    pub playlist: Option<w2_platform::original_audio::playlist::MusicPlaylist>,
}

/// Owns authoritative simulation, input scheduling and world presentation.
/// `logic` advances the fixed-step owner; `draw` must not advance simulation.
/// Unsupported actions retain the full owner and return a player-facing reason.
/// Audio comes from success-qualified movement commits and acknowledged effective
/// pause; HUD team IDs and requested UI actions supply neither.
pub trait HotseatRuntime {
    /// Test-only scheduling of the existing runtime. Normal desktop hosting
    /// keeps its fixed-step clock; this introduces no second engine.
    #[cfg(test)]
    fn advance_test_ticks(&mut self, _ticks: u32) -> Result<u32, String> {
        Err("This test runtime has no deterministic tick adapter.".to_owned())
    }
    /// Read-only canonical state and accepted commands of this same runtime.
    /// Unsupported test owners return an error, never fabricated empty state.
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
        Err("This test runtime has no canonical observation adapter.".to_owned())
    }
    /// Supplies the frozen app scope after successful preparation/start/rematch.
    /// Bind any PreparedAudioProducer to this ID before publishing its ticks.
    fn activated(&mut self, _session: SessionId) {}
    /// Drain every accepted tick before another logic call can overwrite its log.
    /// PreparedAudioProducer constructs these immutable source-bound snapshots.
    fn drain_audio(&mut self, _present: &mut dyn FnMut(&MovementAudioCommit)) {}
    /// Successful live observations remain available while review mutes and
    /// discards audio. This callback never advances the live or replay owner.
    fn drain_descriptions(
        &mut self,
        _present: &mut dyn FnMut(&crate::cue_audio::producer::MatchDescriptionCommit),
    ) {
    }
    /// Effective acknowledged pause, including focus and graphics availability.
    /// None means this engine has no audio lifecycle connection yet.
    fn audio_paused(&self) -> Option<bool> {
        None
    }
    /// Notify availability before input/logic; audio_paused reports the outcome.
    fn presentation_focus(&mut self, _focused: bool) {}
    /// The original Start playlist, retained until the match first runs.
    fn configure_music(&mut self, _playlist: SourceMusicPlaylist) {}
    ///Read the retained3ed crowd envelope without advancing any owner.
    fn crowd_gain(&self) -> Option<(w2_sim::TickIndex, i32)> {
        None
    }
    /// An explicitly source/track-bound replacement supplied by the runtime.
    fn take_music(&mut self) -> Option<SourceMusicPlaylist> {
        None
    }
    /// Consume one caller-scheduled status observation; rendering supplies no cadence.
    fn music_status_requested(&mut self) -> bool {
        false
    }
    /// Authoritative next command tick and input-owner epoch. A partial engine
    /// returns None; the client never invents an active actor or tick.
    fn input_context(&self) -> Option<InputContext> {
        None
    }
    /// Queue typed input for exactly command.tick, preserving ordinal order.
    /// Cancel abandons held movement/aim/charge without firing.
    fn submit_input(&mut self, _command: InputCommand) -> Result<(), String> {
        Err("This engine does not accept gameplay controls yet.".to_owned())
    }
    /// Use UI focus to keep menu activation and field editing out of game input.
    fn capture_input(&mut self, ctx: &ui::Context, input: &mut ui::RawInput);
    fn logic(&mut self, ctx: &ui::Context);
    /// Compact live notices/preferences outside the scrolling action list.
    /// This is presentation only; implementations never advance their owner.
    fn draw_status(&mut self, _ui: &mut ui::Ui) {}
    /// Paint the retained original menu cursor from existing prepared artwork.
    /// No command, clock, gameplay state or audio request is admitted here.
    fn draw_match_menu_marker(
        &mut self,
        _painter: &ui::Painter,
        _position: ui::Pos2,
    ) -> Result<bool, String> {
        Ok(false)
    }
    fn draw(&mut self, ui: &mut ui::Ui);
    fn graphics_unavailable(&mut self);
    fn hud(&self) -> HotseatHud;
    /// Optional immutable original icon data prepared by this SAME runtime.
    /// No source read, decoding, inventory update or command is performed here.
    fn weapon_icon(
        &self,
        _weapon: GameWeaponId,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        None
    }
    ///The original menu chooses LO for ordinary/delayed cells and HI only for
    ///the dry hover flag. The default preserves older runtime adapters.
    fn weapon_icon_variant(
        &self,
        weapon: GameWeaponId,
        _highlighted: bool,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        self.weapon_icon(weapon)
    }
    ///Paint immutable prepared bitmap bytes; no input, asset read or clock work.
    fn paint_weapon_palette_text(
        &self,
        _painter: &ui::Painter,
        _selector: u8,
        _text: &[u8],
        _origin: ui::Pos2,
        _scale: f32,
    ) -> Result<ui::Rect, String> {
        Err("This runtime has no original palette font.".to_owned())
    }
    fn weapon_icon_diagnostic(&self, _weapon: GameWeaponId) -> Option<&str> {
        None
    }
    ///Read-only physical-ID delay for the SAME active team. This observation
    ///does not replace the normal command owner's manual-selection admission.
    fn weapon_delay(&self, _weapon: GameWeaponId) -> Option<i32> {
        None
    }
    fn action(&mut self, action: HotseatAction) -> Result<(), String>;
    ///Typed cheat words (`444270`) work in local matches outside missions.
    ///Other runtimes accept no cheat words.
    fn cheat_codes_enabled(&self) -> bool {
        false
    }
    ///Presentation-only classic view command; never records a gameplay input.
    fn classic_view(&mut self, _shortcut: Shortcut) -> Result<(), String> {
        Err("This match view does not support that camera command.".into())
    }
    fn classic_overlay_changed(&mut self, _open: bool) {}
    ///The weapons-only TEAM palette target; chat owns a separate overlay.
    fn weapon_palette_changed(&mut self, _open: bool) {}
    ///None retains the existing full-open portable palette for other owners.
    fn weapon_palette_fraction(&self) -> Option<i32> {
        None
    }
    fn draw_weapon_palette_pointer(
        &mut self,
        _painter: &ui::Painter,
        _position: ui::Pos2,
    ) -> Result<bool, String> {
        Ok(false)
    }

    /// Session chat. Offline hotseat has no chat transport, so
    /// every default keeps the classic chat box exactly as it was.
    fn chat_available(&self) -> bool {
        false
    }
    fn send_chat(&mut self, _line: &str) -> Result<(), String> {
        Err("Chat sending is unavailable in this offline match.".to_owned())
    }
    fn chat_lines(&self) -> Vec<crate::network_chat::ChatLine> {
        Vec::new()
    }
    /// `F1: Name` labels for the chat box's machine shortcuts.
    fn chat_labels(&self) -> Vec<String> {
        Vec::new()
    }
    /// F-key `key` (1-based): the `/msg Name ` prefill, or with `toggle`
    /// (Ctrl) that machine's public-message exclusion, as `*** OK ***`.
    fn chat_shortcut(&mut self, _key: usize, _toggle: bool) -> Option<String> {
        None
    }
    /// A presentation-only original sound (chat-editor keys, match menu). It
    /// joins the next committed environment effects and never reaches the match.
    fn presentation_effect(&mut self, _words: [u32; 5]) {}
    /// The next committed work tick, for presentation owners stepped once per
    /// work visit (the chat panel).
    fn committed_tick(&self) -> Option<u64> {
        None
    }
    ///Unattended frontend demos use the original outer clock, not work ticks.
    fn set_frontend_demo_limit(&mut self, _seconds: u16) {}
    fn frontend_demo_expired(&self) -> bool {
        false
    }

    fn classic_direction_available(&self) -> bool {
        false
    }
    fn result(&self) -> Option<HotseatResult>;
    /// Immutable observed accounting from the completed normal runtime. An
    /// unsupported owner supplies None, never fabricated zero statistics.
    ///Results entry audio from retained ownership, independent of simulation.
    fn results_music_track(&self, _series_winner: Option<TeamId>) -> Option<(u8, bool)> {
        None
    }
    fn terminal_report(&self) -> Option<w2_app::round_series::results::RoundReport> {
        None
    }
    fn terminal_statistics(&self) -> Option<Vec<w2_app::round_series::WormRoundDamage>> {
        None
    }
    ///The SAME terminal owner's physical per-worm health, for the original
    ///persistent series aggregate. Unsupported runtimes supply no observation.
    fn terminal_worm_health(&self) -> Option<Vec<crate::round_series::WormCompetitionHealth>> {
        None
    }
    fn terminal_inventory(&self) -> Option<Vec<w2_app::round_series::TeamRoundInventory>> {
        None
    }
    fn terminal_outcome_health(&self) -> Option<Vec<w2_app::round_series::TeamRoundHealth>> {
        None
    }
    fn terminal_forced_draw(&self) -> bool {
        false
    }
    fn sudden_death_request_available(&self) -> bool {
        false
    }
    fn draw_request_available(&self) -> bool {
        false
    }
    /// Read-only admission from the same live turn owner. Unsupported runtimes
    /// expose no manual-cycle control rather than reconstructing policy in UI.
    fn manual_worm_selection_available(&self) -> bool {
        false
    }
    /// The selected Ninja Rope when its use is spent: the worm stands in
    /// control but needs a fresh selection before the rope fires again.
    /// Modern controls re-select it ahead of an Aim or Fire press.
    fn spent_rope(&self) -> Option<GameWeaponId> {
        None
    }
    fn match_menu_changed(&mut self, _open: bool) -> Result<(), String> {
        Ok(())
    }
    fn terminal_series_rules(&self) -> Option<w2_app::round_series::OriginalSeriesRules> {
        None
    }
    /// Presentation-only action review, when the installed normal owner supports it.
    fn action_replay_status(&self) -> Option<crate::action_replay::ReplayStatus> {
        None
    }
    fn action_replay_command(
        &mut self,
        _command: crate::action_replay::ReplayCommand,
    ) -> Result<(), String> {
        Err("This runtime does not provide action replay.".into())
    }
    /// Notification before a committed app runtime is removed or replaced.
    /// Return only that runtime's actual outgoing owners for service-side release.
    /// Failed preparation and rematch do not reach this callback.
    fn removing(&mut self, _session: SessionId) -> Option<HotseatAudioScope> {
        None
    }
}

pub struct HotseatLaunch<'a> {
    pub setup: &'a Shell,
    pub draft: &'a MatchDraft,
    pub data: Option<&'a Arc<NativeDirectory>>,
    pub scene: Option<&'a WorldScene>,
    pub resources: crate::hotseat_match::MatchResourceSelection,
    pub choices: crate::hotseat_match::SupportedMatchOptions,
    pub start_order: Option<crate::hotseat_match::StartOrderRequest>,
    /// Caller-resolved automatic seed; explicit draft seeds take precedence.
    pub new_seed: u32,
}

pub struct PreparedHotseat {
    pub acceptance: ValidationAcceptance,
    pub runtime: Box<dyn HotseatRuntime>,
}

/// Prepare resources and the supported engine profile before freezing navigation.
/// Failure must retain the current runtime, setup and results; no original EXEs.
pub trait HotseatFactory {
    /// An explicitly applied user terrain can return to indexed original data
    /// after a successful resource selection. Other installed factories retain
    /// their existing replacement policy.
    fn uses_retained_landscape(&self) -> bool {
        false
    }
    fn prepare(&mut self, launch: HotseatLaunch<'_>) -> Result<PreparedHotseat, String>;
    /// Optional off-thread path. Fixture/embedded factories retain their
    /// synchronous API; the normal desktop enables the real factory worker.
    fn prepare_background(
        &mut self,
        _launch: HotseatLaunch<'_>,
        _cache: &crate::hotseat_match::MatchPreparationCache,
    ) -> Option<Result<crate::hotseat_match::PreparationJob, String>> {
        None
    }
}
