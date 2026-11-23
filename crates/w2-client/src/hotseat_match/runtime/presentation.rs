//! Bounded decoded caches borrowing committed match state; never a simulator.

mod atlas_palette;
mod common_scene;
mod crowd;
mod envelope_camera;
pub(in crate::hotseat_match) mod environment;
mod environment_sprites;
mod follow;
mod graves;
mod network_view;
mod outer_counter;
mod palette;
pub(in crate::hotseat_match) mod slope_pose;
mod sprites;
mod targeting;
mod team_draw;
mod team_identity;
mod team_labels;
mod transforms;

mod world_paint;
mod world_queue;
#[cfg(test)]
pub(in crate::hotseat_match) use team_identity::synthetic_font_style_bytes;
pub(in crate::hotseat_match) use team_identity::{
    FontInkStyle, MAX_FONT_STYLE_BYTES, font_resource,
};

use super::MatchCore;
use crate::preview::PreviewImage;
use crate::scene_atlas::{MAX_ATLAS_FRAMES, SceneAtlas};
use crate::sprite_preview::decode_sprite_preview_with_profile_at_phase;
use crate::viewer::presentation as camera_ui;
use crate::viewer::{PixelSize, ScalingMode, ViewerCamera, Viewport};
pub(in crate::hotseat_match) use sprites::PreparedSprites;
use sprites::Sprite;
use w2_formats::sprite::SpriteEnvelope;
use w2_formats::sprite_layout::{SpriteAggregate, SpriteLayout};
use w2_formats::sprite_select::select_index;
use w2_ui::{self as ui, Color32, Rect, TextureHandle, pos2};
use world_paint::{WorldFrameDraw, WorldFrameView, WorldPaintContext, prepare_world_submissions};

pub(super) struct MatchPresentation {
    terrain: PreviewImage,
    terrain_texture: Option<TextureHandle>,
    terrain_indexed: Option<crate::hotseat_match::runtime::presentation::environment::PaletteImage>,
    terrain_gpu_image: Option<ui::IndexedImage>,
    terrain_palette_rgba: Option<Vec<u8>>,
    palette: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
    dirty: bool,
    sprites: Vec<Sprite>,
    camera: Option<ViewerCamera>,
    display_world_zoom: Option<crate::ui_display::WorldZoom>,
    display_reference_scale: f64,
    transforms: transforms::Transforms,
    follow: follow::Follow,
    /// Classic controls: mouse motion not yet used by the camera (428b30).
    mouse_camera: crate::world_pointer::MouseCamera,
    motion_fraction: f64,
    smooth_motion: bool,
    reduced_motion: bool,
    /// The comfort revision (#101) whose motion choices were last adopted.
    comfort_revision: u64,
    redraw_rate: transforms::RedrawRate,
    frame_timing: transforms::FrameTiming,
    targeting: targeting::TargetUi,
    team_draw: team_draw::TeamDraw,
    target_input_enabled: bool,
    stock_visibility: [bool; 6],
    pub(super) classic_overlay_open: bool,
    strike_render: super::super::engine::air_strikes::StrikeRenderCache,
    scene_motion: crate::hotseat_match::runtime::presentation::environment::SceneMotion,
    scene_clock: crate::hotseat_match::runtime::presentation::environment::SceneClock,
    pending_scene_base_visits: u64,
    deferred_base_presentations: u64,
    replay_presentation_bound: bool,
    outer_counter: outer_counter::OuterCounter,
    crowd: crowd::Crowd,
    network_view: Option<network_view::NetworkViewClock>,
    replay_overlay: crate::desktop::match_ui::ReplayOverlay,
    clock_motion: crate::desktop::match_ui::ClockMotion,
    environment_scene: crate::hotseat_match::runtime::presentation::environment::EnvironmentScene,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(super) struct EnvironmentBaseCheckpoint {
    motion: crate::hotseat_match::runtime::presentation::environment::SceneMotion,
    overlay: crate::desktop::match_ui::ReplayOverlay,
    outer_counter: outer_counter::OuterCounter,
    crowd: crowd::Crowd,
    scene: crate::hotseat_match::runtime::presentation::environment::SceneBaseCheckpoint,
    deferred_base_presentations: u64,
    follow: follow::Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ReplayPresentationState {
    outer: outer_counter::OuterCounter,
    clock: crate::hotseat_match::runtime::presentation::environment::SceneClock,
    overlay: crate::desktop::match_ui::ReplayOverlay,
    bound: bool,
    crowd: crowd::Crowd,
    stock_visibility: [bool; 6],
}

impl MatchPresentation {
    pub(super) fn set_stock_visibility(&mut self, visible: [bool; 6]) {
        self.stock_visibility = visible;
    }

    pub(super) fn committed_motion(
        &mut self,
        core: &MatchCore,
        receipt: &super::super::engine::MatchTickReceipt,
    ) {
        // TEAM407e40 visits407920 on the accepted work event3ea, separately
        // from actor3ed fractions and host presentation/base admissions.
        self.team_draw.work_visit(core);
        //43b3db broadcasts3f8 after actual terminal controller speech.
        //The explicit Force Draw setter supplies no such controller receipt.
        if matches!(
            receipt.turn,
            w2_sim::hotseat_match::TurnEffect::Completed(_)
        ) && !core.forced_draw()
        {
            self.crowd.terminal_3f8();
        }
        for (_, request) in &receipt.health_requests {
            self.crowd.damage_423(
                request.notification.payload_words()[2] as i32,
                self.replay_overlay.active(),
            );
        }
        if receipt.camera_quiet_reset {
            self.follow.clear_quiet();
        }
        if !receipt.blasts.is_empty() || receipt.turn_activation.is_some() {
            self.follow.snap();
        }
        self.transforms.committed(core, receipt);
        if self.transforms.appearance_cut {
            self.follow.snap();
        }
    }

    pub(super) fn sample_motion(
        &mut self,
        debt: std::time::Duration,
        interval: std::time::Duration,
        paused: bool,
    ) {
        self.motion_fraction = if paused || debt >= interval || interval.is_zero() {
            1.0
        } else {
            debt.as_secs_f64() / interval.as_secs_f64()
        };
        if paused {
            self.transforms.snap();
            self.follow.snap();
        }
    }

    pub(super) fn weapon_palette_changed(&mut self, core: &MatchCore, open: bool) {
        self.team_draw
            .palette_changed(core.turn.active.map(|owner| owner.0), open);
    }

    pub(super) fn weapon_palette_fraction(&self) -> i32 {
        self.team_draw.palette_fraction()
    }
    pub(super) fn draw_weapon_palette_pointer(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        let Some(team) = self.team_draw.palette_pointer_team() else {
            return Ok(false);
        };
        environment_sprites::paint_pointer_marker(
            painter,
            &mut self.sprites,
            position,
            0x267 + team,
            0xa000,
        )
    }

    pub(super) fn input_time(&mut self, at: std::time::Duration) {
        self.frame_timing.input(at);
    }
    pub(super) fn work_time(&mut self, at: std::time::Duration) {
        self.frame_timing.commit(at);
    }
    pub(super) fn frame_time(&mut self, at: std::time::Duration) {
        self.frame_timing.frame(at);
    }

    pub(super) fn snap_motion(&mut self) {
        self.transforms.snap();
        self.follow.snap();
        self.motion_fraction = 1.0;
    }

    pub(super) fn redraw_interval(&self) -> std::time::Duration {
        self.redraw_rate.interval()
    }

    /// Adopt saved comfort choices (#101) whenever they change, and at the
    /// first frame of every match, rematch and replay. The in-match
    /// controls can still override them until the choices change again.
    fn apply_comfort(&mut self, ctx: &ui::Context) {
        let Some(comfort) = crate::ui_display::Comfort::current(ctx) else {
            return;
        };
        // Revision 1 is the untouched defaults, which the presentation
        // already holds; only saved or changed choices are adopted.
        if comfort.revision <= 1 || comfort.revision == self.comfort_revision {
            return;
        }
        self.comfort_revision = comfort.revision;
        self.reduced_motion = comfort.reduced_motion;
        self.smooth_motion = comfort.smooth_motion;
        self.follow.enabled = comfort.follow_action;
    }

    pub(super) fn copy_view_preferences(&mut self, source: &Self) {
        self.smooth_motion = source.smooth_motion;
        self.reduced_motion = source.reduced_motion;
        self.comfort_revision = source.comfort_revision;
        self.redraw_rate = source.redraw_rate;
        self.follow.enabled = source.follow.enabled;
    }

    fn motion_controls(&mut self, ui: &mut ui::Ui) {
        if let Some(diagnostic) = &self.follow.diagnostic {
            ui.small(format!("Camera framing retained: {diagnostic}"));
        }
        if let Some((input, frame)) = self.frame_timing.last {
            ui.small(format!(
                "Input → work {:.2} ms · work → frame {:.2} ms (CPU; excludes GPU/display)",
                input.as_secs_f64() * 1000.0,
                frame.as_secs_f64() * 1000.0
            ));
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.smooth_motion, "Smooth motion");
            ui.checkbox(&mut self.reduced_motion, "Reduced motion");
            ui.checkbox(&mut self.follow.enabled, "Follow action");
            let redraw = ui::ComboBox::from_id_salt("normal-match-redraw-rate")
                .selected_text(format!("{} Hz", self.redraw_rate.hz()))
                .show_ui(ui, |ui| {
                    for rate in transforms::RedrawRate::ALL {
                        ui.selectable_value(
                            &mut self.redraw_rate,
                            rate,
                            format!("{} Hz", rate.hz()),
                        );
                    }
                });
            ui.ctx().accesskit_node_builder(redraw.response.id, |node| {
                node.set_label("Redraw rate");
            });
        });
    }

