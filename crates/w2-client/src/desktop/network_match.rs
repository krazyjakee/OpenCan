//! The desktop runtime for one lockstep network match.
//!
//! It presents the shared normal match through the ordinary match UI, HUD and
//! Results, but never applies local input directly. The local player's
//! controls and HUD actions become typed wire actions, buffered for the next
//! tick and sent through the session; every peer — this one included — only
//! applies host-ordered ticks. Pause, Draw and Sudden Death are not network
//! commands. Losing the host ends the match in place without a winner.
use super::hotseat::{HotseatAction, HotseatAudioScope, HotseatHud, HotseatResult, HotseatRuntime};
use super::{GameInput, InputCommand, InputContext};
use crate::StringErr;
use crate::cue_audio::producer::{MatchDescriptionCommit, MovementAudioCommit};
use crate::fixed_step::{MAX_STEPS_PER_PUMP, STEP_INTERVAL};
use crate::hotseat_match::NormalHotseatRuntime;
use crate::network_lobby::{NetworkSessionDriver, SessionEvent};
use crate::network_session::{CommandDecision, NetworkMatch};
use crate::network_transport::SharedTransport;
use std::time::{Duration, Instant};
use w2_app::SessionId;
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_net::{Controller, EndReason, MAX_ACTIONS, PeerId};
use w2_replay::{Action, Control};
use w2_ui as ui;

pub(crate) type NetworkDriver = NetworkSessionDriver<SharedTransport>;

fn forbidden(action: &Action) -> Option<&'static str> {
    match action {
        Action::SetPaused(_) | Action::Press(Control::Pause) | Action::Release(Control::Pause) => {
            Some("Network games cannot be paused.")
        }
        Action::ForceDraw => Some("A draw cannot be forced in a network game."),
        Action::RequestSuddenDeath => Some("Sudden Death cannot be requested in a network game."),
        Action::EnvironmentBase(_) => Some("That is not a player command."),
        _ => None,
    }
}

pub(crate) struct NetworkHotseatRuntime {
    driver: NetworkDriver,
    source: std::sync::Arc<w2_assets::NativeDirectory>,
    presentation_session: Option<SessionId>,
    pending: Vec<Action>,
    origin: Instant,
    stepped: Duration,
    display_last: Instant,
    last_committed_tick: u64,
    last_commit_at: Instant,
    message: String,
    /// Set once the session ends; the multiplayer owner reads it.
    ended: EndSignal,
    /// Spectators who joined the running match, for the host to admit.
    spectators: SpectatorQueue,
    /// The shared Setup and the slot for the finished match's replay.
    replay_setup: Option<crate::network_lobby::NetworkSetup>,
    replay: ReplaySlot,
}

/// The finished match as a shared replay, named by its session, for the
/// multiplayer owner to offer for saving.
pub(crate) type ReplaySlot =
    std::sync::Arc<std::sync::Mutex<Option<(String, crate::network_replay::SharedReplay)>>>;

/// Late spectators the multiplayer owner admitted to the lobby; the runtime
/// hands each the running match on its next pump.
pub(crate) type SpectatorQueue = std::sync::Arc<std::sync::Mutex<Vec<PeerId>>>;

/// Shared with the multiplayer owner so an interrupted session can return
/// its players to multiplayer setup.
pub(crate) type EndSignal = std::sync::Arc<std::sync::Mutex<Option<EndReason>>>;

impl NetworkHotseatRuntime {
    /// The driver must have passed its start barrier.
    pub(crate) fn new(
        mut driver: NetworkDriver,
        source: std::sync::Arc<w2_assets::NativeDirectory>,
    ) -> Result<Self, String> {
        if driver.session().is_none() {
            return Err("The network match has not started yet.".into());
        }
        driver
            .session_mut()
            .expect("checked above")
            .bind_presentation_source(std::sync::Arc::clone(&source))?;
        let initial_tick = driver
            .session()
            .expect("checked above")
            .runtime()
            .core()
            .movement()
            .next_tick()
            .0;
        let now = Instant::now();
        Ok(Self {
            driver,
            source,
            presentation_session: None,
            pending: Vec::new(),
            origin: now,
            stepped: Duration::ZERO,
            display_last: now,
            last_committed_tick: initial_tick,
            last_commit_at: now,
            message: String::new(),
            ended: EndSignal::default(),
            spectators: SpectatorQueue::default(),
            replay_setup: None,
            replay: ReplaySlot::default(),
        })
    }

