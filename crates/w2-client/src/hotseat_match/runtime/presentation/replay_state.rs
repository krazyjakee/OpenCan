//! Replay presentation state, outer presentation counter and environment visit checkpoints.
use super::*;

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::hotseat_match::runtime) struct EnvironmentBaseCheckpoint {
    motion: crate::hotseat_match::runtime::presentation::environment::SceneMotion,
    overlay: crate::desktop::match_ui::ReplayOverlay,
    outer_counter: outer_counter::OuterCounter,
    crowd: crowd::Crowd,
    scene: crate::hotseat_match::runtime::presentation::environment::SceneBaseCheckpoint,
    deferred_base_presentations: u64,
    follow: follow::Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::runtime) struct ReplayPresentationState {
    outer: outer_counter::OuterCounter,
    clock: crate::hotseat_match::runtime::presentation::environment::SceneClock,
    overlay: crate::desktop::match_ui::ReplayOverlay,
    bound: bool,
    crowd: crowd::Crowd,
    stock_visibility: [bool; 6],
}

impl MatchPresentation {
    pub(in crate::hotseat_match::runtime) fn environment_base_checkpoint(
        &self,
    ) -> EnvironmentBaseCheckpoint {
        EnvironmentBaseCheckpoint {
            motion: self.scene_motion,
            overlay: self.replay_overlay,
            outer_counter: self.outer_counter,
            crowd: self.crowd,
            scene: self.environment_scene.base_checkpoint(),
            deferred_base_presentations: self.deferred_base_presentations,
            follow: self.follow.clone(),
        }
    }

    pub(in crate::hotseat_match::runtime) fn restore_environment_base_checkpoint(
        &mut self,
        checkpoint: EnvironmentBaseCheckpoint,
    ) {
        self.follow = checkpoint.follow;
        self.scene_motion = checkpoint.motion;
        self.replay_overlay = checkpoint.overlay;
        self.outer_counter = checkpoint.outer_counter;
        self.crowd = checkpoint.crowd;
        self.deferred_base_presentations = checkpoint.deferred_base_presentations;
        self.environment_scene
            .restore_base_checkpoint(checkpoint.scene);
        self.transforms.snap_base_particles();
    }

    pub(in crate::hotseat_match::runtime) fn begin_replay_presentation(
        &mut self,
    ) -> Result<(), String> {
        self.outer_counter.begin_replay()?;
        //Every still-owed live base packet keeps its canonical admission.
        //Its presentation token moves through this same retained host now;
        //when the packet commits after return it must not advance TV/counter
        //again, or consume a later newly sampled outer token.
        self.deferred_base_presentations = self.pending_scene_base_visits;
        self.replay_presentation_bound = true;
        self.replay_overlay.set_active(false);
        Ok(())
    }

    pub(in crate::hotseat_match::runtime) fn replay_presentation_state(
        &self,
    ) -> ReplayPresentationState {
        ReplayPresentationState {
            outer: self.outer_counter,
            clock: self.scene_clock,
            overlay: self.replay_overlay,
            bound: self.replay_presentation_bound,
            stock_visibility: self.stock_visibility,
            crowd: self.crowd,
        }
    }

    pub(in crate::hotseat_match::runtime) fn set_replay_presentation_state(
        &mut self,
        state: ReplayPresentationState,
    ) {
        self.outer_counter = state.outer;
        self.scene_clock = state.clock;
        self.replay_overlay = state.overlay;
        self.replay_presentation_bound = state.bound;
        self.stock_visibility = state.stock_visibility;
        self.crowd = state.crowd;
    }

    pub(in crate::hotseat_match::runtime) fn replay_preparation_complete(&mut self) {
        if self.outer_counter.replay_prepared() {
            self.replay_overlay.set_active(true);
        }
    }

    pub(in crate::hotseat_match::runtime) fn replay_scene_exposed(&self) -> bool {
        self.replay_overlay.active()
    }

    pub(in crate::hotseat_match::runtime) fn replay_entry_waiting(
        &self,
        forced_draw: bool,
    ) -> bool {
        self.outer_counter.replay_entry_waiting(forced_draw)
    }