    pub(super) fn center_on_active_worm(&mut self, core: &MatchCore) -> Result<(), String> {
        let source = PixelSize::new(
            u32::from(self.terrain.width),
            u32::from(self.terrain.height),
        )
        .ok_or("The match image has no camera extent.")?;
        let camera = self.camera.get_or_insert_with(|| {
            ViewerCamera::new(
                source,
                Viewport::new(640.0, 480.0, 1.0).expect("fixed valid initial camera"),
                ScalingMode::Classic,
            )
        });
        camera.set_world_bounds(
            core.camera_world_bounds()
                .map(|word| f64::from(word) / 65536.0),
        );
        focus_active_worm(camera, core);
        let center = camera.source_center();
        self.follow.manual(w2_sim::ground_step::GroundPosition::new(
            (center.x * 65536.0).round() as i32,
            (center.y * 65536.0).round() as i32,
        ));
        Ok(())
    }

    pub(super) fn environment_base_checkpoint(&self) -> EnvironmentBaseCheckpoint {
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

    pub(super) fn restore_environment_base_checkpoint(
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
    }
    pub(super) fn draw_match_menu_marker(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        environment_sprites::paint_menu_marker(painter, &mut self.sprites, position)
    }

    pub(super) fn new(core: &MatchCore) -> Result<Self, String> {
        Self::new_reusing(core, None)
    }

    pub(super) fn new_reusing(
        core: &MatchCore,
        sprites: Option<&PreparedSprites>,
    ) -> Result<Self, String> {
        core.resources.common_drowning_pose()?;
        let sprites = match sprites {
            Some(sprites) => sprites.0.clone(),
            None => Self::prepare_sprites(core)?,
        };
        let image = core.resources.scene.terrain_image();
        Ok(Self {
            terrain: PreviewImage {
                width: image.width,
                height: image.height,
                rgba: core
                    .resources
                    .cluster_terrain
                    .as_ref()
                    .map_or_else(|| image.rgba.clone(), |surface| surface.rgba()),
                label: image.label.clone(),
            },
            terrain_texture: None,
            terrain_indexed: palette::prepare_terrain_indexed(core)?,
            terrain_gpu_image: None,
            terrain_palette_rgba: None,
            palette:
                crate::hotseat_match::runtime::presentation::environment::PaletteTransform::identity(
                ),
            dirty: false,
            sprites,
            camera: None,
            display_world_zoom: None,
            display_reference_scale: 0.0,
            transforms: transforms::Transforms::new(core),
            follow: follow::Follow::default(),
            mouse_camera: crate::world_pointer::MouseCamera::default(),
            motion_fraction: 1.0,
            smooth_motion: true,
            reduced_motion: false,
            comfort_revision: 0,
            redraw_rate: transforms::RedrawRate::default(),
            frame_timing: transforms::FrameTiming::default(),
            targeting: targeting::TargetUi::default(),
            team_draw: team_draw::TeamDraw::default(),
            target_input_enabled: true,
            stock_visibility: [true; 6],
            classic_overlay_open: false,
            strike_render: super::super::engine::air_strikes::StrikeRenderCache::default(),
            scene_motion:
                crate::hotseat_match::runtime::presentation::environment::SceneMotion::default(),
            scene_clock:
                crate::hotseat_match::runtime::presentation::environment::SceneClock::default(),
            pending_scene_base_visits: 0,
            deferred_base_presentations: 0,
            replay_presentation_bound: false,
            outer_counter: outer_counter::OuterCounter::default(),
            crowd: crowd::Crowd::default(),
            network_view: None,
            replay_overlay: crate::desktop::match_ui::ReplayOverlay::default(),
            clock_motion: crate::desktop::match_ui::ClockMotion::default(),
            environment_scene:
                crate::hotseat_match::runtime::presentation::environment::EnvironmentScene::new(
                    core,
                ),
        })
    }
    pub(super) fn terrain_changed(&mut self) {
        self.dirty = true;
    }

    ///One retained environment scene owns the gauge words. HUD composition
    ///borrows this snapshot and cannot advance its motion or match authority.
    pub(super) fn environment_wind_snapshot(
        &self,
    ) -> crate::hotseat_match::runtime::presentation::environment::WindSceneSnapshot {
        self.scene_motion.wind_snapshot()
    }

    pub(super) fn begin_replay_presentation(&mut self) -> Result<(), String> {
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

    pub(super) fn replay_presentation_state(&self) -> ReplayPresentationState {
        ReplayPresentationState {
            outer: self.outer_counter,
            clock: self.scene_clock,
            overlay: self.replay_overlay,
            bound: self.replay_presentation_bound,
            stock_visibility: self.stock_visibility,
            crowd: self.crowd,
        }
    }

    pub(super) fn set_replay_presentation_state(&mut self, state: ReplayPresentationState) {
        self.outer_counter = state.outer;
        self.scene_clock = state.clock;
        self.replay_overlay = state.overlay;
        self.replay_presentation_bound = state.bound;
        self.stock_visibility = state.stock_visibility;
        self.crowd = state.crowd;
    }

    pub(super) fn replay_preparation_complete(&mut self) {
        if self.outer_counter.replay_prepared() {
            self.replay_overlay.set_active(true);
        }
    }

    pub(super) fn replay_scene_exposed(&self) -> bool {
        self.replay_overlay.active()
    }

    pub(super) fn replay_entry_waiting(&self, forced_draw: bool) -> bool {
        self.outer_counter.replay_entry_waiting(forced_draw)
    }

    pub(super) fn finish_replay_presentation(&mut self) {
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

    pub(super) fn observe_outer_counter_profile(&mut self, core: &MatchCore, replay_driven: bool) {
        if !core.configuration.match_menu_scope.local_commands() {
            self.outer_counter.unavailable(outer_counter::NETWORK);
        } else if replay_driven && !self.replay_presentation_bound {
            self.outer_counter.unavailable(outer_counter::REPLAY);
        }
    }

    ///The original palette consumer borrows these two independent owners:
    ///outer446a60's312c fade, and authoritative426c80's3128 envelope gain.
    ///Reading either cannot supply a work tick or advance a presentation visit.
    pub(super) fn palette_words(&self, core: &MatchCore) -> Result<[i32; 2], String> {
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

    pub(super) fn environment_next_emission(&self, core: &MatchCore) -> Option<[i32; 2]> {
        self.environment_scene
            .next_emission(core, &self.scene_motion)
    }

    pub(super) fn environment_base_visit(
        &mut self,
        core: &mut MatchCore,
        advance_overlay: bool,
        emission: Option<[i32; 2]>,
    ) -> Result<super::super::engine::BaseEventReceipt, String> {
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
        let receipt = self
            .environment_scene
            .base_visit(core, &motion, emission, outer)?;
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
    pub(super) fn crowd_volume(&self) -> i32 {
        self.crowd.gain()
    }

    pub(super) fn crowd_target(&self) -> i32 {
        self.crowd.target()
    }

    pub(super) fn adopt_replay_crowd_target(&mut self, target: i32) {
        if self.replay_overlay.active() {
            self.crowd.adopt_replay_target(target);
        }
    }

    pub(super) fn environment_elapsed(&mut self, elapsed: std::time::Duration) {
        let intervals = self.scene_clock.elapsed(elapsed);
        self.outer_counter.admit(intervals);
        self.pending_scene_base_visits = self
            .pending_scene_base_visits
            .saturating_add(u64::from(intervals));
    }

    pub(super) fn replay_overlay_elapsed(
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
    pub(super) fn queue_environment_base_visit(&mut self) {
        //The deterministic host explicitly supplies one20ms parent interval.
        //Playback's ordinary-work path does not call this admission method.
        self.outer_counter.admit(1);
        self.pending_scene_base_visits = self.pending_scene_base_visits.saturating_add(1);
    }

    pub(super) fn has_environment_base_visit(&self) -> bool {
        self.pending_scene_base_visits != 0
    }

    pub(super) fn consume_environment_base_visit(&mut self) {
        self.pending_scene_base_visits = self.pending_scene_base_visits.saturating_sub(1);
    }

    pub(super) fn clock_work_visit(&mut self, step: super::super::engine::ClockWork) {
        self.clock_motion
            .work_visit(step.hide_before, step.hide_after, step.show_after);
    }

    pub(super) fn environment_work_visit(&mut self, core: &MatchCore) {
        self.scene_motion.accepted_work_visit();
        //424330's aim words advance on the same committed 3ea visit (#184).
        self.environment_scene.aim_work_visit(core);
        self.environment_scene.clouds_work_visit(core);
        //The controller's force notification follows the scene's work visit.
        //The next work visit approaches this new committed target.
        self.scene_motion
            .wind_changed(core.movement().environment().force_x);
    }

    pub(super) fn target_feedback(&mut self, message: String) {
        self.targeting.feedback(message);
    }
    pub(super) fn arm_target_cursor(&mut self) {
        self.targeting.arm_map();
    }
    pub(super) fn take_target_reselect(
        &mut self,
    ) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        self.targeting.take_reselect()
    }
    pub(super) fn take_target_map_error(&mut self) -> Option<String> {
        self.targeting.take_map_error()
    }
    pub(super) fn take_strike_direction(&mut self) -> Option<i32> {
        self.targeting.take_direction()
    }
    pub(super) fn take_girder_variant(&mut self) -> Option<i32> {
        self.targeting.take_girder()
    }
    pub(super) fn target_input_enabled(&mut self, enabled: bool) {
        self.target_input_enabled = enabled;
    }

    /// The installed desktop draws this compact header above its scrolling
    /// controls. A standalone viewport draws it here instead. Egui owns the
    /// per-frame admission marker; canonical simulation contains no UI state.
    pub(super) fn draw_status(
        &self,
        ui: &mut ui::Ui,
        core: &MatchCore,
    ) -> Option<super::super::engine::fire_hazards::presentation::FirePresentation> {
        use super::super::engine::fire_hazards::presentation::FirePresentation;
        if ui.ctx().data(|data| {
            data.get_temp::<bool>(ui::Id::new("immersive-match"))
                .unwrap_or(false)
        }) {
            return Some(FirePresentation::load(ui.ctx()));
        }
        let has_fire = core.configuration.weapons.iter().any(|weapon| {
            weapon.fire.is_some()
                || weapon
                    .strike
                    .is_some_and(|strike| strike.payload.fire().is_some())
        });
        // Common explosion/debris sparks use the same retained particle owner.
        // Their preferences apply even when this scheme contains no fire weapon;
        // they do not add a new status row after a projectile is fired.
        let has_particles = core.live_fire_sparks() != 0;
        let key = ui::Id::new("normal-match-status-admitted-frame");
        let frame = ui.ctx().cumulative_frame_nr();
        if ui.ctx().data(|data| data.get_temp::<u64>(key)) == Some(frame) {
            return (has_fire || has_particles).then(|| FirePresentation::load(ui.ctx()));
        }
        ui.ctx().data_mut(|data| data.insert_temp(key, frame));
        ui.push_id("normal-projectile-status", |ui| {
            let count = core.projectiles().iter().flatten().count();
            let children = core
                .projectiles()
                .iter()
                .flatten()
                .filter(|body| {
                    core.configuration
                        .weapons
                        .get(body.weapon)
                        .is_some_and(|weapon| weapon.id.value() == 3)
                        && body.packet[8] != 0
                })
                .count();
            let label = ui.add(
                ui::Label::new(format!(
                    "Projectiles in flight: {count} · Mortar impact children in flight: {children}"
                ))
                .wrap(),
            );
            ui.ctx().accesskit_node_builder(label.id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
        });
        if !has_fire {
            return has_particles.then(|| FirePresentation::load(ui.ctx()));
        }
        ui.push_id("normal-fire-status", |ui| {
            let response = ui.add(
                ui::Label::new(format!(
                    "Live fire hazards: {} · Decorative sparks: {}",
                    core.live_flames(),
                    core.live_fire_sparks()
                ))
                .wrap(),
            );
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
        });
        let preferences = FirePresentation::for_ui(ui);
        Some(preferences)
    }

    pub(super) fn draw_with_clock(
        &mut self,
        ui: &mut ui::Ui,
        core: &MatchCore,
        clock: crate::desktop::match_ui::ClockState,
    ) -> Result<Option<w2_sim::ground_step::GroundPosition>, String> {
        self.draw_with_policy(ui, core, clock, false)
    }

    ///Replay supplies a draw policy only; no retained state or clock changes.
    pub(super) fn draw_replay_with_clock(
        &mut self,
        ui: &mut ui::Ui,
        core: &MatchCore,
        clock: crate::desktop::match_ui::ClockState,
    ) -> Result<Option<w2_sim::ground_step::GroundPosition>, String> {
        self.draw_with_policy(ui, core, clock, true)
    }

    fn draw_with_policy(
        &mut self,
        ui: &mut ui::Ui,
        core: &MatchCore,
        clock: crate::desktop::match_ui::ClockState,
        replay: bool,
    ) -> Result<Option<w2_sim::ground_step::GroundPosition>, String> {
        self.apply_comfort(ui.ctx());
        let immersive = replay
            || ui.ctx().data(|data| {
                data.get_temp::<bool>(ui::Id::new("immersive-match"))
                    .unwrap_or(false)
            });
        let fire_preferences = if replay {
            Some(super::super::engine::fire_hazards::presentation::FirePresentation::load(ui.ctx()))
        } else {
            self.draw_status(ui, core)
        };
        crate::desktop::match_ui::begin_announcement_frame(ui.ctx());
        // The variable optional-art explanation belongs to the scrolling world
        // content; it must not enlarge the fixed live-status header after Fire.
        if !immersive
            && fire_preferences.is_some_and(|preferences| preferences.admit_decorative_particle())
            && core
                .projectiles()
                .iter()
                .flatten()
                .filter_map(|entry| entry.fire_spark)
                .any(|spark| {
                    !self
                        .sprites
                        .iter()
                        .any(|sprite| sprite.resource == (spark.resource as u32 & 0xffff))
                })
        {
            ui.label("Decorative fire sparks use simple markers when their optional sprite is unavailable.");
        }
        if let Err(error) = core.resources.environment_scene_art.as_ref() {
            ui.add(
                ui::Label::new(format!("Selected theme artwork is unavailable: {error}")).wrap(),
            );
        }
        let palette = self.palette_for_frame(core)?;
        self.update_palette_with_context(core, palette, ui.ctx())?;
        //Observe the one retained host counter before borrowing the camera.
        //TV packets join the root's complete pointer union; painting never
        //advances this counter or substitutes accepted-work ticks for it.
        let outer_counter = self.outer_presentation_counter(core)?;
        let replay_packets = self.replay_overlay.submissions([640, 480], outer_counter);
        let mut target_proposal = if replay {
            None
        } else {
            self.targeting.controls(ui, core, self.target_input_enabled)
        };
        let source = PixelSize::new(
            u32::from(self.terrain.width),
            u32::from(self.terrain.height),
        )
        .ok_or("The match image has no camera extent.")?;
        let initial = Viewport::new(
            f64::from(ui.available_width().max(1.0)),
            f64::from(ui.available_height().max(1.0)),
            f64::from(ui.ctx().pixels_per_point()),
        )
        .ok_or("The match viewport has invalid dimensions.")?;
        if !immersive {
            self.motion_controls(ui);
        }
        let camera = self.camera.get_or_insert_with(|| {
            let mut camera = ViewerCamera::new(source, initial, ScalingMode::Classic);
            camera.focus_source(960.0, 348.0, 1.0);
            camera
        });
        camera.set_world_bounds(
            core.camera_world_bounds()
                .map(|word| f64::from(word) / 65536.0),
        );
        //Only the normal desktop publishes this setting. Existing embedded
        //read-only exporters keep their explicit camera profiles.
        if let Some(choice) = crate::ui_display::Selection::current(ui.ctx()) {
            camera.set_continuous_world_zoom(true);
            // World framing is independent of the requested UI size. Physical
            // output chooses the original-sized reference; UI PPP only maps
            // the same world view into logical points for this pass.
            let reference = crate::ui_display::Selection::reference_world_scale(ui.ctx());
            if self.display_world_zoom != Some(choice.world_zoom()) {
                let center = camera.source_center();
                camera.set_pixel_scale(reference * choice.world_zoom().factor());
                camera.center_on(center.x, center.y);
            } else if self.display_reference_scale > 0.0
                && self.display_reference_scale != reference
            {
                let center = camera.source_center();
                camera.set_pixel_scale(
                    camera.physical_scale() * reference / self.display_reference_scale,
                );
                camera.center_on(center.x, center.y);
            }
            self.display_world_zoom = Some(choice.world_zoom());
            self.display_reference_scale = reference;
        }
        if self.follow.enabled && !self.reduced_motion {
            let fraction = if self.smooth_motion {
                self.motion_fraction
            } else {
                1.0
            };
            let center = self.follow.sample(fraction);
            camera.center_on(center.x, center.y);
        }
        let controls_before = (
            camera.source_center(),
            camera.physical_scale(),
            camera.mode(),
        );
        if !immersive {
            camera_ui::controls(ui, camera, "Fit match", ["Classic", "Adaptive"]);
        }
        let mut manual = controls_before
            != (
                camera.source_center(),
                camera.physical_scale(),
                camera.mode(),
            );
        if !immersive {
            self.environment_scene
                .controls(ui, core.configuration.scene_detail);
            let focus = ui.button("Focus active worm");
            if focus.gained_focus() {
                focus.scroll_to_me(Some(ui::Align::Center));
            }
            if focus.clicked() {
                focus_active_worm(camera, core);
                manual = true;
            }
        }
        let scale_before_canvas = camera.physical_scale();
        //Observe the existing canvas owner's eligible wheel input before it
        //consumes that delta. Fit/DPI resize can change scale without a gesture.
        let zoom_was_eligible = ui.input(|input| {
            input.modifiers.alt
                && !input.modifiers.ctrl
                && !input.modifiers.shift
                && !input.modifiers.command
                && input.smooth_scroll_delta.y != 0.0
        });
        let edge_pan = crate::world_pointer::edge_pan(ui.ctx());
        let classic_mouse = crate::world_pointer::mouse_camera(ui.ctx());
        let drag_pan = !edge_pan && !classic_mouse;
        //A map target cursor owns the mouse ahead of 428b30 (4125a4), as the
        //weapon panel does; the input routing already leaves that one out.
        let mouse_camera = classic_mouse && !self.targeting.accepts_map_pointer();
        let canvas = camera_ui::canvas_with_focus(
            ui,
            camera,
            ui.available_size().max(ui::vec2(1.0, 128.0)),
            "Match camera",
            Color32::from_rgb(18, 29, 46),
            !immersive,
            drag_pan,
        );
        let viewport = canvas.response.rect;
        manual |= edge_pan && edge_scroll(ui, camera, viewport);
        if mouse_camera {
            let motion = ui.input(|input| {
                input
                    .focused
                    .then_some([input.pointer.motion.x, input.pointer.motion.y])
            });
            if let Some(motion) = motion
                && let Some([x, y]) = self.mouse_camera.motion(motion, self.follow.quiet())
            {
                //428bf8..428c2e adds the move to the target: the view travels
                //with the mouse, unlike a drag, which carries the world along.
                let scale = camera.scale_points_per_pixel();
                camera.pan_by(-f64::from(x) * scale, -f64::from(y) * scale);
                ui.ctx().request_repaint();
                manual = true;
            }
        }
        //Response focus queries borrow Context again; never nest one inside
        //the input reader, which already holds the same Context lock.
        let canvas_has_focus = canvas.response.has_focus();
        manual |= (drag_pan && canvas.response.dragged())
            || (zoom_was_eligible
                && canvas.response.hovered()
                && camera.physical_scale() != scale_before_canvas)
            || ui.input(|input| {
                canvas_has_focus
                    && input.focused
                    && input.modifiers == ui::Modifiers::NONE
                    && [
                        ui::Key::ArrowLeft,
                        ui::Key::ArrowRight,
                        ui::Key::ArrowUp,
                        ui::Key::ArrowDown,
                    ]
                    .into_iter()
                    .any(|key| input.key_pressed(key))
            });
        if manual {
            let center = camera.source_center();
            self.follow.manual(w2_sim::ground_step::GroundPosition::new(
                (center.x * 65536.0).round() as i32,
                (center.y * 65536.0).round() as i32,
            ));
        }
        let points_per_world = camera.scale_points_per_pixel();
        self.follow.surface([
            (f64::from(viewport.width()) / points_per_world).round() as i32,
            (f64::from(viewport.height()) / points_per_world).round() as i32,
        ]);
        let max_side = ui.ctx().input(|input| input.max_texture_side);
        if usize::from(self.terrain.width) > max_side
            || usize::from(self.terrain.height) > max_side
            || self.environment_scene.exceeds_texture_limit(max_side)
            || self.sprites.iter().any(|sprite| {
                sprite.atlases.iter().any(|atlas| {
                    usize::from(atlas.frames.image().width) > max_side
                        || usize::from(atlas.frames.image().height) > max_side
                })
            })
        {
            return Err("The graphics device cannot display this match's textures.".to_owned());
        }
        let texture_context = ui.ctx().clone();
        let terrain_rgba = self
            .terrain_palette_rgba
            .as_deref()
            .unwrap_or(&self.terrain.rgba);
        let texture = self.terrain_texture.get_or_insert_with(|| {
            texture_context.load_texture(
                "match-terrain",
                self.terrain_gpu_image
                    .clone()
                    .map(ui::ImageData::from)
                    .unwrap_or_else(|| {
                        ui::ColorImage::from_rgba_unmultiplied(
                            [
                                usize::from(self.terrain.width),
                                usize::from(self.terrain.height),
                            ],
                            terrain_rgba,
                        )
                        .into()
                    }),
                camera_ui::texture_options(camera),
            )
        });
        camera_ui::update_sampling(
            ui.ctx(),
            texture,
            self.terrain_gpu_image.as_ref().map_or_else(
                || {
                    Color32::from_rgba_unmultiplied(
                        terrain_rgba[0],
                        terrain_rgba[1],
                        terrain_rgba[2],
                        terrain_rgba[3],
                    )
                },
                ui::IndexedImage::first_pixel,
            ),
            camera,
        );
        let scale = canvas.image_rect.width() / f32::from(self.terrain.width);
        let origin = canvas.image_rect.min;
        let painter = ui
            .painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect()));
        //446803..4468ed shifts only the temporary draw view. The retained
        //follow/input camera and the already-observed host counter stay read-only.
        let draw_camera = envelope_camera::draw_camera(
            camera,
            core.environment_envelope.gain,
            outer_counter,
            self.reduced_motion,
        )?;
        let center = draw_camera.source_center();
        let input_center = camera.source_center();
        let fallback_origin = origin
            + ui::vec2(
                (input_center.x - center.x) as f32,
                (input_center.y - center.y) as f32,
            ) * scale;
        let original_scene = self.environment_scene.prepare_frame(
            core,
            &self.scene_motion,
            painter.clip_rect(),
            [center.x, center.y],
            scale,
        );
        let original_scene = match original_scene {
            Ok(prepared) => prepared,
            Err(error) => {
                ui.add(ui::Label::new(format!("Selected scene retained: {error}")).wrap());
                false
            }
        };
        if original_scene {
            self.environment_scene.set_palette(palette)?;
        }
        let world_view = if original_scene {
            self.environment_scene.world_view()
        } else {
            None
        };
        let project = |point: w2_sim::ground_step::GroundPosition| -> Result<_, String> {
            let [x, y] = match world_view {
                Some(view) => view.position([point.x, point.y])?,
                None => [point.x, point.y],
            };
            Ok(w2_sim::ground_step::GroundPosition { x, y })
        };
        let origin = world_view.map_or(fallback_origin, |view| view.origin());
        let terrain_position = project(w2_sim::ground_step::GroundPosition { x: 0, y: 0 })?;
        let terrain_origin = origin
            + ui::vec2(
                terrain_position.x as f32 / 65536.0,
                terrain_position.y as f32 / 65536.0,
            ) * scale;
        target_proposal = self
            .targeting
            .map_proposal(&canvas.response, &draw_camera, core, world_view)
            .or(target_proposal);
        let crosshair = core.turn.active.and_then(|active| {
            let slot = crate::hotseat_match::controls::physical_slot(active);
            let actor = core.movement().actors()[slot].as_ref()?;
            let up = core.turn.phase == w2_sim::hotseat_match::TurnPhase::Active
                && !core.configuration.cpu_team(active.0)
                && core.controls.selection_present[slot]
                && actor.words().body.contact.landing.entry.word_8c == 0x67
                && self.environment_scene.aim_words(core, slot).style != 0;
            up.then_some(core.controls.shooting[slot].aim)
        });
        self.targeting
            .world_pointer(&canvas.response, &draw_camera, core, world_view, crosshair)
            .publish(ui.ctx());
        let target_cursor =
            self.targeting
                .cursor_point(&canvas.response, &draw_camera, core, world_view);
        self.team_draw.observe_cursor(core, target_cursor);
        if target_cursor.is_none()
            && crate::world_pointer::show_pointer(ui.ctx())
            && canvas.response.hovered()
            && let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
        {
            // Modern controls: the team's own pointer, as the weapon panel
            // draws it, above everything on the battlefield.
            let painter = ui.ctx().layer_painter(ui::LayerId {
                order: ui::Order::Tooltip,
                id: ui::Id::new("match-world-pointer"),
            });
            environment_sprites::paint_pointer_marker(
                &painter,
                &mut self.sprites,
                pointer,
                0x267 + self.team_draw.pointer_team(),
                0xa000,
            )?;
        }
        // Only an open target cursor speaks for the system pointer. Once a
        // click closes it (407b70) the weapon can still accept a target until
        // its shot leaves aiming; the arrow must not flash meanwhile.
        if canvas.response.hovered() {
            let available = self
                .team_draw
                .cursor_sprite()
                .map(|(resource, phase)| {
                    environment_sprites::frame_available(&self.sprites, resource, phase)
                })
                .transpose()?
                .unwrap_or(false);
            if let Some(icon) = targeting::world_system_pointer(target_cursor.is_some(), available)
            {
                canvas
                    .response
                    .ctx
                    .set_hover_cursor(canvas.response.id, icon);
            }
        }
        let motion_fraction = if self.smooth_motion && !self.reduced_motion {
            self.motion_fraction
        } else {
            1.0
        };
        let frame_view = WorldFrameView {
            world_view,
            origin,
            scale,
            motion_offset: ui::Vec2::ZERO,
        };
        self.environment_scene
            .set_aim_reduced_motion(self.reduced_motion);
        let complete_queue = if original_scene {
            //A selected original scene must use its complete committed queue.
            //Propagate preflight failure before painting world submissions;
            //the older preview ordering cannot replace an invalid task tree.
            Some(
                world_queue::prepare_with_root(
                    core,
                    &self.environment_scene,
                    outer_counter,
                    ui.ctx()
                        .data(|data| data.get_temp::<u8>(ui::Id::new("classic129-label-detail")))
                        .unwrap_or(0),
                    world_queue::RootDrawState {
                        clock,
                        caption_phase: core.root_hud().caption_phase_12c(),
                        team_rows: core.root_hud().team_rows(),
                        replay: &replay_packets,
                        team_draw: Some(&self.team_draw),
                    },
                )
                .map_err(|error| format!("Original draw queue unavailable: {error}"))?,
            )
        } else {
            None
        };
        self.strike_render.retain_live(|key| {
            core.projectiles().iter().flatten().any(|entry| {
                (entry.strike_payload
                    || core
                        .configuration
                        .weapons
                        .get(entry.weapon)
                        .is_some_and(|weapon| {
                            matches!(weapon.id.value(), 38 | 48)
                                || common_scene::has_body_art(weapon.id.value())
                        }))
                    && entry.order == key
            })
        });
        if let Some(queue) = complete_queue {
            use crate::hotseat_match::runtime::presentation::environment::SceneDraw;
            use world_queue::Draw;
            for submission in queue {
                if Self::paint_original_announcement(
                    ui,
                    viewport,
                    [viewport.width() as i32, 480],
                    core,
                    (outer_counter, self.replay_overlay.visibility()),
                    (palette, &self.stock_visibility),
                    &submission.draw,
                ) {
                    continue;
                }
                match submission.draw {
                    Draw::PreAction { .. } => {
                        unreachable!("handled by the actual screen recipient")
                    }
                    //The root pointer is retained in the SAME CRT permutation.
                    //Its supported host HUD remains painted below; this does
                    //not claim the unported native HUD bitmap/occlusion gate.
                    Draw::Root(_marker) => {}
                    Draw::Replay(packet) => {
                        crate::desktop::match_ui::ReplayOverlay::paint_submission_with_colours(
                            ui,
                            viewport,
                            &core.resources.match_ui_art,
                            packet,
                            palette.words()[0],
                            |rgb| {
                                palette.colour(
                                crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
                                rgb,
                            )
                            },
                        )?;
                    }
                    Draw::Scene(SceneDraw::Terrain) => {
                        self.environment_scene.terrain_painter(&painter).image(
                            texture.id(),
                            Rect::from_min_size(
                                terrain_origin,
                                ui::vec2(
                                    f32::from(self.terrain.width),
                                    f32::from(self.terrain.height),
                                ) * scale,
                            ),
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    Draw::Scene(draw) => {
                        if let Some(request) =
                            self.environment_scene.paint_submission(&painter, draw)
                        {
                            environment_sprites::paint_admitted(
                                &painter,
                                &mut self.sprites,
                                request,
                            )?;
                        }
                    }
                    Draw::World(WorldFrameDraw::Actor { slot }) => Self::paint_world_actor(
                        &mut self.sprites,
                        WorldPaintContext {
                            ui,
                            core,
                            camera,
                            painter: &painter,
                            transforms: &self.transforms,
                            fraction: motion_fraction,
                            frame: frame_view.with_motion(self.transforms.painted(
                                super::super::engine::common_registry::RegistryEntity::Actor {
                                    slot: slot as u8,
                                },
                                motion_fraction,
                            ))?,
                        },
                        slot,
                        false,
                    )?,
                    Draw::World(WorldFrameDraw::Projectile { slot, placed }) => {
                        let projectile = core
                            .projectiles()
                            .get(slot)
                            .and_then(Option::as_ref)
                            .ok_or(
                                "The sorted projectile admission no longer has its committed body.",
                            )?;
                        Self::paint_world_projectile(
                            &mut self.sprites,
                            &mut self.strike_render,
                            WorldPaintContext { ui, core, camera, painter: &painter, transforms: &self.transforms, fraction: motion_fraction,
                                frame: frame_view.with_motion(self.transforms.painted(
                                    super::super::engine::common_registry::RegistryEntity::Projectile { slot: slot as u16, order: projectile.order }, motion_fraction))? },
                            projectile,
                            submission.order,
                            placed,
                            fire_preferences,
                        )?;
                    }
                    Draw::World(WorldFrameDraw::Grave { slot, words }) => world_queue::paint_grave(
                        &painter,
                        &mut self.sprites,
                        core,
                        slot,
                        words,
                        frame_view.with_motion(self.transforms.painted(
                            super::super::engine::common_registry::RegistryEntity::Grave {
                                slot: slot as u16,
                                order: 0,
                            },
                            motion_fraction,
                        ))?,
                    )?,
                    mut overlay => {
                        let mut overlay_frame = frame_view;
                        if let Some(owner) = world_queue::fuse_owner(submission.owner, &overlay) {
                            overlay_frame = frame_view
                                .with_motion(self.transforms.painted(owner, motion_fraction))?;
                        }
                        if let Some(
                            super::super::engine::common_registry::RegistryEntity::Actor { slot },
                        ) = submission.owner
                        {
                            let slot = usize::from(slot);
                            match &mut overlay {
                                Draw::Line(points) => {
                                    *points = self.transforms.line(slot, points, motion_fraction)
                                }
                                Draw::Label { .. } | Draw::HealthNotice { .. } => {
                                    overlay_frame = frame_view.with_motion(self.transforms.painted(
                                        super::super::engine::common_registry::RegistryEntity::Actor { slot: slot as u8 }, motion_fraction))?;
                                }
                                Draw::Sprite {
                                    position,
                                    resource: 0x1db,
                                    ..
                                } => {
                                    overlay_frame = frame_view.with_motion(self.transforms.tip(
                                        slot,
                                        *position,
                                        motion_fraction,
                                    ))?;
                                }
                                _ => {}
                            }
                        }
                        world_queue::paint_overlay(
                            overlay,
                            &painter,
                            &mut self.sprites,
                            ui,
                            core,
                            overlay_frame,
                            palette,
                        )?;
                    }
                }
            }
        } else {
            if original_scene {
                self.environment_scene.paint(
                    &painter,
                    crate::hotseat_match::runtime::presentation::environment::ScenePass::BeforeTerrain,
                );
            }
            let terrain_painter = if original_scene {
                self.environment_scene.terrain_painter(&painter)
            } else {
                painter.clone()
            };
            terrain_painter.image(
                texture.id(),
                Rect::from_min_size(
                    terrain_origin,
                    ui::vec2(
                        f32::from(self.terrain.width),
                        f32::from(self.terrain.height),
                    ) * scale,
                ),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            if original_scene {
                self.environment_scene.paint(
                    &painter,
                    crate::hotseat_match::runtime::presentation::environment::ScenePass::AfterTerrain,
                );
            }
            if original_scene
                && let Err(error) = environment_sprites::paint(
                    &painter,
                    &mut self.sprites,
                    self.environment_scene.emitted_sprites(),
                )
            {
                ui.add(ui::Label::new(error).wrap());
            }
            if !original_scene {
                crate::hotseat_match::runtime::presentation::environment::water_overlay(
                    &painter,
                    origin,
                    scale,
                    self.terrain.width,
                    core.movement().environment().waterline,
                );
            }
            // Retain entity/child traversal and one depth sort even when the
            // optional scene root is unavailable.
            for submission in world_queue::prepare_projectile_fallback_with_root(
                core,
                world_queue::RootDrawState {
                    clock,
                    caption_phase: core.root_hud().caption_phase_12c(),
                    team_rows: core.root_hud().team_rows(),
                    replay: &replay_packets,
                    team_draw: Some(&self.team_draw),
                },
            )? {
                if Self::paint_original_announcement(
                    ui,
                    viewport,
                    [viewport.width() as i32, 480],
                    core,
                    (outer_counter, self.replay_overlay.visibility()),
                    (palette, &self.stock_visibility),
                    &submission.draw,
                ) {
                    continue;
                }
                if let world_queue::Draw::Replay(packet) = submission.draw {
                    crate::desktop::match_ui::ReplayOverlay::paint_submission_with_colours(
                        ui,
                        viewport,
                        &core.resources.match_ui_art,
                        packet,
                        palette.words()[0],
                        |rgb| {
                            palette.colour(crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One, rgb)
                        },
                    )?;
                } else if let world_queue::Draw::Root(_) = submission.draw {
                    //Other root HUD roles retain their existing painter below.
                } else if let world_queue::Draw::World(WorldFrameDraw::Actor { slot }) =
                    submission.draw
                {
                    Self::paint_world_actor(
                        &mut self.sprites,
                        WorldPaintContext {
                            ui,
                            core,
                            camera,
                            painter: &painter,
                            transforms: &self.transforms,
                            fraction: motion_fraction,
                            frame: frame_view.with_motion(self.transforms.painted(
                                super::super::engine::common_registry::RegistryEntity::Actor {
                                    slot: slot as u8,
                                },
                                motion_fraction,
                            ))?,
                        },
                        slot,
                        true,
                    )?;
                } else if let world_queue::Draw::World(WorldFrameDraw::Projectile {
                    slot,
                    placed,
                }) = submission.draw
                {
                    let projectile = core.projectiles()[slot]
                        .as_ref()
                        .ok_or("Missing preview projectile owner.")?;
                    Self::paint_world_projectile(
                        &mut self.sprites,
                        &mut self.strike_render,
                        WorldPaintContext {
                            ui,
                            core,
                            camera,
                            painter: &painter,
                            transforms: &self.transforms,
                            fraction: motion_fraction,
                            frame: frame_view.with_motion(self.transforms.painted(
                                super::super::engine::common_registry::RegistryEntity::Projectile {
                                    slot: slot as u16,
                                    order: projectile.order,
                                },
                                motion_fraction,
                            ))?,
                        },
                        projectile,
                        submission.order,
                        placed,
                        fire_preferences,
                    )?;
                } else if let world_queue::Draw::World(WorldFrameDraw::Grave { slot, words }) =
                    submission.draw
                {
                    world_queue::paint_grave(
                        &painter,
                        &mut self.sprites,
                        core,
                        slot,
                        words,
                        frame_view.with_motion(self.transforms.painted(
                            super::super::engine::common_registry::RegistryEntity::Grave {
                                slot: slot as u16,
                                order: 0,
                            },
                            motion_fraction,
                        ))?,
                    )?;
                } else {
                    let overlay_frame =
                        match world_queue::fuse_owner(submission.owner, &submission.draw) {
                            Some(owner) => frame_view
                                .with_motion(self.transforms.painted(owner, motion_fraction))?,
                            None => frame_view,
                        };
                    world_queue::paint_overlay(
                        submission.draw,
                        &painter,
                        &mut self.sprites,
                        ui,
                        core,
                        overlay_frame,
                        palette,
                    )?;
                }
            }
            if original_scene {
                self.environment_scene.paint(
                    &painter,
                    crate::hotseat_match::runtime::presentation::environment::ScenePass::AfterActors,
                );
            }
        }
        let original_target = core.turn.active.is_some_and(|(team, _)| {
            self.sprites
                .iter()
                .any(|sprite| sprite.resource == 0x26d + u32::from(team))
        });
        if !original_target {
            targeting::marker(&painter, core, origin, scale, world_view)?;
        }
        let inks = core::array::from_fn::<_, 6, _>(|index| {
            core.configuration.teams.get(index).and_then(|team| {
                core.resources
                    .team_label_styles
                    .style(team.raw_team + 8)
                    .and_then(FontInkStyle::single_rgb)
            })
        });
        let hud = crate::desktop::match_ui::observe_normal(
            core,
            core.sudden_death.round_ms,
            core.sudden_death.active,
            inks,
            clock,
        );
        let wind = self.environment_wind_snapshot();
        crate::desktop::match_ui::paint_hud_at(
            ui,
            viewport,
            &hud,
            crate::desktop::match_ui::HudPresentation {
                clock_visibility: self.clock_motion.visibility(),
                palette_key: palette.words(),
                colour: &|rgb| {
                    palette.colour(
                        crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
                        rgb,
                    )
                },
            },
            |selector| {
                core.resources
                    .team_label_styles
                    .style(selector)
                    .map(FontInkStyle::bitmap)
                    .or_else(|| core.resources.match_ui_art.clock_font(selector))
            },
            crate::desktop::match_ui::WindGaugeSnapshot {
                current_wind: wind.current_wind,
                wind_visibility: wind.wind_visibility,
                drift_phase: wind.drift_phase,
            },
            &core.resources.match_ui_art,
        );
        //Both optional-scene routes paint TV exactly once in the sorted union.
        self.replay_overlay
            .describe(ui, viewport, &core.resources.match_ui_art, true);
        Ok(target_proposal)
    }
}

/// The authoritative body uses16.16 positions; ViewerCamera uses source pixels.
/// Presentation conversion never modifies the body or any canonical field.
fn focus_active_worm(camera: &mut ViewerCamera, core: &MatchCore) {
    if let Some(actor) = core
        .turn
        .active
        .map(super::super::controls::physical_slot)
        .and_then(|slot| core.movement().actors()[slot].as_ref())
    {
        let point = actor.words().body.contact.landing.position;
        camera.focus_source(
            f64::from(point.x) / 65536.0,
            f64::from(point.y.wrapping_sub(32 << 16)) / 65536.0,
            4.0,
        );
    }
}

/// Move the camera while the pointer rests near an edge of the battlefield,
/// faster the closer it is. Returns whether the camera moved.
fn edge_scroll(ui: &ui::Ui, camera: &mut ViewerCamera, viewport: ui::Rect) -> bool {
    /// Points per second at the very edge.
    const SPEED: f32 = 900.0;
    let Some((pointer, dt)) = ui.input(|input| {
        let pointer = input.pointer.hover_pos().filter(|_| input.focused)?;
        Some((pointer, input.predicted_dt.clamp(0.0, 0.1)))
    }) else {
        return false;
    };
    if !viewport.contains(pointer) {
        return false;
    }
    let margin = (viewport.width().min(viewport.height()) * 0.05).clamp(12.0, 40.0);
    let push = |low: f32, high: f32, at: f32| {
        if at < low + margin {
            (low + margin - at) / margin
        } else if at > high - margin {
            (high - margin - at) / margin
        } else {
            0.0
        }
    };
    let x = push(viewport.left(), viewport.right(), pointer.x).clamp(-1.0, 1.0);
    let y = push(viewport.top(), viewport.bottom(), pointer.y).clamp(-1.0, 1.0);
    if x == 0.0 && y == 0.0 {
        return false;
    }
    camera.pan_by(f64::from(x * SPEED * dt), f64::from(y * SPEED * dt));
    ui.ctx().request_repaint();
    true
}
