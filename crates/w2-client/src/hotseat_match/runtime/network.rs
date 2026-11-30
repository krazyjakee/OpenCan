//! Session adapter into the existing checked normal input/replay boundary.
use super::*;

impl NormalHotseatRuntime {
    ///Per-view45bd70 policy only; never enters checkpoints or canonical words.
    pub(crate) fn network_stock_visibility(&mut self, visible: [bool; 6]) {
        self.presentation.set_stock_visibility(visible);
    }

    /// Bind the same source-qualified commit producer used by the offline
    /// factory. Network preparation alone has no filesystem owner; adoption
    /// and recovery supply the already checked local source explicitly.
    pub(crate) fn network_bind_source(
        &mut self,
        source: std::sync::Arc<w2_assets::NativeDirectory>,
    ) -> Result<(), String> {
        use crate::cue_audio::{
            ActorAudioIdentity,
            producer::{ActorBankBinding, MovementAudioProjection},
        };
        let mut bindings = Vec::new();
        for team in &self.core.configuration.teams {
            for worm in 1..=self.core.configuration.roster.counts[usize::from(team.raw_team - 1)] {
                bindings.push(ActorBankBinding::from_bank(
                    ActorAudioIdentity {
                        team: u32::from(team.raw_team),
                        worm: u32::from(worm),
                    },
                    &team.bank,
                )?);
            }
        }
        self.audio_projection = Some(MovementAudioProjection::new(
            w2_app::SessionId(0),
            self.core.movement(),
            source,
            bindings,
        )?);
        self.audio_commits.clear();
        self.description_commits.clear();
        Ok(())
    }

    pub(crate) fn network_bind_view(&mut self) {
        self.presentation.bind_network_view();
    }

    /// Update presentation-only interpolation fraction for lockstep network play.
    pub(crate) fn network_sample_motion(
        &mut self,
        debt: std::time::Duration,
        interval: std::time::Duration,
        paused: bool,
    ) {
        self.presentation.sample_motion(debt, interval, paused);
    }
    pub(crate) fn network_draw_readonly(
        &mut self,
        ui: &mut w2_ui::Ui,
        display_elapsed: std::time::Duration,
    ) -> Result<(), String> {
        self.presentation.network_view_elapsed(display_elapsed)?;
        self.presentation.target_input_enabled(false);
        let clock = self.clock_state();
        let _ = self.presentation.draw_with_clock(ui, &self.core, clock)?;
        // Legacy renderer preferences may emit these UI requests. They never
        // become gameplay unless the session's explicit command channel admits
        // a typed action; rendering itself owns no accepted input or BASE visit.
        let _ = self.presentation.take_strike_direction();
        let _ = self.presentation.take_girder_variant();
        let _ = self.presentation.take_target_reselect();
        if let Some(error) = self.presentation.take_target_map_error() {
            self.presentation.target_feedback(error);
        }
        Ok(())
    }
    /// Draw the shared view and return the local player's targeting
    /// proposals as typed actions. Nothing is admitted here: the caller sends
    /// them through the session, and every peer admits them in tick order.
    pub(crate) fn network_draw_proposals(
        &mut self,
        ui: &mut w2_ui::Ui,
        display_elapsed: std::time::Duration,
        targeting: bool,
    ) -> Result<Vec<HotseatAction>, String> {
        self.presentation.network_view_elapsed(display_elapsed)?;
        self.presentation
            .target_input_enabled(targeting && !self.presentation.classic_overlay_open);
        let clock = self.clock_state();
        let mut proposals = Vec::new();
        if let Some(point) = self.presentation.draw_with_clock(ui, &self.core, clock)? {
            match self.clicked_target_request(point) {
                Ok(request) => {
                    proposals.push(HotseatAction::SetTarget(request));
                    if self.clicked_target_fires() {
                        proposals.extend([HotseatAction::BeginCharge, HotseatAction::ReleaseFire]);
                    }
                }
                Err(error) => self.presentation.target_feedback(error),
            }
        }
        let direction = self.presentation.take_strike_direction();
        let variant = self.presentation.take_girder_variant();
        let reselect = self.presentation.take_target_reselect();
        if let Some(error) = self.presentation.take_target_map_error() {
            self.presentation.target_feedback(error);
        }
        if targeting {
            proposals.extend(direction.map(HotseatAction::SetStrikeDirection));
            proposals.extend(variant.map(HotseatAction::SetGirderVariant));
            proposals.extend(reselect.map(HotseatAction::SelectWeapon));
        }
        Ok(proposals)
    }
    /// Wire form of a local player's control input for the session.
    pub(crate) fn network_wire_input(input: crate::desktop::GameInput) -> w2_replay::Action {
        super::replay::wire_action(AcceptedMatchAction::Input(input))
    }
    /// Wire form of a local player's HUD action for the session.
    pub(crate) fn network_wire_hud(action: HotseatAction) -> w2_replay::Action {
        super::replay::wire_action(AcceptedMatchAction::Hud(action))
    }
    /// Divergence injection for session-driver integrity tests only.
    #[cfg(test)]
    pub(crate) fn network_diverge_for_test(&mut self) {
        self.core.turn.turn_ms -= 20;
    }
    pub(crate) fn network_cpu_skills(&self) -> Vec<Option<u8>> {
        (0..self.core.configuration.teams.len())
            .map(|i| {
                self.core
                    .configuration
                    .cpu
                    .as_ref()
                    .and_then(|cpu| cpu.profiles[i])
                    .map(|p| p.skill())
            })
            .collect()
    }
    pub(crate) fn network_action(&mut self, action: w2_replay::Action) -> Result<(), String> {
        use w2_replay::Action;
        if self.core.configuration.match_menu_scope != super::super::MatchMenuScope::Network {
            return Err("Network commands require a checked network match owner.".into());
        }
        let input = matches!(
            action,
            Action::Press(_)
                | Action::Release(_)
                | Action::Cancel
                | Action::Classic(_)
                | Action::PointerAim(_)
        );
        let ordinal = if input {
            Some(
                self.input_ordinal
                    .map_or(Some(1), |n| n.checked_add(1))
                    .ok_or("Network input order exhausted.")?,
            )
        } else {
            None
        };
        // This reuses all actual human/CPU, targeting, stock, receipt and
        // selection guards; it does not write MatchCore or forge a raw packet.
        self.replay_admission(w2_replay::AcceptedCommand {
            tick: self.core.movement().next_tick().0,
            epoch: self.epoch,
            receipt: self.next_receipt,
            input_ordinal: ordinal,
            action,
        })
    }
}
