//! Desktop match lifecycle and presentation supplied by a validated engine owner.
//! This adapter assigns no placement, active-worm, timing, damage or victory rules.

use super::*;
mod api;
mod competition;
mod panels;
mod preparation;
use crate::StringErr;
use crate::cue_audio::music::SourceMusicPlaylist;
use crate::cue_audio::producer::{CommittedCueAudio, MatchAudioPause, MovementAudioCommit};
pub(in crate::desktop) use crate::viewer::presentation::scroll_focused;
pub use api::{
    ActiveWorm, HotseatAction, HotseatAudioScope, HotseatHud, HotseatLaunch, HotseatOutcome,
    HotseatResult, HotseatRuntime, HudTeam, HudWeapon, PreparedHotseat, TurnNotice,
};
use w2_app::{
    FrozenSession, MatchDraft, MatchResult, RematchSeed, ReportId, SessionId, TeamId,
    ValidationAcceptance,
};
use w2_formats::game_weapon_dispatch::GameWeaponId;

struct ActiveMatch {
    id: SessionId,
    runtime: Box<dyn HotseatRuntime>,
    hud: HotseatHud,
    result: Option<HotseatResult>,
    faulted: bool,
    cues: CommittedCueAudio,
    /// Whether `cues` currently presents an action replay's playback.
    replay_cues: bool,
    captions: super::match_ui::CaptionLog,
    audio_pause: MatchAudioPause,
    music: Option<SourceMusicPlaylist>,
    /// Frozen frontend GAME+c51 policy; no round physics/replay state is changed.
    local_victory_target: Option<w2_app::round_series::OriginalVictoryTarget>,
}

/// Installed match-engine state, holding an optional user-generated landscape
/// bound to its Setup path identity so rematches reuse it until an original
/// indexed terrain is selected.
#[derive(Clone, Default)]
pub(in crate::desktop) struct HotseatEngine {
    pub(super) retained_landscape: Option<(String, Arc<[u8]>)>,
}

impl HotseatEngine {
    pub(super) fn landscape_for(&self, path: &str) -> Option<Arc<[u8]>> {
        self.retained_landscape
            .as_ref()
            .filter(|(selected, _)| selected == path)
            .map(|(_, bytes)| Arc::clone(bytes))
    }
}

#[derive(Default)]
pub(super) struct HotseatUi {
    pub(super) victory_target: w2_app::round_series::OriginalVictoryTarget,
    pub(super) background_preparation: bool,
    pub(super) preparation: Option<preparation::PendingPreparation>,
    preparation_cache: crate::hotseat_match::MatchPreparationCache,
    pub(super) factory: Option<HotseatEngine>,
    active: Option<ActiveMatch>,
    competition: competition::CompetitionUi,
    pub(super) message: String,
    rematch_seed: String,
    announced_turn: Option<u64>,
    turn_notice: String,
    focus_results: bool,
    results_music: Option<(SessionId, u8, bool)>,
    pub(super) focus_start: bool,
    pub(super) replay_status_message: String,
    pub(super) saved_replays: Vec<String>,
    pub(super) selected_saved_replay: String,
    pub(super) saved_replays_loaded: bool,
}

fn validate_hud(hud: &HotseatHud, draft: &MatchDraft) -> Result<(), String> {
    if !(2..=6).contains(&draft.teams.len()) || hud.teams.len() != draft.teams.len() {
        return Err(
            "Local hotseat requires two through six selected teams and matching match information."
                .to_owned(),
        );
    }
    for (index, team) in hud.teams.iter().enumerate() {
        if team.name.trim().is_empty()
            || !draft.teams.iter().any(|selected| selected.team == team.id)
            || hud.teams[..index].iter().any(|other| other.id == team.id)
        {
            return Err("Match team information does not match your setup.".to_owned());
        }
    }
    if let Some(active) = &hud.active
        && !hud.teams.iter().any(|team| team.id == active.team)
    {
        return Err("The active worm does not belong to a selected team.".to_owned());
    }
    if hud.weapons.len() > w2_formats::game_weapon_dispatch::GAME_WEAPON_SLOTS
        || hud.weapons.iter().enumerate().any(|(index, weapon)| {
            weapon.id.value() == 0 || hud.weapons[..index]
                .iter()
                .any(|other| other.id == weapon.id)
        })
        //The live prepared selection is separate from65's visible stock
        //menu. Its last ammunition can be committed while that same action
        //is still in flight; stock0/delay0 then removes only the menu entry.
        //Validate physical identity, not an obsolete menu-membership alias.
        || hud.selected_weapon.is_some_and(|selected| selected.value() == 0)
    {
        return Err("Match weapon information is inconsistent.".to_owned());
    }
    Ok(())
}

