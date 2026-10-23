//! Read-only and configuration-gated observations of the committed match.
use super::*;

impl MatchCore {
    pub(in crate::hotseat_match) fn results_report(
        &self,
    ) -> Option<w2_app::round_series::results::RoundReport> {
        self.round_statistics.result_report(
            &self.configuration,
            self.movement.actors(),
            &self.world.registry.collected,
            &self.controls.utility_accounting,
            Some((self.movement.accepted_counter().wrapping_mul(20) as i32) / 1000),
        )
    }

    pub(in crate::hotseat_match) fn environment_scene_tasks(
        &self,
    ) -> &environment_rules::SceneTasks {
        &self.environment_scene_tasks
    }

    pub(in crate::hotseat_match) fn selection_mode(&self) -> u8 {
        self.environment_controller.selection_mode
    }
    ///The committed common root recipient; drawing borrows it without work.
    pub(in crate::hotseat_match) fn root_hud(&self) -> &root_hud::RootHud {
        &self.root_hud
    }

    /// Read-only4279f0 presentation fractions. The existing fixed tick owns
    /// their interpolation and pending refresh; drawing never advances them.
    pub fn displayed_team_health(&self) -> [i32; 6] {
        self.environment_health_bars.displayed
    }

    /// Retained427e70 team rows in display order, each with its16.16 row-pitch
    /// placement. A removed team has no row; one being removed falls out.
    pub(crate) fn team_row_placements(&self) -> Vec<(u32, [i32; 2])> {
        self.root_hud.row_placements()
    }

    pub fn focus_marker_words(&self) -> [u32; 5] {
        self.focus_marker
    }

    /// Borrow the existing committed focus regions for presentation consumers.
    pub(in crate::hotseat_match) fn camera_focus_regions(&self) -> (&[[u32; 5]; 13], &[u32; 5]) {
        (&self.registry_activity.focus, &self.strike_focus)
    }

    /// Not original: where the camera should centre this tick. A crate
    /// delivery still opening or parachuting in (crate modes 64/65), and a
    /// Teleport materialising at its destination (mode 6f, second half of
    /// its 180 clock). The original only fits these as low-priority regions,
    /// so the view can stop short of them. Presentation-only; never canonical.
    pub(in crate::hotseat_match) fn camera_spotlight(&self) -> [u32; 5] {
        let mut region = [0; 5];
        for entry in self.projectiles.iter().flatten() {
            if let Some(world_objects::WorldObjectState::Crate(state)) = entry.world
                && !entry.body.removed
                && matches!(state.mode, 0x64 | 0x65)
            {
                camera_regions::point(&mut region, entry.body.position);
            }
        }
        for (slot, actor) in self.movement.actors().iter().enumerate() {
            if let Some(actor) = actor
                && actor.words().body.contact.landing.entry.word_8c == 0x6f
                && self.controls.mobility[slot].teleport.clock_180 >= 0x8000
            {
                camera_regions::point(&mut region, actor.words().body.contact.landing.position);
            }
        }
        region
    }

    ///418a80 regions committed by accepted input/prefix/suffix producer visits.
    pub(in crate::hotseat_match) fn camera_actor_focus(&self) -> &[[u32; 5]; 13] {
        &self.registry_activity.camera_actor
    }