    /// Capture a shared replay from this Setup when the match completes.
    pub(crate) fn with_replay(mut self, setup: crate::network_lobby::NetworkSetup) -> Self {
        self.replay_setup = Some(setup);
        self
    }

    pub(crate) fn replay_slot(&self) -> ReplaySlot {
        self.replay.clone()
    }

    fn capture_replay(&mut self) {
        let Some(setup) = &self.replay_setup else {
            return;
        };
        let session = self.session().coordinator().config().session;
        let name: String = session.0.iter().map(|byte| format!("{byte:02x}")).collect();
        match crate::network_replay::SharedReplay::capture(setup, self.runtime()) {
            Ok(replay) => {
                if let Ok(mut slot) = self.replay.lock() {
                    *slot = Some((name, replay));
                }
            }
            Err(error) => self.message = format!("The shared replay could not be kept: {error}"),
        }
    }

    pub(crate) fn end_signal(&self) -> EndSignal {
        self.ended.clone()
    }

    pub(crate) fn spectator_queue(&self) -> SpectatorQueue {
        self.spectators.clone()
    }

    fn session(&self) -> &NetworkMatch {
        self.driver
            .session()
            .expect("constructed with a started session")
    }
    fn session_mut(&mut self) -> &mut NetworkMatch {
        self.driver
            .session_mut()
            .expect("constructed with a started session")
    }
    fn runtime(&self) -> &NormalHotseatRuntime {
        self.session().runtime()
    }

    /// Whether the active team belongs to this peer's player.
    fn local_turn(&self) -> bool {
        self.driver.running() && self.session().holds_turn()
    }

    fn queue(&mut self, action: Action) -> Result<(), String> {
        if let Some(reason) = forbidden(&action) {
            return Err(reason.into());
        }
        if !self.local_turn() {
            return Err("Wait for your turn.".into());
        }
        if self.pending.len() >= MAX_ACTIONS {
            return Err("Too many commands for this moment; try again.".into());
        }
        self.pending.push(action);
        Ok(())
    }

    fn absorb_events(&mut self) {
        let local = self.session().coordinator().local_peer();
        for event in self.driver.take_events() {
            match event {
                SessionEvent::Tick(report) => {
                    for (peer, _, decision) in report.decisions {
                        if peer == local
                            && let CommandDecision::Rejected(reason) = decision
                        {
                            self.message = format!("Command not accepted: {reason}");
                        }
                    }
                }
                SessionEvent::PeerLost(peer) => {
                    self.message = format!(
                        "Player {} lost their connection; the match waits for them.",
                        peer.0
                    );
                }
                SessionEvent::Desynchronized { peer, tick } => {
                    self.message = format!(
                        "Player {}'s game diverged at tick {}; the match waits while it is rebuilt.",
                        peer.0, tick.0
                    );
                }
                SessionEvent::Recovering => {
                    self.message = "Rebuilding the match from the host's history…".into();
                }
                SessionEvent::Recovered(peer) => {
                    if peer == local {
                        let source = std::sync::Arc::clone(&self.source);
                        if let Err(error) = self.session_mut().bind_presentation_source(source) {
                            self.message = error;
                        }
                        if let Some(session) = self.presentation_session {
                            self.session_mut().activate_presentation(session);
                        }
                    }
                    self.message = if peer == local {
                        "Your game rejoined the match.".into()
                    } else {
                        format!("Player {} rejoined the match.", peer.0)
                    };
                }
                SessionEvent::Forfeited(peer) => {
                    self.message = format!(
                        "Player {} left the match; their teams surrender on their turns.",
                        peer.0
                    );
                }
                SessionEvent::Refused(reason) => {
                    self.message = format!("The host refused this connection: {reason}.");
                }
                SessionEvent::Ended(reason) => {
                    if reason != EndReason::MatchComplete {
                        self.message = crate::network_lobby::describe_end(reason).0.into();
                    } else {
                        self.capture_replay();
                    }
                    if let Ok(mut ended) = self.ended.lock() {
                        ended.get_or_insert(reason);
                    }
                }
                // The driver's chat box keeps the lines the chat window shows.
                SessionEvent::Started | SessionEvent::Chat(_) => {}
            }
        }
    }