    pub(in crate::hotseat_match::runtime) fn finish_replay_presentation(&mut self) {
        self.outer_counter.finish_replay();
        self.replay_overlay.set_active(false);
    }

    ///Read the actual admitted outer word, never the simulation's268 counter.
    ///Ordinary pause and the proved natural/confirmed-draw result producers
    ///retain their original parent routing; replay entry remains unbound.
    pub(in crate::hotseat_match) fn outer_presentation_counter(
        &self,
        core: &MatchCore,
    ) -> Result<u32, String> {
        if !core.configuration.match_menu_scope.local_commands() {
            return self.network_view.as_ref().map_or_else(
                || {
                    Err(format!(
                        "Original outer presentation counter unavailable: {}",
                        outer_counter::NETWORK
                    ))
                },
                network_view::NetworkViewClock::word,
            );
        }
        self.outer_counter.word()
    }

    pub(in crate::hotseat_match::runtime) fn observe_outer_counter_profile(
        &mut self,
        core: &MatchCore,
        replay_driven: bool,
    ) {
        if !core.configuration.match_menu_scope.local_commands() {
            self.outer_counter.unavailable(outer_counter::NETWORK);
        } else if replay_driven && !self.replay_presentation_bound {
            self.outer_counter.unavailable(outer_counter::REPLAY);
        }
    }

    ///The original palette consumer borrows these two independent owners:
    ///outer446a60's312c fade, and authoritative426c80's3128 envelope gain.
    ///Reading either cannot supply a work tick or advance a presentation visit.
    pub(in crate::hotseat_match::runtime) fn palette_words(
        &self,
        core: &MatchCore,
    ) -> Result<[i32; 2], String> {
        self.outer_presentation_counter(core)?;
        Ok([
            if core.configuration.match_menu_scope.local_commands() {
                self.outer_counter.ordinary_fade()?
            } else {
                self.network_view
                    .as_ref()
                    .ok_or("Modern network display clock is not bound.")?
                    .fade()?
            },
            core.environment_envelope.gain,
        ])
    }

    pub(in crate::hotseat_match::runtime) fn environment_next_emission(
        &self,
        core: &MatchCore,
    ) -> Option<[i32; 2]> {
        self.environment_scene
            .next_emission(core, &self.scene_motion)
    }

    pub(in crate::hotseat_match::runtime) fn environment_base_visit(
        &mut self,
        core: &mut MatchCore,
        advance_overlay: bool,
        emission: Option<[i32; 2]>,
    ) -> Result<super::super::super::engine::BaseEventReceipt, String> {
        //Same3ed event owner, never drawing cadence. Original a788 is the
        //replay owner's actual active mode;45b1b0 hides wind while it is set.
        let mut overlay = self.replay_overlay;
        let mut motion = self.scene_motion;
        let deferred = advance_overlay && self.deferred_base_presentations != 0;
        if advance_overlay && !deferred {
            overlay.base_visit();
        }
        motion.begin_base_visit(core.configuration.wind_percent != 0 && !overlay.active());
        //Only the live host's admitted3ed token advances the envelope.
        //Historical work can update423 target but supplies no new host token.
        let mut crowd = self.crowd;
        if advance_overlay {
            crowd.base_3ed(overlay.active());
        }
        //4287b5..4287da: follow occurs once on delivered3ed, before child traversal.
        //428b30 reads the summed mouse moves just before; it never keeps them.
        self.mouse_camera.visit();
        let mut follow = self.follow.clone();
        follow.before_children(core);
        //The worm3ed idle phrase reads9dd8 before this visit's446a60.
        let outer = self.outer_presentation_counter(core).ok();
        let previous_base_particles = transforms::Transforms::snapshot_base_particles(core);
        let receipt = self
            .environment_scene
            .base_visit(core, &motion, emission, outer)?;
        self.transforms
            .commit_base_particles(core, &previous_base_particles);
        self.follow = follow;
        self.crowd = crowd;
        motion.finish_base_visit();
        if advance_overlay {
            if deferred {
                self.deferred_base_presentations -= 1;
            } else {
                self.outer_counter.complete_ordinary(core.forced_draw());
            }
        }
        self.replay_overlay = overlay;
        self.scene_motion = motion;
        Ok(receipt)
    }

