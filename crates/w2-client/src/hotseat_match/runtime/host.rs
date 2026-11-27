//! Desktop host adapter for the retained fixed-step runtime.

use super::*;

/// Wall-clock catch-up ceiling inside one desktop `logic` pump after the first
/// committed tick. Leaves headroom for presentation so heavy ticks (such as CPU
/// planning) do not stack multiple simulation ticks into one frame callback;
/// deterministic step rules and replays are unaffected (`CpuSearchPolicy`
/// permits pausing between committed visits).
const MAX_PUMP_WALL_BUDGET: Duration = Duration::from_millis(4);

impl HotseatRuntime for NormalHotseatRuntime {
    fn presentation_effect(&mut self, words: [u32; 5]) {
        //The targeting-cursor clicks' presentation-only queue, bounded per
        //committed visit; a muted or absent audio owner records nothing.
        if self.audio_projection.is_some() && self.cursor_effects.len() < 64 {
            self.cursor_effects.push(words);
        }
    }
    #[cfg(test)]
    fn advance_test_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        self.advance_ticks(ticks)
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
        Ok((
            self.canonical_projection()?,
            self.accepted_commands().to_vec(),
        ))
    }
    fn activated(&mut self, session: SessionId) {
        // Worker preparation and time spent awaiting adoption are not gameplay
        // debt. Activation starts the same fixed-step clock at zero.
        self.origin = Instant::now();
        self.last_sample = Duration::ZERO;
        self.elapsed_debt = Duration::ZERO;
        if let Some(projection) = &mut self.audio_projection {
            projection.activate(session);
        }
        self.audio_commits.clear();
        self.description_commits.clear();
    }
    fn drain_descriptions(
        &mut self,
        present: &mut dyn FnMut(&crate::cue_audio::producer::MatchDescriptionCommit),
    ) {
        for commit in self.description_commits.drain(..) {
            present(&commit);
        }
    }
    fn drain_audio(&mut self, present: &mut dyn FnMut(&MovementAudioCommit)) {
        for commit in self.audio_commits.drain(..) {
            present(&commit);
        }
    }
    fn crowd_gain(&self) -> Option<(w2_sim::TickIndex, i32)> {
        Some((
            self.core.movement().next_tick(),
            self.presentation.crowd_volume(),
        ))
    }
    fn audio_paused(&self) -> Option<bool> {
        self.audio_projection.as_ref().map(|_| self.paused())
    }
    fn configure_music(&mut self, playlist: crate::cue_audio::music::SourceMusicPlaylist) {
        self.music = Some(playlist);
    }
    fn take_music(&mut self) -> Option<crate::cue_audio::music::SourceMusicPlaylist> {
        self.music.take()
    }
    fn music_status_requested(&mut self) -> bool {
        core::mem::take(&mut self.music_status_pending)
    }
    fn presentation_focus(&mut self, focused: bool) {
        if self.fault.is_none() {
            self.sample(self.origin.elapsed());
            if !focused
                && self.available
                && let Err(error) = self.accept(AcceptedMatchAction::Input(GameInput::Cancel), None)
            {
                self.fault = Some(error);
            }
        }
        self.available = focused;
        self.presentation.snap_motion();
    }
    fn input_context(&self) -> Option<InputContext> {
        Some(self.input_context())
    }
    fn committed_tick(&self) -> Option<u64> {
        Some(self.core.movement().next_tick().0)
    }
    fn set_frontend_demo_limit(&mut self, seconds: u16) {
        self.frontend_demo_seconds = seconds;
    }
    fn frontend_demo_expired(&self) -> bool {
        NormalHotseatRuntime::frontend_demo_expired(self)
    }

    fn submit_input(&mut self, command: InputCommand) -> Result<(), String> {
        self.submit_input(command)
    }
    fn capture_input(&mut self, _: &ui::Context, _: &mut ui::RawInput) {}
    fn logic(&mut self, ctx: &ui::Context) {
        // A failed host transaction remains stopped until this runtime is
        // discarded. Sampling first would retry environment admissions/RNG on
        // every frame even though the original failure is still displayed.
        if self.fault.is_some() {
            return;
        }
        self.sample(self.origin.elapsed());
        if self.paused() || !self.audio_commits.is_empty() {
            if let Err(error) = self.environment_without_work() {
                self.fault = Some(error);
            }
            //Base visits can update follow even when work is paused. Cut the
            //resulting view after those visits, before painting or resuming.
            self.presentation
                .sample_motion(self.elapsed_debt, STEP_INTERVAL, self.paused());
            return;
        }
        let pump_start = Instant::now();
        for step in 0..MAX_STEPS_PER_PUMP {
            if self.elapsed_debt < STEP_INTERVAL {
                break;
            }
            // Never stack additional catch-up ticks onto a frame callback that
            // already spent its simulation headroom (e.g. a CPU planning tick).
            // Always commit at least one due tick (`step == 0`) so slow hosts
            // keep making forward progress; remaining debt drains next frame.
            if step > 0 && pump_start.elapsed() >= MAX_PUMP_WALL_BUDGET {
                break;
            }
            match self.advance_ticks_inner(1, false) {
                Ok(1) => {
                    self.elapsed_debt -= STEP_INTERVAL;
                    if self.presentation_replay_owned && self.action_history.has_automatic_request()
                    {
                        break;
                    }
                }
                Ok(_) => break,
                Err(error) => {
                    self.fault = Some(error);
                    break;
                }
            }
        }
        self.presentation.sample_motion(
            self.elapsed_debt,
            STEP_INTERVAL,
            self.paused() || self.core.turn.phase == TurnPhase::Complete,
        );
        if self.fault.is_none() && self.core.turn.phase != TurnPhase::Complete {
            ctx.request_repaint_after(if self.elapsed_debt >= STEP_INTERVAL {
                Duration::ZERO
            } else {
                self.presentation.redraw_interval()
            });
        }
    }
    fn draw_status(&mut self, ui: &mut ui::Ui) {
        let _ = self.presentation.draw_status(ui, &self.core);
    }
    fn draw_match_menu_marker(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.presentation.draw_match_menu_marker(painter, position)
    }
    fn draw(&mut self, ui: &mut ui::Ui) {
        if let Some(error) = &self.fault {
            ui.add(ui::Label::new(error).wrap());
        }
        self.presentation
            .target_input_enabled(!self.paused() && !self.presentation.classic_overlay_open);
        let clock = self.clock_state();
        match self.presentation.draw_with_clock(ui, &self.core, clock) {
            Ok(Some(point)) => {
                let result = self.action_clicked_target(point);
                //412e49 skips CursorSelect53 for Girder/Teleport. Failed
                //clicked placement keeps WarningBeep54 and submits no target.
                let silent_success = self
                    .core
                    .turn
                    .active
                    .map(crate::hotseat_match::controls::physical_slot)
                    .and_then(|slot| self.core.controls.selected_profile(slot))
                    .is_some_and(|index| {
                        matches!(self.core.configuration.weapons[index].id.value(), 27 | 32)
                    });
                if self.audio_projection.is_some() && (result.is_err() || !silent_success) {
                    self.cursor_effects.push([
                        if result.is_ok() { 0x53 } else { 0x54 },
                        8,
                        0x10000,
                        0x10000,
                        0,
                    ]);
                }
                self.presentation
                    .target_feedback(result.err().unwrap_or_default());
            }
            Ok(None) => {}
            Err(error) => {
                self.fault = Some(error);
                self.graphics_unavailable();
            }
        }
        if let Some(error) = self.presentation.take_target_map_error() {
            if self.audio_projection.is_some() {
                self.cursor_effects.push([0x54, 8, 0x10000, 0x10000, 0]);
            }
            self.presentation.target_feedback(error);
        }
        if let Some(weapon) = self.presentation.take_target_reselect() {
            let result = self.action(HotseatAction::SelectWeapon(weapon));
            self.presentation
                .target_feedback(result.err().unwrap_or_default());
        }
        self.presentation.frame_time(self.origin.elapsed());
        if let Some(direction) = self.presentation.take_strike_direction() {
            let result = self.action(HotseatAction::SetStrikeDirection(direction));
            self.presentation
                .target_feedback(result.err().unwrap_or_default());
        }
        if let Some(variant) = self.presentation.take_girder_variant() {
            let result = self.action(HotseatAction::SetGirderVariant(variant));
            self.presentation
                .target_feedback(result.err().unwrap_or_default());
        }
    }
    fn graphics_unavailable(&mut self) {
        self.sample(self.origin.elapsed());
        self.graphics_failed = true;
    }
    fn hud(&self) -> HotseatHud {
        self.hud()
    }
    fn weapon_icon(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        self.core.resources.match_ui_art.icon(weapon)
    }
    fn weapon_icon_variant(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
        highlighted: bool,
    ) -> Option<(&crate::preview::PreviewImage, [u8; 32])> {
        self.core
            .resources
            .match_ui_art
            .icon_variant(weapon, highlighted)
    }
    fn paint_weapon_palette_text(
        &self,
        painter: &ui::Painter,
        selector: u8,
        text: &[u8],
        origin: ui::Pos2,
        scale: f32,
    ) -> Result<ui::Rect, String> {
        let art = &self.core.resources.match_ui_art;
        let font = art
            .clock_font(selector)
            .or_else(|| {
                self.core
                    .resources
                    .team_label_styles
                    .style(selector)
                    .map(|style| style.bitmap())
            })
            .ok_or_else(|| {
                art.clock_font_diagnostic(selector)
                    .unwrap_or("Original palette font unavailable.")
                    .to_owned()
            })?;
        let run = font.layout(text, [0, 0]).map_err(str::to_owned)?;
        font.paint_scaled(
            painter,
            selector,
            text,
            origin + ui::vec2(run.width as f32, run.height as f32) * scale / 2.0,
            scale,
        )
        .map_err(str::to_owned)
    }
    fn weapon_icon_diagnostic(
        &self,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> Option<&str> {
        self.core.resources.match_ui_art.diagnostic(weapon)
    }
    fn weapon_delay(&self, weapon: w2_formats::game_weapon_dispatch::GameWeaponId) -> Option<i32> {
        let (team, _) = self.core.turn.active?;
        self.core
            .controls
            .weapon_delay(weapon, usize::from(team - 1))
    }
    fn action(&mut self, action: HotseatAction) -> Result<(), String> {
        self.action(action)
    }
    fn cheat_codes_enabled(&self) -> bool {
        self.core.cheat_codes_available()
    }
    fn classic_view(&mut self, shortcut: crate::desktop::Shortcut) -> Result<(), String> {
        match shortcut {
            crate::desktop::Shortcut::CenterWorm => {
                self.presentation.center_on_active_worm(&self.core)
            }
            // Detail is fixed at the maximum; a saved or replayed press is inert.
            crate::desktop::Shortcut::CycleDetail => Ok(()),
            _ => Err("This is not a match camera command.".into()),
        }
    }
    fn classic_overlay_changed(&mut self, open: bool) {
        self.presentation.classic_overlay_open = open;
    }
    fn weapon_palette_changed(&mut self, open: bool) {
        self.presentation.weapon_palette_changed(&self.core, open);
    }
    fn weapon_palette_fraction(&self) -> Option<i32> {
        Some(self.presentation.weapon_palette_fraction())
    }
    fn draw_weapon_palette_pointer(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        self.presentation
            .draw_weapon_palette_pointer(painter, position)
    }

    fn classic_direction_available(&self) -> bool {
        // 412b17: Left/Right adjust strike direction or Girder rotation only
        // while the target cursor (TEAM+d8) is open during an active aiming
        // window with stock remaining. Otherwise Left/Right walk the worm
        // (including during Retreat after firing a strike or Girder).
        if self.paused() || self.core.turn.phase != TurnPhase::Active {
            return false;
        }
        let Some(slot) = self.core.turn.active.map(physical_slot) else {
            return false;
        };
        if self.core.controls.shooting[slot].phase != w2_sim::hotseat_match::ShotPhase::Aiming
            || !self.core.controls.terrain_tools[slot].can_change_weapon()
        {
            return false;
        }
        self.selection_before(None)
            .ok()
            .flatten()
            .is_some_and(|selected| {
                let weapon = self.core.configuration.weapons[selected];
                self.core.controls.ammunition[selected][slot / 8] != 0
                    && (weapon.id.value() == 27
                        || weapon
                            .strike
                            .is_some_and(|strike| strike.carrier.horizontal_percent != 0))
                    && self
                        .presentation
                        .target_cursor_armed_for(&self.core, weapon.id)
            })
    }
    fn results_music_track(&self, _series_winner: Option<w2_app::TeamId>) -> Option<(u8, bool)> {
        //All-local hotseat has no individual network-machine winner: the
        //original47e700 non-owned context uses ambient track11 with repeat1.
        Some((11, true))
    }
    fn terminal_report(&self) -> Option<w2_app::round_series::results::RoundReport> {
        if self.core.turn.phase != TurnPhase::Complete || self.fault.is_some() {
            return None;
        }
        self.core.results_report()
    }
    fn terminal_statistics(&self) -> Option<Vec<w2_app::round_series::WormRoundDamage>> {
        if self.core.turn.phase != TurnPhase::Complete || self.fault.is_some() {
            return None;
        }
        self.core
            .round_statistics
            .snapshot(&self.core.configuration)
    }
    fn terminal_worm_health(
        &self,
    ) -> Option<Vec<crate::round_series::competition::WormCompetitionHealth>> {
        if self.fault.is_some()
            || self.core.turn.phase != TurnPhase::Complete
            || self.core.turn.outcome.is_none()
        {
            return None;
        }
        let roster = self.core.roster();
        let mut rows = Vec::new();
        for (team, configured) in self.core.configuration.teams.iter().enumerate() {
            for worm in 0..self.core.configuration.roster.counts[team] {
                let slot = team * 8 + usize::from(worm);
                rows.push(crate::round_series::competition::WormCompetitionHealth {
                    team: configured.app_id,
                    worm: worm + 1,
                    remaining: roster.worms()[slot].map_or(0, |worm| worm.health),
                });
            }
        }
        Some(rows)
    }
    fn terminal_inventory(&self) -> Option<Vec<w2_app::round_series::TeamRoundInventory>> {
        if self.fault.is_some()
            || self.core.turn.phase != TurnPhase::Complete
            || self.core.turn.outcome.is_none()
        {
            return None;
        }
        let bytes = super::super::controls::inventory::carryover::terminal_bytes(
            &self.core.controls.ammunition,
            &self.core.configuration.weapons,
            &self.core.configuration.initial_inventories,
        )
        .ok()?;
        Some(
            self.core
                .configuration
                .teams
                .iter()
                .zip(bytes)
                .map(|(team, bytes)| w2_app::round_series::TeamRoundInventory {
                    team: team.app_id,
                    bytes,
                })
                .collect(),
        )
    }
    fn terminal_outcome_health(&self) -> Option<Vec<w2_app::round_series::TeamRoundHealth>> {
        if self.fault.is_some()
            || self.core.turn.phase != TurnPhase::Complete
            || self.core.turn.outcome.is_none()
        {
            return None;
        }
        let queries = super::super::controls::inventory::utility::controller_team_health(
            &self.core.roster(),
            &self.core.controls.surrendered,
        );
        Some(
            self.core
                .configuration
                .teams
                .iter()
                .zip(queries)
                .map(|(team, remaining)| w2_app::round_series::TeamRoundHealth {
                    team: team.app_id,
                    remaining,
                })
                .collect(),
        )
    }
    fn terminal_forced_draw(&self) -> bool {
        self.core.forced_draw()
    }
    fn draw_request_available(&self) -> bool {
        self.fault.is_none() && self.core.draw_request_available()
    }
    fn sudden_death_request_available(&self) -> bool {
        self.fault.is_none() && self.core.sudden_death_request_available()
    }
    fn manual_worm_selection_available(&self) -> bool {
        NormalHotseatRuntime::manual_worm_selection_available(self)
    }
    fn spent_rope(&self) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        NormalHotseatRuntime::spent_rope(self)
    }
    fn match_menu_changed(&mut self, open: bool) -> Result<(), String> {
        self.change_match_menu(open)
    }
    fn terminal_series_rules(&self) -> Option<w2_app::round_series::OriginalSeriesRules> {
        //43b8f0 query7d2 exposes controller498; cached43aa40 sets it only
        //after settled living-team count<2.446a60 maps that terminal flag to
        //STATmode3 for BOTH winner and all-dead draw. Ordinary GAMEc51 is2;
        //475108 explicitly stores1 before launching a mission. The trusted
        //mission constructor binds that distinct threshold, never OPT/WEP.
        (self.fault.is_none()
            && self.core.turn.phase == TurnPhase::Complete
            && self.core.turn.outcome.is_some())
        .then_some(
            if self.core.configuration.match_menu_scope == super::super::MatchMenuScope::Mission {
                w2_app::round_series::OriginalSeriesRules::MissionOneWin
            } else {
                w2_app::round_series::OriginalSeriesRules::DefaultTwoWins
            },
        )
    }
    fn result(&self) -> Option<HotseatResult> {
        let outcome = match self.core.turn.outcome? {
            TurnOutcome::Winner(team) => {
                HotseatOutcome::Winner(self.core.configuration.teams[usize::from(team - 1)].app_id)
            }
            TurnOutcome::Draw => HotseatOutcome::Draw,
        };
        Some(HotseatResult {
            report: ReportId(self.core.movement().next_tick().0),
            outcome,
            summary: match outcome {
                HotseatOutcome::Draw => "The match is a draw.".to_owned(),
                HotseatOutcome::Winner(id) => format!(
                    "{} wins.",
                    String::from_utf8_lossy(
                        &self
                            .core
                            .configuration
                            .teams
                            .iter()
                            .find(|team| team.app_id == id)
                            .expect("authoritative winning team")
                            .name
                    )
                ),
            },
        })
    }
}