impl DesktopShell {
    pub(super) fn classic_hotseat_view(&mut self, shortcut: super::Shortcut) -> Result<(), String> {
        self.hotseat
            .active
            .as_mut()
            .ok_or("There is no active match view.")?
            .runtime
            .classic_view(shortcut)
    }

    pub(super) fn classic_hotseat_direction_available(&self) -> bool {
        self.hotseat
            .active
            .as_ref()
            .is_some_and(|active| active.runtime.classic_direction_available())
    }

    /// Session chat for the classic chat box; offline: none.
    pub(super) fn classic_chat_available(&self) -> bool {
        self.hotseat
            .active
            .as_ref()
            .is_some_and(|active| active.runtime.chat_available())
    }
    pub(super) fn presentation_effect(&mut self, words: [u32; 5]) {
        if let Some(active) = self.hotseat.active.as_mut() {
            active.runtime.presentation_effect(words);
        }
    }
    pub(super) fn classic_chat_send(&mut self, line: &str) -> Result<(), String> {
        self.hotseat
            .active
            .as_mut()
            .ok_or("There is no active match.")?
            .runtime
            .send_chat(line)
    }
    pub(super) fn frontend_demo_expired(&self) -> bool {
        self.hotseat
            .active
            .as_ref()
            .is_some_and(|active| active.runtime.frontend_demo_expired())
    }

    pub(super) fn classic_committed_tick(&self) -> Option<u64> {
        self.hotseat.active.as_ref()?.runtime.committed_tick()
    }
    /// Paint chat-field bytes in an original match font at a top-left origin.
    pub(super) fn classic_chat_paint(
        &self,
        painter: &ui::Painter,
        selector: u8,
        text: &[u8],
        origin: ui::Pos2,
    ) -> Option<ui::Rect> {
        self.hotseat
            .active
            .as_ref()?
            .runtime
            .paint_weapon_palette_text(painter, selector, text, origin, 1.0)
            .ok()
    }
    pub(super) fn classic_chat_lines(&self) -> (Vec<crate::network_chat::ChatLine>, Vec<String>) {
        self.hotseat
            .active
            .as_ref()
            .map_or_else(Default::default, |active| {
                (active.runtime.chat_lines(), active.runtime.chat_labels())
            })
    }
    pub(super) fn classic_chat_shortcut(&mut self, key: usize, toggle: bool) -> Option<String> {
        self.hotseat
            .active
            .as_mut()?
            .runtime
            .chat_shortcut(key, toggle)
    }

    pub(super) fn classic_hotseat_overlay(&mut self, open: bool) {
        if let Some(active) = &mut self.hotseat.active {
            active.runtime.classic_overlay_changed(open);
        }
    }

    pub(super) fn classic_palette_changed(&mut self, open: bool) {
        if let Some(active) = &mut self.hotseat.active {
            active.runtime.weapon_palette_changed(open);
        }
    }
    pub(super) fn classic_palette_fraction(&self) -> Option<i32> {
        self.hotseat
            .active
            .as_ref()?
            .runtime
            .weapon_palette_fraction()
    }

