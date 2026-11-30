//! Bounded decoded caches borrowing committed match state; never a simulator.

mod atlas_palette;
mod camera_step;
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
mod replay_state;
pub(in crate::hotseat_match) mod slope_pose;
mod sprites;
mod targeting;
mod team_draw;
mod team_identity;
mod team_labels;
mod transforms;
mod world_frame;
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
pub(super) use replay_state::{EnvironmentBaseCheckpoint, ReplayPresentationState};
pub(in crate::hotseat_match) use sprites::PreparedSprites;
use sprites::Sprite;
use std::collections::HashMap;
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
    sprite_index: HashMap<u32, usize>,
    max_sprite_side: usize,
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
        self.transforms.committed(core, receipt);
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
            self.environment_scene.snap_motion();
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
            &self.sprite_index,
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
        self.environment_scene.snap_motion();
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

    pub(super) fn draw_match_menu_marker(
        &mut self,
        painter: &ui::Painter,
        position: ui::Pos2,
    ) -> Result<bool, String> {
        environment_sprites::paint_menu_marker(
            painter,
            &mut self.sprites,
            &self.sprite_index,
            position,
        )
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
        let mut sprite_index = HashMap::with_capacity(sprites.len());
        let mut max_sprite_side = 0usize;
        for (slot, sprite) in sprites.iter().enumerate() {
            sprite_index.entry(sprite.resource).or_insert(slot);
            for atlas in &sprite.atlases {
                let image = atlas.frames.image();
                max_sprite_side = max_sprite_side
                    .max(usize::from(image.width))
                    .max(usize::from(image.height));
            }
        }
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
            sprite_index,
            max_sprite_side,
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

    pub(super) fn target_feedback(&mut self, message: String) {
        self.targeting.feedback(message);
    }
    pub(super) fn arm_target_cursor(&mut self) {
        self.targeting.arm_map();
    }
    pub(super) fn target_cursor_armed_for(
        &self,
        core: &MatchCore,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> bool {
        self.targeting.cursor_armed_for(core, weapon)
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
    /// controls. A standalone viewport draws it here instead. w2-ui owns the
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
                        .sprite_index
                        .contains_key(&(spark.resource as u32 & 0xffff))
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
        let canvas = self.step_camera(ui, core, immersive)?;
        let viewport = canvas.response.rect;
        let max_side = ui.ctx().input(|input| input.max_texture_side);
        if usize::from(self.terrain.width) > max_side
            || usize::from(self.terrain.height) > max_side
            || self.environment_scene.exceeds_texture_limit(max_side)
            || self.max_sprite_side > max_side
        {
            return Err("The graphics device cannot display this match's textures.".to_owned());
        }
        let camera = self.camera.as_ref().expect("initialized match camera");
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
        let terrain_texture = texture.id();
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
        let smooth_motion = self.smooth_motion && !self.reduced_motion;
        let motion_fraction = if smooth_motion {
            self.motion_fraction
        } else {
            1.0
        };
        let original_scene = self.environment_scene.prepare_frame(
            core,
            &self.scene_motion,
            painter.clip_rect(),
            [center.x, center.y],
            scale,
            smooth_motion.then_some(motion_fraction),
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
                &self.sprite_index,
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
                    environment_sprites::frame_available(
                        &self.sprites,
                        &self.sprite_index,
                        resource,
                        phase,
                    )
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
        self.paint_world_frame(
            ui,
            complete_queue,
            world_frame::WorldFrameArgs {
                core,
                painter: &painter,
                viewport,
                terrain_texture,
                terrain_origin,
                origin,
                scale,
                frame_view,
                smooth_motion,
                motion_fraction,
                original_scene,
                outer_counter,
                palette,
                clock,
                replay_packets: &replay_packets,
                fire_preferences,
            },
        )?;
        let original_target = core
            .turn
            .active
            .is_some_and(|(team, _)| self.sprite_index.contains_key(&(0x26d + u32::from(team))));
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
            &inks,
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