    pub(in crate::hotseat_match) fn actor_camera_context_diagnostic(&self) -> Option<&'static str> {
        (self.configuration.match_menu_scope != crate::hotseat_match::MatchMenuScope::LocalHotseat)
            .then_some(
                "The original local-player camera identity is not bound for this session context.",
            )
    }

    ///Original42c303 group13 at the staged grave event visit, never a pool scan.
    pub(in crate::hotseat_match) fn camera_grave_focus(&self) -> [u32; 5] {
        self.registry_activity.camera_grave
    }

    /// Same signed controller bounds used by the selected normal scene view.
    pub(in crate::hotseat_match) fn camera_world_bounds(&self) -> [i32; 4] {
        let bounds = self.environment_controller;
        [
            bounds.left_fixed,
            bounds.top_fixed,
            (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
            bounds.lower_fixed,
        ]
    }

    pub(in crate::hotseat_match) fn common_registry(&self) -> &common_registry::CommonRegistry {
        &self.common_registry
    }

    pub(in crate::hotseat_match) fn draw_task_visits(&self) -> Result<Vec<DrawTaskVisit>, String> {
        let visits = self
            .draw_tasks
            .visits_with_team_prefixes(self.configuration.teams.len())?;
        for visit in &visits {
            let live = match *visit {
                DrawTaskVisit::Entity(common_registry::RegistryEntity::Actor { slot }) => {
                    self.movement.actors()[usize::from(slot)].is_some()
                }
                DrawTaskVisit::Entity(common_registry::RegistryEntity::Projectile {
                    slot,
                    order,
                }) => self.projectiles[usize::from(slot)].is_some_and(|body| body.order == order),
                DrawTaskVisit::Entity(common_registry::RegistryEntity::Grave { slot, .. }) => {
                    self.deaths.graves[usize::from(slot)].is_some()
                }
                DrawTaskVisit::SceneChild { slot, order } => self
                    .environment_scene_tasks
                    .slots
                    .get(usize::from(slot))
                    .copied()
                    .flatten()
                    .is_some_and(|task| task.order == order),
                DrawTaskVisit::TeamPrefix { raw_team } => self
                    .configuration
                    .teams
                    .iter()
                    .any(|team| u32::from(team.raw_team) == raw_team),
                DrawTaskVisit::SceneRoot | DrawTaskVisit::CommonSprites => true,
            };
            if !live {
                return Err(
                    "The normal draw task no longer matches its committed owner.".to_owned(),
                );
            }
        }
        Ok(visits)
    }

    ///Format only at the viewing boundary: the ring retains the same frozen
    ///typed status and phase for every peer;45bd70 hides only positive stock.
    pub(crate) fn announcement_for_view(
        &self,
        stock_visible: &[bool; 6],
    ) -> Result<Option<AnnouncementForView>, String> {
        let Some((phase, fraction, caption)) = self.root_hud.caption_presentation() else {
            return Ok(None);
        };
        if caption.private_to.is_some_and(|team| {
            !team
                .checked_sub(1)
                .and_then(|team| stock_visible.get(team as usize))
                .copied()
                .unwrap_or(false)
        }) {
            return Ok(None);
        }
        let text = if let Some((team, status)) = caption.actor_status {
            let Some(name) = self
                .resources
                .root_captions
                .actor_status_name(status.physical)
            else {
                return Ok(None);
            };
            let visible = team
                .checked_sub(1)
                .and_then(|team| stock_visible.get(team as usize))
                .copied()
                .unwrap_or(false);
            let Some(text) = self
                .resources
                .root_captions
                .format_actor_status(status, name, visible)?
            else {
                return Ok(None);
            };
            text
        } else {
            caption.text.to_vec()
        };
        Ok(Some((phase, fraction, caption.selector, text)))
    }

    ///409330 tests the actual registered TEAM's fullA8 word, without an Active
    ///phase/positive-only/clock predicate. Name bytes retain their source NUL.
    pub(crate) fn pre_action_banner_observation(
        &self,
        raw_team: u32,
    ) -> Result<(i32, &[u8]), String> {
        let team = self
            .configuration
            .teams
            .iter()
            .find(|team| u32::from(team.raw_team) == raw_team)
            .ok_or("Pre-action banner has no registered TEAM recipient.")?;
        let index = raw_team
            .checked_sub(1)
            .filter(|&index| index < 6)
            .ok_or("Pre-action banner team exceeds its physical domain.")?
            as usize;
        Ok((self.turn.selection_pause_ms[index], &team.name))
    }

    pub fn movement(&self) -> &PreparedMovementSession<48> {
        &self.movement
    }

    ///Borrow the committed selected actor and the actual65 actor413/416
    ///team word. No TurnPhase/ready/ammunition inference supplies an original
    ///controller flag. Unrepresented controller writers stay unavailable.
    pub(crate) fn clock_controls(&self) -> crate::desktop::match_ui::ClockControls {
        use crate::desktop::match_ui::ClockControls;
        let current_actor = match self.turn.active {
            Some((team, worm)) => self
                .controls
                .inventory_active_worms
                .get(usize::from(team.saturating_sub(1)))
                .and_then(|&selected| {
                    if selected == 0 {
                        Some([0, 0])
                    }
                    //actual416 retirement
                    else if selected == u32::from(worm) {
                        Some([u32::from(team), selected])
                    } else {
                        None
                    } //unrepresented controller/roster relationship
                }),
            None if self.controls.inventory_active_worms == [0; 6] => Some([0, 0]),
            None => None,
        };
        let roster_guard = current_actor.and_then(|[team, worm]| {
            let team = team
                .checked_sub(1)
                .filter(|&team| (team as usize) < self.configuration.teams.len())?
                as usize;
            let worm = worm.checked_sub(1).filter(|&worm| worm < 8)? as usize;
            self.movement.actors()[team * 8 + worm]
                .as_ref()
                .map(|actor| actor.tools().roster_f00)
        });
        ClockControls {
            current_actor,
            roster_guard,
            controls_ended: Some(u32::from(self.turn.controls_ended)),
            shooting_acknowledgement: Some(u32::from(self.turn.shooting_acknowledgement)),
            retreat_countdown: Some(self.turn.retreat_ms),
            input_block: Some(u32::from(self.turn.controller_blocked)),
        }
    }

    pub(in crate::hotseat_match) fn environment_base_checkpoint(
        &self,
    ) -> EnvironmentBaseCheckpoint {
        EnvironmentBaseCheckpoint {
            movement: self.movement.clone(),
            scene_tasks: self.environment_scene_tasks,
            actor_draw: self.controls.actor_draw,
            actor_camera_refresh: self.registry_activity.camera_actor_refresh,
            projectiles: self.projectiles.clone(),
            sequence: self.projectile_sequence,
            fire_state: self.fire_state,
            draw_tasks: self.draw_tasks.clone(),
            common_registry: self.common_registry.clone(),
        }
    }

    pub(in crate::hotseat_match) fn restore_environment_base_checkpoint(
        &mut self,
        checkpoint: EnvironmentBaseCheckpoint,
    ) {
        self.movement = checkpoint.movement;
        self.environment_scene_tasks = checkpoint.scene_tasks;
        self.controls.actor_draw = checkpoint.actor_draw;
        self.registry_activity.camera_actor_refresh = checkpoint.actor_camera_refresh;
        self.projectiles = checkpoint.projectiles;
        self.projectile_sequence = checkpoint.sequence;
        self.fire_state = checkpoint.fire_state;
        self.draw_tasks = checkpoint.draw_tasks;
        self.common_registry = checkpoint.common_registry;
    }
    pub fn projectiles(&self) -> &ProjectilePool {
        &self.projectiles
    }

    /// The live427/429 projection: bodies still holding the turn open.
    pub(in crate::hotseat_match) fn live_projectile_count(&self) -> usize {
        self.projectiles
            .iter()
            .flatten()
            .filter(|entry| super::placed_host::blocks_settlement(entry))
            .count()
    }

    pub fn live_flames(&self) -> i32 {
        self.fire_state.live_flames
    }
    pub(in crate::hotseat_match) fn common_sprite_records(
        &self,
    ) -> &[w2_sim::common_effects::CommonSpriteRecord] {
        self.fire_state.common_sprites.records()
    }

    pub fn live_fire_sparks(&self) -> u32 {
        self.fire_state.live_sparks
    }
    pub fn remote_fire_available(&self, slot: usize) -> bool {
        use w2_sim::cluster_weapons::RemoteSelector;
        if self.turn.active.map(physical_slot) != Some(slot)
            || !matches!(
                self.turn.phase,
                w2_sim::hotseat_match::TurnPhase::Active
                    | w2_sim::hotseat_match::TurnPhase::Retreat
                    | w2_sim::hotseat_match::TurnPhase::Resolving
            )
        {
            return false;
        }
        let Some(actor) = self.movement.actors().get(slot).and_then(Option::as_ref) else {
            return false;
        };
        if actor.health().is_none_or(|health| health.current <= 0) {
            return false;
        }
        let owner = actor.words().body.contact.landing.entry.word_134;
        self.projectiles.iter().flatten().any(|body| {
            body.packet[0] == owner
                && !body.body.removed
                && body.body.wet_word == 0
                && (body.remote != RemoteSelector::None
                    || body.animal.is_some_and(|state| {
                        state.phase != w2_sim::animal_weapons::AnimalPhase::RetiredFlight
                            && self.configuration.weapons[body.weapon]
                                .animal
                                .is_some_and(|settings| settings.flight_words[0] != 0)
                    }))
        })
    }
    /// Committed physical graves, retaining their original worm slot holes.
    /// Presentation observes this owner and never steps or rebuilds the bodies.
    pub fn graves(&self) -> &[Option<w2_sim::hotseat_match::Grave>; 48] {
        &self.deaths.graves
    }
    pub fn roster(&self) -> Roster {
        Roster::observe(self.movement.actors(), self.configuration.roster.counts)
    }
}