    pub(super) fn classic_palette_pointer(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> bool {
        self.hotseat.active.as_mut().is_some_and(|active| {
            active
                .runtime
                .draw_weapon_palette_pointer(painter, position)
                .unwrap_or(false)
        })
    }

    pub(super) fn classic_hotseat_palette(
        &self,
        ui: &mut ui::Ui,
        hud: &HotseatHud,
        fraction: i32,
    ) -> Option<HotseatAction> {
        let runtime = self
            .hotseat
            .active
            .as_ref()
            .map(|active| active.runtime.as_ref());
        super::match_ui::weapon_palette_at(ui, hud, runtime, fraction)
    }

    pub(super) fn action_replay_status(&self) -> Option<crate::action_replay::ReplayStatus> {
        self.hotseat.active.as_ref()?.runtime.action_replay_status()
    }

    pub(super) fn action_replay_command(&mut self, command: crate::action_replay::ReplayCommand) {
        let Some(active) = &mut self.hotseat.active else {
            return;
        };
        if command == crate::action_replay::ReplayCommand::View {
            self.hotseat.replay_status_message.clear();
        }
        self.hotseat.message = active
            .runtime
            .action_replay_command(command)
            .err()
            .unwrap_or_default();
        if self
            .action_replay_status()
            .is_some_and(|status| status.viewing)
        {
            //The replay owner has already suppressed live admission. Clear the
            //desktop router too, without creating a live release/fire command.
            self.cancel_game_controls();
            self.hotseat.focus_results = false;
        }
        self.present_hotseat_audio();
    }

    pub(super) fn action_replay_directory(&self) -> Result<PathBuf, String> {
        let base = self
            .walk_preferences
            .as_ref()
            .ok_or("User replay storage is unavailable.")?
            .directory();
        let replays_dir = base.join("replays");
        self.user_storage_allowed(&replays_dir)?;
        Ok(replays_dir)
    }

    pub(super) fn refresh_saved_action_replays(&mut self) {
        self.hotseat.saved_replays_loaded = true;
        match self
            .action_replay_directory()
            .and_then(|replays_dir| crate::action_replay::storage::list_replays(&replays_dir))
        {
            Ok(files) => {
                self.hotseat.saved_replays = files;
                if !self
                    .hotseat
                    .saved_replays
                    .iter()
                    .any(|name| name == &self.hotseat.selected_saved_replay)
                {
                    self.hotseat.selected_saved_replay = self
                        .hotseat
                        .saved_replays
                        .first()
                        .cloned()
                        .unwrap_or_default();
                }
            }
            Err(_) => {
                self.hotseat.saved_replays.clear();
                self.hotseat.selected_saved_replay.clear();
            }
        }
    }

    pub(super) fn ensure_saved_action_replays_loaded(&mut self) {
        if !self.hotseat.saved_replays_loaded {
            self.refresh_saved_action_replays();
        }
    }

    pub(super) fn save_action_replay(&mut self) {
        let Some(active) = &self.hotseat.active else {
            self.hotseat.replay_status_message = "There is no active match.".to_owned();
            return;
        };
        let bytes = match active.runtime.export_action_replay_bytes() {
            Ok(bytes) => bytes,
            Err(error) => {
                self.hotseat.replay_status_message = format!("Could not save replay: {error}");
                return;
            }
        };
        let seed = self
            .shell
            .app()
            .session()
            .map_or(0, |session| session.seed().value);
        let stem = crate::action_replay::storage::default_replay_stem(seed);
        let result = self.action_replay_directory().and_then(|replays_dir| {
            crate::action_replay::storage::save_replay(&replays_dir, &stem, &bytes)
        });
        match result {
            Ok(path) => {
                let file_name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{stem}.w2replay"));
                self.hotseat.selected_saved_replay = file_name.clone();
                self.refresh_saved_action_replays();
                self.hotseat.replay_status_message = format!("Saved replay: {file_name}");
            }
            Err(error) => {
                self.hotseat.replay_status_message = format!("Could not save replay: {error}");
            }
        }
    }

    pub(super) fn load_action_replay(&mut self, name: &str) {
        if self.hotseat.active.is_none() {
            self.hotseat.replay_status_message = "There is no active match.".to_owned();
            return;
        }
        let bytes = match self.action_replay_directory().and_then(|replays_dir| {
            crate::action_replay::storage::load_replay_bytes(&replays_dir, name)
        }) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.hotseat.replay_status_message = format!("Could not load {name}: {error}");
                self.refresh_saved_action_replays();
                return;
            }
        };
        let loaded = {
            let active = self.hotseat.active.as_mut().expect("active match checked");
            active.runtime.load_action_replay_bytes(bytes)
        };
        match loaded {
            Ok(()) => {
                self.hotseat.replay_status_message = format!("Loaded replay: {name}");
                self.hotseat.message.clear();
                if self
                    .action_replay_status()
                    .is_some_and(|status| status.viewing)
                {
                    self.cancel_game_controls();
                    self.hotseat.focus_results = false;
                }
                self.present_hotseat_audio();
            }
            Err(error) => {
                self.hotseat.replay_status_message = format!("Could not load {name}: {error}");
            }
        }
    }

    pub(super) fn draw_action_replay_world(&mut self, ui: &mut ui::Ui) {
        if let Some(active) = &mut self.hotseat.active {
            active.runtime.draw(ui);
        }
    }

    /// Visit only the installed runtime through its existing public contract.
    /// Keep the private UI/session/audio owner inside this module; scheduling
    /// and replay continuation remain explicit operations of the test caller.
    #[cfg(test)]
    pub(super) fn with_hotseat_test_runtime<R>(
        &mut self,
        visit: impl FnOnce(&mut dyn HotseatRuntime) -> R,
    ) -> Result<R, String> {
        let active = self
            .hotseat
            .active
            .as_mut()
            .ok_or("No actual hotseat runtime is installed.")?;
        if active.faulted {
            return Err(self.hotseat.message.clone());
        }
        Ok(visit(active.runtime.as_mut()))
    }

    #[cfg(test)]
    pub(super) fn advance_hotseat_test_ticks(&mut self, ticks: u32) -> Result<HotseatHud, String> {
        let active = self
            .hotseat
            .active
            .as_mut()
            .ok_or("No actual hotseat runtime is installed.")?;
        active.runtime.advance_test_ticks(ticks)?;
        if self.shell.app().session().is_none() {
            return Err("No actual hotseat session is installed.".to_owned());
        }
        self.present_hotseat_audio();
        self.publish_hotseat_snapshot();
        let active = self
            .hotseat
            .active
            .as_ref()
            .expect("active runtime retained");
        if active.faulted {
            return Err(self.hotseat.message.clone());
        }
        Ok(active.hud.clone())
    }

    pub(super) fn has_active_hotseat(&self) -> bool {
        self.hotseat.active.is_some()
    }

    /// Release a retained user-generated landscape after selecting an original
    /// indexed scene so later Start/rematch load ordinary data.
    pub(super) fn clear_retained_hotseat_landscape(&mut self) {
        if self.hotseat.active.is_none()
            && let Some(engine) = &mut self.hotseat.factory
        {
            engine.retained_landscape = None;
        }
    }

    pub(super) fn hotseat_input_context(&self) -> Option<InputContext> {
        let active = self.hotseat.active.as_ref()?;
        if self.shell.view() != View::Match || active.faulted {
            return None;
        }
        active.runtime.input_context()
    }

    pub(super) fn submit_hotseat_input(&mut self, command: InputCommand) -> bool {
        if let Some(active) = &mut self.hotseat.active {
            // worms2.exe refuses an unavailable control without any text, so
            // the reason stays out of the match status.
            if active.runtime.submit_input(command).is_err() {
                self.game_input.cancel();
                return false;
            }
            return true;
        }
        false
    }
    /// Connect the production engine once its supported profile is available.
    /// The ordinary executable installs no synthetic or partial-match substitute.
    pub fn install_hotseat_factory(&mut self) -> Result<(), String> {
        if self.hotseat.active.is_some() || self.hotseat.preparation.is_some() {
            return Err("Return to setup before replacing the match engine.".to_owned());
        }
        self.hotseat.factory = Some(HotseatEngine::default());
        Ok(())
    }

    pub(super) fn install_hotseat_landscape(
        &mut self,
        path: String,
        landscape: Arc<[u8]>,
    ) -> Result<(), String> {
        if self.hotseat.active.is_some() || self.hotseat.preparation.is_some() {
            return Err("Return to setup before replacing the match engine.".to_owned());
        }
        self.hotseat.factory = Some(HotseatEngine {
            retained_landscape: Some((path, landscape)),
        });
        Ok(())
    }

    fn prepare_hotseat(
        &mut self,
        draft: &MatchDraft,
        start_order: Option<crate::hotseat_match::StartOrderRequest>,
    ) -> Result<PreparedHotseat, String> {
        let proposal = self.prepare_roster_seed(draft, start_order.is_some())?;
        let engine = self.hotseat.factory.as_ref().ok_or(ENGINE_UNAVAILABLE)?;
        let prepared = crate::hotseat_match::NormalHotseatFactory::prepare(
            HotseatLaunch {
                new_seed: proposal.as_ref().map_or(0, |proposal| proposal.seed),
                start_order,
                setup: &self.shell,
                draft,
                data: self.source.as_ref(),
                scene: self.scene.as_deref(),
                resources: crate::hotseat_match::MatchResourceSelection {
                    landscape_path: self.scene_landscape_path.clone(),
                    sprite_archive_path: self.scene_sprite_archive_path.clone(),
                },
                choices: self.hotseat_options,
            },
            engine.landscape_for(&self.scene_landscape_path).as_deref(),
        )?;
        validate_hud(&prepared.runtime.hud(), draft)?;
        if let Some(proposal) = proposal {
            self.commit_roster_seed(proposal)?;
        }
        Ok(prepared)
    }

    pub(super) fn start_hotseat(&mut self) -> Result<(), String> {
        if self.shell.view() != View::Setup || self.worker.busy() {
            return Err("Finish loading and open local hotseat setup first.".to_owned());
        }
        let seed_text = self.shell.seed_text().to_owned();
        self.shell.edit_seed(&seed_text)?;
        if self.begin_hotseat_preparation(
            self.shell.app().draft().clone(),
            None,
            preparation::Kind::Start,
        )? {
            return Ok(());
        }
        let prepared = self.prepare_hotseat(&self.shell.app().draft().clone(), None)?;
        let session = self.shell.start_match(prepared.acceptance)?;
        self.begin_competition();
        self.activate_hotseat(session, prepared.runtime);
        Ok(())
    }

    /// Mission preparation uses the same normal runtime, frozen-session
    /// validator, replay wrapper and activation path. Its temporary CPU team
    /// must not enter persistent ordinary competition statistics.
    pub(super) fn activate_prepared_mission(
        &mut self,
        mut shell: Shell,
        runtime: crate::hotseat_match::NormalHotseatRuntime,
    ) -> Result<SessionId, String> {
        validate_hud(&runtime.hud(), shell.app().draft())?;
        let session = shell.start_match(runtime.core().acceptance)?;
        let id = session.id();
        self.shell = shell;
        self.hotseat.competition = competition::CompetitionUi::default();
        self.activate_hotseat(
            session,
            Box::new(crate::action_replay::ActionReplayRuntime::new(runtime)),
        );
        Ok(id)
    }

    /// A network match runs in a session-only Shell rebuilt from the host's
    /// shared Setup. The player's own Shell (their imported teams, schemes and
    /// draft) is returned for the multiplayer owner to restore afterwards.
    pub(super) fn activate_network_match(
        &mut self,
        mut shell: Shell,
        runtime: Box<dyn HotseatRuntime>,
        acceptance: ValidationAcceptance,
        victories: w2_app::round_series::OriginalVictoryTarget,
    ) -> Result<Shell, String> {
        validate_hud(&runtime.hud(), shell.app().draft())?;
        let session = shell.start_match(acceptance)?;
        let previous = std::mem::replace(&mut self.shell, shell);
        self.hotseat.competition = competition::CompetitionUi::default();
        self.activate_hotseat(session, runtime);
        // The confirmed offer's target, never this player's local Setup
        // slider: every peer freezes the same series rules (#33).
        if let Some(active) = &mut self.hotseat.active {
            active.local_victory_target = Some(victories);
        }
        Ok(previous)
    }

    fn activate_hotseat(&mut self, session: FrozenSession, mut runtime: Box<dyn HotseatRuntime>) {
        self.stop_hotseat();
        self.worker.cancel();
        self.stop_speech_preview();
        self.hotseat.rematch_seed = session.seed().value.to_string();
        self.hotseat.announced_turn = None;
        self.hotseat.turn_notice.clear();
        self.hotseat.message.clear();
        self.hotseat.replay_status_message.clear();
        self.hotseat.saved_replays_loaded = false;
        self.hotseat.focus_results = false;
        if self.frontend_attract_active() {
            runtime.set_frontend_demo_limit(600);
        }
        runtime.activated(session.id());
        // 42bd87 stops the frontend CD at Start: the menu loop never carries
        // into the battle, even when the battle playlist is empty or silent.
        self.audio.stop(AudioChannel::Music);
        self.menu.audio.music_on = false;
        match self.original_match_music(session.id()) {
            Ok(Some(playlist)) => runtime.configure_music(playlist),
            Ok(None) => {}
            Err(error) => self.audio_message = format!("Game music is silent: {error}"),
        }
        let local_victory_target = (!self.mission_active()
            && !self.multiplayer.in_match()
            && !self.frontend_attract_active())
        .then(|| {
            // The first launch freezes the slider. Subsequent rounds borrow
            // the accepted series policy even if an unrelated draft changes.
            self.shell
                .app()
                .round_series()
                .and_then(|series| series.scoring().normal_target())
                .unwrap_or(self.hotseat.victory_target)
        });
        self.hotseat.active = Some(ActiveMatch {
            local_victory_target,
            id: session.id(),
            hud: runtime.hud(),
            runtime,
            result: None,
            faulted: false,
            cues: CommittedCueAudio::default(),
            replay_cues: false,
            captions: super::match_ui::CaptionLog::new(session.id()),
            audio_pause: MatchAudioPause::default(),
            music: None,
        });
    }

    pub(super) fn capture_hotseat_input(
        &mut self,
        ctx: &ui::Context,
        input: &mut ui::RawInput,
    ) -> bool {
        let Some(active) = &mut self.hotseat.active else {
            return false;
        };
        if (self.shell.view() == View::Match
            || active
                .runtime
                .action_replay_status()
                .is_some_and(|status| status.viewing))
            && !active.faulted
        {
            active.runtime.presentation_focus(
                input.focused
                    && !input
                        .viewports
                        .values()
                        .any(|viewport| viewport.minimized == Some(true)),
            );
            if !super::match_ui::match_menu_is_open(ctx, active.id) {
                active.runtime.capture_input(ctx, input);
            }
        }
        true
    }

    pub(super) fn hotseat_logic(&mut self, ctx: &ui::Context) {
        self.poll_hotseat_preparation(ctx);
        let input_available = ctx.input(|input| {
            input.focused
                && input.viewport().focused != Some(false)
                && input.viewport().minimized != Some(true)
                && input.viewport().visible() != Some(false)
        });
        if !input_available || self.graphics_lost.load(Ordering::Relaxed) {
            self.cancel_game_controls();
        }
        let Some(active) = &mut self.hotseat.active else {
            return;
        };
        let reviewing = active
            .runtime
            .action_replay_status()
            .is_some_and(|status| status.viewing);
        if (self.shell.view() != View::Match && !reviewing) || active.faulted {
            return;
        }
        if self.graphics_lost.swap(false, Ordering::Relaxed) {
            active.runtime.graphics_unavailable();
        }
        active.runtime.logic(ctx);
        self.present_hotseat_audio();
        //Results and live-turn publication belong to the frozen live owner.
        //An isolated review can end here, but never reports another result.
        if reviewing {
            return;
        }
        self.publish_hotseat_snapshot();
    }

    /// Publish the live owner's existing snapshot without sampling host time.
    pub(super) fn publish_hotseat_snapshot(&mut self) {
        let Some(active) = self.hotseat.active.as_mut() else {
            return;
        };
        if self.shell.view() != View::Match
            || active.faulted
            || active
                .runtime
                .action_replay_status()
                .is_some_and(|status| status.viewing)
        {
            return;
        }
        let hud = active.runtime.hud();
        let Some(session) = self.shell.app().session() else {
            return;
        };
        if let Err(error) = validate_hud(&hud, session.draft()) {
            active.faulted = true;
            self.hotseat.message = error;
            return;
        }
        active.hud = hud;
        if let Some(notice) = &active.hud.turn_notice
            && self.hotseat.announced_turn != Some(notice.revision)
        {
            self.hotseat.announced_turn = Some(notice.revision);
            self.hotseat.turn_notice.clone_from(&notice.text);
        }
        if let Some(result) = active.runtime.result() {
            if let HotseatOutcome::Winner(winner) = result.outcome
                && !active.hud.teams.iter().any(|team| team.id == winner)
            {
                active.faulted = true;
                self.hotseat.message =
                    "The match result does not match your selected teams.".to_owned();
                return;
            }
            let outcome = match result.outcome {
                HotseatOutcome::Winner(team) => w2_app::round_series::RoundOutcome::Winner(team),
                HotseatOutcome::Draw => w2_app::round_series::RoundOutcome::Draw,
            };
            let terminal_health = active
                .hud
                .teams
                .iter()
                .map(|team| w2_app::round_series::TeamRoundHealth {
                    team: team.id,
                    remaining: team.health,
                })
                .collect::<Vec<_>>();
            let competition_health = active.runtime.terminal_worm_health();
            let statistics = active.runtime.terminal_statistics();
            let report = active.runtime.terminal_report();
            let inventories = active.runtime.terminal_inventory();
            let outcome_health = active.runtime.terminal_outcome_health();
            let retain = self.shell.finish_round_report(
                active.id,
                MatchResult {
                    report: result.report,
                },
                outcome,
                w2_app::round_series::TerminalRoundObservation {
                    health: &terminal_health,
                    statistics: statistics.as_deref(),
                    forced_draw: active.runtime.terminal_forced_draw(),
                    series_rules: match (
                        active.runtime.terminal_series_rules(),
                        active.local_victory_target,
                    ) {
                        (
                            Some(w2_app::round_series::OriginalSeriesRules::DefaultTwoWins),
                            Some(target),
                        ) => Some(w2_app::round_series::OriginalSeriesRules::normal(target)),
                        (rules, _) => rules,
                    },
                    inventories: inventories.as_deref(),
                    outcome_health: outcome_health.as_deref(),
                },
                report.as_ref(),
            );
            match retain {
                Ok(()) => {
                    active.result = Some(result);
                    self.hotseat.focus_results = true;
                    let series_winner = self
                        .shell
                        .app()
                        .round_series()
                        .and_then(|series| series.scoring().winner());
                    let id = active.id;
                    let mut music = active.runtime.results_music_track(series_winner);
                    if self.mission_active() {
                        self.observe_mission_terminal();
                        music = self.mission_result_music();
                    } else {
                        self.observe_competition(competition_health);
                    }
                    if let Some((track, repeat)) = music {
                        self.hotseat.results_music = Some((id, track, repeat));
                    }
                }
                Err(error) => {
                    active.faulted = true;
                    self.hotseat.message = error.to_string();
                }
            }
        }
    }

    pub(super) fn hotseat_cheat_codes_enabled(&self) -> bool {
        self.hotseat.active.as_ref().is_some_and(|active| {
            self.shell.view() == View::Match
                && !active.faulted
                && active.runtime.cheat_codes_enabled()
        })
    }

    /// Modern controls only: select a spent Ninja Rope again, as the player
    /// would from the weapon menu, so the next Aim or Fire press uses it.
    pub(super) fn reselect_spent_rope(&mut self) {
        if self.shell.view() != View::Match {
            return;
        }
        if let Some(active) = &mut self.hotseat.active
            && !active.faulted
            && let Some(rope) = active.runtime.spent_rope()
        {
            let _ = active.runtime.action(HotseatAction::SelectWeapon(rope));
        }
    }

    pub(super) fn hotseat_action(&mut self, action: HotseatAction) {
        let Some(active) = &mut self.hotseat.active else {
            return;
        };
        if self.shell.view() != View::Match || active.faulted {
            return;
        }
        self.hotseat.message = active.runtime.action(action).err().unwrap_or_default();
        self.present_hotseat_audio();
    }

    pub(in crate::desktop) fn hotseat_captions(&self) -> Option<&super::match_ui::CaptionLog> {
        self.hotseat.active.as_ref().map(|active| &active.captions)
    }

    pub(super) fn present_hotseat_audio(&mut self) {
        if let Some((session, track, repeat)) = self.hotseat.results_music.take()
            && self
                .hotseat
                .active
                .as_ref()
                .is_some_and(|active| active.id == session && active.result.is_some())
        {
            match self.original_results_music(session, track, repeat) {
                Ok(Some(music)) => {
                    if let Some(active) = &mut self.hotseat.active {
                        active.runtime.configure_music(music);
                    }
                }
                Ok(None) => {}
                Err(error) => self.audio_message = format!("Results music is silent: {error}"),
            }
        }
        let bank_resolver = self.bank_panel.audio_resolver();
        let reopened = std::mem::take(&mut self.audio_reopened);
        let Some(active) = &mut self.hotseat.active else {
            return;
        };
        //Live and replay cues share the one original voice pool, so each side
        //starts from a silent owner. Crowd and envelope loops re-synchronize
        //from their next snapshot. Stopping resets the bank resolver too.
        let replay_cues = active
            .runtime
            .action_replay_status()
            .is_some_and(|status| status.viewing);
        if replay_cues != active.replay_cues {
            active.replay_cues = replay_cues;
            active.cues.stop(&mut self.audio);
        }
        active.cues.set_bank_resolver(bank_resolver);
        active
            .audio_pause
            .apply(&mut self.audio, active.runtime.audio_paused());
        active.runtime.drain_descriptions(&mut |commit| {
            if commit.belongs_to_session(active.id)
                && self
                    .source
                    .as_ref()
                    .is_some_and(|source| commit.belongs_to_source(source))
            {
                active.captions.observe(commit);
            }
        });
        active.runtime.drain_audio(&mut |commit| {
            if !commit.belongs_to_session(active.id)
                || !self
                    .source
                    .as_ref()
                    .is_some_and(|source| commit.belongs_to_source(source))
            {
                self.audio_message =
                    "The audio commit belongs to a different session or game data.".to_owned();
                return;
            }
            for result in active.cues.present(&mut self.audio, commit) {
                match result {
                    Ok(played) => self.bank_panel.note_match_audio(&played),
                    Err(error) => {
                        self.bank_panel.note_match_audio_failure(&error);
                        self.audio_message = error;
                    }
                }
            }
        });
        if let (Some((tick, gain)), Some(source)) =
            (active.runtime.crowd_gain(), self.source.as_ref())
        {
            for result in active
                .cues
                .synchronize_crowd(&mut self.audio, source, tick, gain)
            {
                if let Err(error) = result {
                    self.audio_message = error;
                }
            }
        }
        if let Some(mut music) = active.runtime.take_music() {
            if self
                .source
                .as_ref()
                .is_some_and(|source| music.belongs_to(active.id, source))
            {
                match music.start(&mut self.audio) {
                    Ok(true) => active.music = Some(music), // Service prepares before replacing prior Music.
                    Ok(false) => {
                        self.audio_message =
                            "The supplied playlist has no open current track.".to_owned()
                    }
                    Err(error) => {
                        //42ab50 still advances after an unplayable track: keep the
                        //playlist so the next turn-start poll can try its successor.
                        self.audio_message = format!("Game music track is silent: {error}");
                        active.music = Some(music);
                    }
                }
            } else {
                self.audio_message =
                    "The playlist belongs to a different session or game data.".to_owned();
            }
        }
        // A reopened device has no music voice: the playlist moves on now
        // rather than at the next turn start.
        if (active.runtime.music_status_requested()
            || active
                .music
                .as_ref()
                .is_some_and(SourceMusicPlaylist::frontend_poll_requested)
            || reopened)
            && let Some(music) = &mut active.music
            && let Err(error) = music.observe_status(&mut self.audio)
        {
            self.audio_message = error;
        }
    }

    pub(super) fn rematch_hotseat(&mut self, reuse: bool) -> Result<(), String> {
        if self.multiplayer.in_match() {
            return Err(
                "In a network game the host starts the next match from the lobby.".to_owned(),
            );
        }
        if self.mission_active() {
            return Err(
                "Use mission Retry or Next mission; ordinary rematch cannot replace mission rules."
                    .to_owned(),
            );
        }
        if self.shell.view() != View::Results {
            return Err("Finish the current match before starting a rematch.".to_owned());
        }
        self.shell
            .app()
            .round_series()
            .ok_or("The completed round history is unavailable.")?
            .continuation_allowed()
            .string_err()?;
        let requested = if reuse {
            Some(
                self.shell
                    .app()
                    .session()
                    .ok_or("The completed session is absent.")?
                    .seed()
                    .value,
            )
        } else if self.hotseat.rematch_seed.trim().is_empty() {
            None
        } else {
            Some(
                self.hotseat
                    .rematch_seed
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| {
                        "Enter a decimal rematch seed from 0 through 4294967295.".to_owned()
                    })?,
            )
        };
        let mut draft = self.shell.app().draft().clone();
        draft.seed = requested;
        //The seed value does not affect continuation's retained permutation/index.
        let order = crate::hotseat_match::StartOrderRequest::for_rematch(
            self.shell
                .app()
                .round_series()
                .ok_or("The completed roster history is unavailable.")?,
            reuse,
        );
        if self.begin_hotseat_preparation(
            draft.clone(),
            Some(order),
            preparation::Kind::Rematch { reuse, requested },
        )? {
            return Ok(());
        }
        // Prepare before changing AppState: a load/validation failure keeps results.
        let prepared = self.prepare_hotseat(&draft, Some(order))?;
        let seed = prepared.acceptance.seed.value;
        if requested.is_some_and(|requested| seed != requested) {
            return Err("The prepared rematch changed your requested seed.".to_owned());
        }
        let choice = if reuse {
            RematchSeed::ReuseResolved
        } else {
            RematchSeed::Explicit(seed)
        };
        let session = self
            .shell
            .continue_round(choice, prepared.acceptance)
            .string_err()?;
        self.activate_hotseat(session, prepared.runtime);
        Ok(())
    }

    pub(super) fn stop_hotseat(&mut self) {
        self.cancel_hotseat_preparation();
        self.hotseat.focus_start |= self.hotseat.active.is_some();
        self.cancel_game_controls();
        self.notify_hotseat_removal();
        // A faulted match leaves its error here; it must not greet the next
        // Setup as if the next Start had failed (#95).
        if self.hotseat.active.take().is_some() {
            self.hotseat.message.clear();
        }
        self.hotseat.announced_turn = None;
        self.hotseat.turn_notice.clear();
        self.hotseat.replay_status_message.clear();
        self.hotseat.saved_replays_loaded = false;
    }

    fn notify_hotseat_removal(&mut self) {
        // An ActiveMatch exists only after a successful app start/rematch.
        let Some(active) = &mut self.hotseat.active else {
            return;
        };
        let outgoing = active.runtime.removing(active.id);
        active.cues.stop(&mut self.audio);
        if let Some(mut music) = active.music.take() {
            music.stop(&mut self.audio);
        }
        active.audio_pause.release(&mut self.audio);
        if let Some(mut outgoing) = outgoing {
            self.release_audio_scope(&mut outgoing.cues, &mut outgoing.playlist);
        }
    }
}