    /// Advance the session: drain the transport, then submit at most one
    /// frame per fixed step. Called every frame, including outside the
    /// Match view, so host loss and Results stay current.
    pub(crate) fn pump(&mut self) {
        let admitted: Vec<PeerId> = self
            .spectators
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default();
        for peer in admitted {
            if let Err(error) = self.driver.admit_spectator(peer) {
                self.message = error.to_string();
            }
        }
        if let Err(error) = self.driver.poll() {
            self.message = error.to_string();
        }
        let now = self.origin.elapsed();
        let mut steps = 0;
        while self.stepped + STEP_INTERVAL <= now && steps < MAX_STEPS_PER_PUMP {
            self.stepped += STEP_INTERVAL;
            steps += 1;
            self.driver.presentation_visit();
            match self.driver.step(&self.pending) {
                Ok(true) => self.pending.clear(),
                Ok(false) => {}
                // Input that failed to frame never frames later; retrying it
                // every step would keep this player from framing any tick,
                // stalling the match for everyone (#83).
                Err(error) => {
                    self.pending.clear();
                    self.message = error.to_string();
                }
            }
        }
        // Do not build unbounded debt while waiting for a slow peer.
        if now.saturating_sub(self.stepped) > STEP_INTERVAL * u32::from(MAX_STEPS_PER_PUMP) {
            self.stepped = now;
        }
        self.absorb_events();
        let committed = self.runtime().core().movement().next_tick().0;
        if committed != self.last_committed_tick {
            self.last_committed_tick = committed;
            self.last_commit_at = Instant::now();
        }
    }
}

/// Leaving a running match (Leave, window close) is deliberate: a host ends
/// the session for everyone as HostLeft instead of a silent connection loss.
/// An ended session (Results, interruption) keeps its lobby connection.
impl Drop for NetworkHotseatRuntime {
    fn drop(&mut self) {
        if self.driver.running() {
            self.driver.leave();
        }
    }
}