    ///The426e10 crowd volume for the committed audio consumer.
    pub(in crate::hotseat_match::runtime) fn crowd_volume(&self) -> i32 {
        self.crowd.gain()
    }

    pub(in crate::hotseat_match::runtime) fn crowd_target(&self) -> i32 {
        self.crowd.target()
    }

    pub(in crate::hotseat_match::runtime) fn adopt_replay_crowd_target(&mut self, target: i32) {
        if self.replay_overlay.active() {
            self.crowd.adopt_replay_target(target);
        }
    }

    pub(in crate::hotseat_match::runtime) fn environment_elapsed(
        &mut self,
        elapsed: std::time::Duration,
    ) {
        let intervals = self.scene_clock.elapsed(elapsed);
        self.outer_counter.admit(intervals);
        self.pending_scene_base_visits = self
            .pending_scene_base_visits
            .saturating_add(u64::from(intervals));
    }

    pub(in crate::hotseat_match::runtime) fn replay_overlay_elapsed(
        &mut self,
        elapsed: std::time::Duration,
        forced_draw: bool,
    ) {
        if !self.replay_presentation_bound {
            self.outer_counter.unavailable(outer_counter::REPLAY);
        }
        self.outer_counter.admit(self.scene_clock.elapsed(elapsed));
        //Only preexisting or newly sampled host tokens enter this bounded
        //visit. Recorded3ed packets and historical/work pumps supply none.
        for _ in 0..outer_counter::MAX_REPLAY_UNSETTLED_VISITS {
            if !self.outer_counter.has_pending() {
                break;
            }
            self.replay_overlay.base_visit();
            self.crowd.base_3ed(self.replay_overlay.active());
            if self.outer_counter.complete_ordinary(forced_draw) {
                self.replay_overlay.set_active(true);
            }
        }
        if self.outer_counter.has_pending() {
            let mut envelope = self.replay_overlay;
            envelope.base_visit();
            let pending = self.outer_counter.pending();
            if envelope != self.replay_overlay || !self.outer_counter.complete_settled(forced_draw)
            {
                self.outer_counter.unavailable(outer_counter::UNSETTLED);
            } else {
                self.crowd.base_many(pending, self.replay_overlay.active());
            }
        }
    }

    ///Deterministic replay/acceptance supplies one logical base interval per
    ///explicit step. The live host supplies its existing elapsed sample instead.
    pub(in crate::hotseat_match::runtime) fn queue_environment_base_visit(&mut self) {
        //The deterministic host explicitly supplies one20ms parent interval.
        //Playback's ordinary-work path does not call this admission method.
        self.outer_counter.admit(1);
        self.pending_scene_base_visits = self.pending_scene_base_visits.saturating_add(1);
    }

    pub(in crate::hotseat_match::runtime) fn has_environment_base_visit(&self) -> bool {
        self.pending_scene_base_visits != 0
    }

    pub(in crate::hotseat_match::runtime) fn consume_environment_base_visit(&mut self) {
        self.pending_scene_base_visits = self.pending_scene_base_visits.saturating_sub(1);
    }

    pub(in crate::hotseat_match::runtime) fn clock_work_visit(
        &mut self,
        step: super::super::super::engine::ClockWork,
    ) {
        self.clock_motion
            .work_visit(step.hide_before, step.hide_after, step.show_after);
    }

    pub(in crate::hotseat_match::runtime) fn environment_work_visit(&mut self, core: &MatchCore) {
        self.scene_motion.accepted_work_visit();
        //424330's aim words advance on the same committed 3ea visit (#184).
        self.environment_scene.aim_work_visit(core);
        self.environment_scene.clouds_work_visit(core);
        //The controller's force notification follows the scene's work visit.
        //The next work visit approaches this new committed target.
        self.scene_motion
            .wind_changed(core.movement().environment().force_x);
    }
}