impl HotseatRuntime for NetworkHotseatRuntime {
    /// One lockstep step per tick, without the wall clock.
    #[cfg(test)]
    fn advance_test_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        for _ in 0..ticks {
            self.driver.presentation_visit();
            // As in `pump`, an ending poll still reports its events.
            let polled = self.driver.poll();
            if polled.is_err() {
                self.absorb_events();
            }
            polled.string_err()?;
            if self.driver.step(&self.pending).string_err()? {
                self.pending.clear();
            }
            self.absorb_events();
        }
        Ok(ticks)
    }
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
        HotseatRuntime::observe_test_state(self.runtime())
    }
    fn activated(&mut self, session: SessionId) {
        self.presentation_session = Some(session);
        self.session_mut().activate_presentation(session);
        self.last_committed_tick = self.runtime().core().movement().next_tick().0;
        self.last_commit_at = Instant::now();
    }
    fn drain_audio(&mut self, present: &mut dyn FnMut(&MovementAudioCommit)) {
        self.session_mut().drain_audio(present);
    }
    fn drain_descriptions(&mut self, present: &mut dyn FnMut(&MatchDescriptionCommit)) {
        self.session_mut().drain_descriptions(present);
    }
    fn audio_paused(&self) -> Option<bool> {
        HotseatRuntime::audio_paused(self.runtime())
    }
    fn presentation_focus(&mut self, focused: bool) {
        // The local runtime never cancels by itself: a lost focus cancels the
        // local player's held controls through the session instead.
        if !focused && self.local_turn() {
            let _ = self.queue(Action::Cancel);
        }
    }
    fn configure_music(&mut self, playlist: crate::cue_audio::music::SourceMusicPlaylist) {
        self.session_mut().configure_music(playlist);
    }
    fn take_music(&mut self) -> Option<crate::cue_audio::music::SourceMusicPlaylist> {
        self.session_mut().take_music()
    }
    fn music_status_requested(&mut self) -> bool {
        self.session_mut().music_status_requested()
    }
    fn input_context(&self) -> Option<InputContext> {
        self.local_turn().then(|| self.runtime().input_context())
    }
    fn committed_tick(&self) -> Option<u64> {
        HotseatRuntime::committed_tick(self.runtime())
    }
    fn submit_input(&mut self, command: InputCommand) -> Result<(), String> {
        if let GameInput::Shortcut(shortcut) = command.input
            && self.session_mut().camera(shortcut).is_ok()
        {
            return Ok(());
        }
        self.queue(NormalHotseatRuntime::network_wire_input(command.input))
    }
    fn chat_available(&self) -> bool {
        true
    }
    fn send_chat(&mut self, line: &str) -> Result<(), String> {
        // Chat travels beside the lockstep; it is never a queued action.
        self.driver.say(line).string_err()
    }
    fn chat_lines(&self) -> Vec<crate::network_chat::ChatLine> {
        self.driver.chat().lines().cloned().collect()
    }
    fn chat_labels(&self) -> Vec<String> {
        self.driver.chat().shortcut_labels()
    }
    fn presentation_effect(&mut self, words: [u32; 5]) {
        self.session_mut().presentation_effect(words);
    }
    fn chat_shortcut(&mut self, key: usize, toggle: bool) -> Option<String> {
        if toggle {
            self.driver
                .chat_mut()
                .toggle_shortcut(key)
                .map(|_| w2_net::chat::CHAT_OK.to_owned())
        } else {
            self.driver.chat().shortcut(key)
        }
    }
    fn capture_input(&mut self, _: &ui::Context, _: &mut ui::RawInput) {}
    fn logic(&mut self, ctx: &ui::Context) {
        self.pump();
        let debt = Instant::now().saturating_duration_since(self.last_commit_at);
        let stopped = !self.driver.running()
            || self.runtime().core().turn.phase == w2_sim::hotseat_match::TurnPhase::Complete;
        self.session_mut()
            .sample_motion(debt, STEP_INTERVAL, stopped);
        // Pump at the display's pace, as local play redraws (#81). Waking 20
        // ms after each frame's logic made every frame longer than a tick
        // (30 Hz where vsync rounds it up), so received ticks and this
        // player's frames waited longer and ticks were stepped in pairs.
        ctx.request_repaint_after(
            self.runtime()
                .presentation_redraw_interval()
                .min(STEP_INTERVAL),
        );
    }
    fn draw_status(&mut self, ui: &mut ui::Ui) {
        self.session_mut().draw_status(ui);
        if let Some(rtt) = self.driver.connection_rtt() {
            let label = super::multiplayer::ping::format_ping(rtt);
            ui.label(format!("Ping: {label}"));
        }
        if !self.message.is_empty() {
            ui.add(ui::Label::new(self.message.clone()).wrap());
        }
    }
    fn draw_match_menu_marker(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.session_mut().draw_match_menu_marker(painter, position)
    }
    fn draw(&mut self, ui: &mut ui::Ui) {
        let area = ui.available_rect_before_wrap();
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.display_last);
        self.display_last = now;
        let targeting = self.local_turn();
        match self.session_mut().draw_proposals(ui, elapsed, targeting) {
            Ok(proposals) => {
                for proposal in proposals {
                    let action = NormalHotseatRuntime::network_wire_hud(proposal);
                    if let Err(error) = self.queue(action) {
                        self.message = error;
                    }
                }
            }
            Err(error) => {
                self.message = error.to_string();
                self.session_mut().graphics_unavailable();
            }
        }
        let fade = self.driver.terminal_fade();
        if fade > 0 {
            ui.painter().rect_filled(
                area,
                0.0,
                ui::Color32::from_rgba_unmultiplied(0, 0, 0, (fade * 255 / 65536) as u8),
            );
        }
    }
    fn graphics_unavailable(&mut self) {
        self.session_mut().graphics_unavailable();
    }
    fn hud(&self) -> HotseatHud {
        self.session().presentation_hud()
    }
    fn weapon_icon(
        &self,
        weapon: GameWeaponId,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        HotseatRuntime::weapon_icon(self.runtime(), weapon)
    }
    fn weapon_icon_variant(
        &self,
        weapon: GameWeaponId,
        highlighted: bool,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        HotseatRuntime::weapon_icon_variant(self.runtime(), weapon, highlighted)
    }
    fn paint_weapon_palette_text(
        &self,
        painter: &ui::Painter,
        selector: u8,
        text: &[u8],
        origin: ui::Pos2,
        scale: f32,
    ) -> Result<ui::Rect, String> {
        HotseatRuntime::paint_weapon_palette_text(
            self.runtime(),
            painter,
            selector,
            text,
            origin,
            scale,
        )
    }
    fn weapon_icon_diagnostic(&self, weapon: GameWeaponId) -> Option<&str> {
        HotseatRuntime::weapon_icon_diagnostic(self.runtime(), weapon)
    }
    fn weapon_delay(&self, weapon: GameWeaponId) -> Option<i32> {
        HotseatRuntime::weapon_delay(self.runtime(), weapon)
    }
    fn action(&mut self, action: HotseatAction) -> Result<(), String> {
        self.queue(NormalHotseatRuntime::network_wire_hud(action))
    }
    fn classic_view(&mut self, shortcut: super::Shortcut) -> Result<(), String> {
        self.session_mut().camera(shortcut)
    }
    fn classic_overlay_changed(&mut self, open: bool) {
        self.session_mut().overlay_changed(open);
    }
    fn weapon_palette_changed(&mut self, open: bool) {
        self.session_mut().weapon_palette_changed(open);
    }
    fn weapon_palette_fraction(&self) -> Option<i32> {
        HotseatRuntime::weapon_palette_fraction(self.runtime())
    }
    fn draw_weapon_palette_pointer(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.session_mut()
            .draw_weapon_palette_pointer(painter, position)
    }

    fn classic_direction_available(&self) -> bool {
        self.local_turn() && HotseatRuntime::classic_direction_available(self.runtime())
    }
    fn result(&self) -> Option<HotseatResult> {
        if self.driver.ended() == Some(EndReason::MatchComplete) && self.driver.terminal_ready() {
            HotseatRuntime::result(self.runtime())
        } else {
            None
        }
    }
    fn results_music_track(&self, series_winner: Option<w2_app::TeamId>) -> Option<(u8, bool)> {
        let Some(winner) = series_winner else {
            return Some((11, true));
        };
        let coordinator = self.session().coordinator();
        let local = coordinator.local_peer();
        let owned = self
            .runtime()
            .core()
            .configuration
            .teams
            .iter()
            .position(|team| team.app_id == winner)
            .and_then(|index| coordinator.config().teams.get(index))
            == Some(&Controller::Human(local));
        Some((if owned { 13 } else { 12 }, false))
    }
    fn terminal_report(&self) -> Option<w2_app::round_series::results::RoundReport> {
        HotseatRuntime::terminal_report(self.runtime())
    }
    fn terminal_statistics(&self) -> Option<Vec<w2_app::round_series::WormRoundDamage>> {
        HotseatRuntime::terminal_statistics(self.runtime())
    }
    fn terminal_worm_health(&self) -> Option<Vec<crate::round_series::WormCompetitionHealth>> {
        HotseatRuntime::terminal_worm_health(self.runtime())
    }
    fn terminal_inventory(&self) -> Option<Vec<w2_app::round_series::TeamRoundInventory>> {
        HotseatRuntime::terminal_inventory(self.runtime())
    }
    fn terminal_outcome_health(&self) -> Option<Vec<w2_app::round_series::TeamRoundHealth>> {
        HotseatRuntime::terminal_outcome_health(self.runtime())
    }
    fn terminal_forced_draw(&self) -> bool {
        HotseatRuntime::terminal_forced_draw(self.runtime())
    }
    fn manual_worm_selection_available(&self) -> bool {
        self.local_turn() && HotseatRuntime::manual_worm_selection_available(self.runtime())
    }
    fn spent_rope(&self) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        self.local_turn()
            .then(|| HotseatRuntime::spent_rope(self.runtime()))
            .flatten()
    }
    fn match_menu_changed(&mut self, open: bool) -> Result<(), String> {
        // Opening the menu cancels the local player's held controls through
        // the session; the shared match keeps running.
        if open && self.local_turn() {
            let _ = self.queue(Action::Cancel);
        }
        Ok(())
    }
    fn terminal_series_rules(&self) -> Option<w2_app::round_series::OriginalSeriesRules> {
        HotseatRuntime::terminal_series_rules(self.runtime())
    }
    /// Leaving the Match view keeps the connection: the multiplayer owner
    /// decides between rematch, returning to the lobby or leaving.
    fn removing(&mut self, _session: SessionId) -> Option<HotseatAudioScope> {
        None
    }
}
