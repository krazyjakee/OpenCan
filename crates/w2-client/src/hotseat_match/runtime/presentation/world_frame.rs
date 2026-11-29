//! Complete sorted world/scene queue painting and fallback queue painting.
use super::super::super::engine::common_registry::RegistryEntity;
use super::environment::{PaletteGroup, PaletteTransform, SceneDraw, ScenePass};
use super::*;

pub(super) struct WorldFrameArgs<'a> {
    pub(super) core: &'a MatchCore,
    pub(super) painter: &'a ui::Painter,
    pub(super) viewport: Rect,
    pub(super) terrain_texture: ui::TextureId,
    pub(super) terrain_origin: ui::Pos2,
    pub(super) origin: ui::Pos2,
    pub(super) scale: f32,
    pub(super) frame_view: WorldFrameView,
    pub(super) smooth_motion: bool,
    pub(super) motion_fraction: f64,
    pub(super) original_scene: bool,
    pub(super) outer_counter: u32,
    pub(super) palette: PaletteTransform,
    pub(super) clock: crate::desktop::match_ui::ClockState,
    pub(super) replay_packets: &'a [crate::desktop::match_ui::ReplaySubmission],
    pub(super) fire_preferences:
        Option<super::super::super::engine::fire_hazards::presentation::FirePresentation>,
}

fn paint_terrain_quad(painter: &ui::Painter, size: [u16; 2], args: &WorldFrameArgs<'_>) {
    painter.image(
        args.terrain_texture,
        Rect::from_min_size(
            args.terrain_origin,
            ui::vec2(f32::from(size[0]), f32::from(size[1])) * args.scale,
        ),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

impl MatchPresentation {
    pub(super) fn paint_world_frame(
        &mut self,
        ui: &mut ui::Ui,
        complete_queue: Option<Vec<world_queue::Submission>>,
        args: WorldFrameArgs<'_>,
    ) -> Result<(), String> {
        if let Some(queue) = complete_queue {
            return self.paint_world_submissions(ui, queue, &args, false);
        }
        if args.original_scene {
            self.environment_scene
                .paint(args.painter, ScenePass::BeforeTerrain);
        }
        let terrain_painter = if args.original_scene {
            self.environment_scene.terrain_painter(args.painter)
        } else {
            args.painter.clone()
        };
        paint_terrain_quad(
            &terrain_painter,
            [self.terrain.width, self.terrain.height],
            &args,
        );
        if args.original_scene {
            self.environment_scene
                .paint(args.painter, ScenePass::AfterTerrain);
        }
        if args.original_scene
            && let Err(error) = environment_sprites::paint(
                args.painter,
                &mut self.sprites,
                &self.sprite_index,
                self.environment_scene.emitted_sprites(),
            )
        {
            ui.add(ui::Label::new(error).wrap());
        }
        if !args.original_scene {
            super::environment::water_overlay(
                args.painter,
                args.origin,
                args.scale,
                self.terrain.width,
                args.core.movement().environment().waterline,
            );
        }
        // Retain entity/child traversal and one depth sort even when the
        // optional scene root is unavailable.
        let fallback_queue = world_queue::prepare_projectile_fallback_with_root(
            args.core,
            world_queue::RootDrawState {
                clock: args.clock,
                caption_phase: args.core.root_hud().caption_phase_12c(),
                team_rows: args.core.root_hud().team_rows(),
                replay: args.replay_packets,
                team_draw: Some(&self.team_draw),
            },
        )?;
        self.paint_world_submissions(ui, fallback_queue, &args, true)?;
        if args.original_scene {
            self.environment_scene
                .paint(args.painter, ScenePass::AfterActors);
        }
        Ok(())
    }

    fn paint_world_submissions(
        &mut self,
        ui: &mut ui::Ui,
        queue: Vec<world_queue::Submission>,
        args: &WorldFrameArgs<'_>,
        fallback: bool,
    ) -> Result<(), String> {
        use world_queue::Draw;
        let camera = self.camera.as_ref().expect("initialized match camera");
        for submission in queue {
            if Self::paint_original_announcement(
                ui,
                args.viewport,
                [args.viewport.width() as i32, 480],
                args.core,
                (args.outer_counter, self.replay_overlay.visibility()),
                (args.palette, &self.stock_visibility),
                &submission.draw,
            ) {
                continue;
            }
            match submission.draw {
                Draw::PreAction { .. } if !fallback => {
                    unreachable!("handled by the actual screen recipient")
                }
                //The root pointer is retained in the SAME CRT permutation.
                //Its supported host HUD remains painted below; this does
                //not claim the unported native HUD bitmap/occlusion gate.
                Draw::Root(_marker) => {}
                Draw::Replay(packet) => {
                    crate::desktop::match_ui::ReplayOverlay::paint_submission_with_colours(
                        ui,
                        args.viewport,
                        &args.core.resources.match_ui_art,
                        packet,
                        args.palette.words()[0],
                        |rgb| args.palette.colour(PaletteGroup::One, rgb),
                    )?;
                }
                Draw::Scene(SceneDraw::Terrain) if !fallback => {
                    paint_terrain_quad(
                        &self.environment_scene.terrain_painter(args.painter),
                        [self.terrain.width, self.terrain.height],
                        args,
                    );
                }
                Draw::Scene(draw) if !fallback => {
                    if let Some(request) =
                        self.environment_scene.paint_submission(args.painter, draw)
                    {
                        environment_sprites::paint_admitted(
                            args.painter,
                            &mut self.sprites,
                            &self.sprite_index,
                            request,
                        )?;
                    }
                }
                Draw::World(WorldFrameDraw::Actor { slot }) => Self::paint_world_actor(
                    (&mut self.sprites, &self.sprite_index),
                    WorldPaintContext {
                        ui,
                        core: args.core,
                        camera,
                        painter: args.painter,
                        transforms: &self.transforms,
                        fraction: args.motion_fraction,
                        frame: args.frame_view.with_motion(self.transforms.painted(
                            RegistryEntity::Actor { slot: slot as u8 },
                            args.motion_fraction,
                            args.smooth_motion,
                        ))?,
                    },
                    slot,
                    fallback,
                )?,
                Draw::World(WorldFrameDraw::Projectile { slot, placed }) => {
                    let missing = if fallback {
                        "Missing preview projectile owner."
                    } else {
                        "The sorted projectile admission no longer has its committed body."
                    };
                    let projectile = args
                        .core
                        .projectiles()
                        .get(slot)
                        .and_then(Option::as_ref)
                        .ok_or(missing)?;
                    Self::paint_world_projectile(
                        (&mut self.sprites, &self.sprite_index),
                        &mut self.strike_render,
                        WorldPaintContext {
                            ui,
                            core: args.core,
                            camera,
                            painter: args.painter,
                            transforms: &self.transforms,
                            fraction: args.motion_fraction,
                            frame: args.frame_view.with_motion(self.transforms.painted(
                                RegistryEntity::Projectile {
                                    slot: slot as u16,
                                    order: projectile.order,
                                },
                                args.motion_fraction,
                                args.smooth_motion,
                            ))?,
                        },
                        projectile,
                        submission.order,
                        placed,
                        args.fire_preferences,
                    )?;
                }
                Draw::World(WorldFrameDraw::Grave { slot, words }) => world_queue::paint_grave(
                    args.painter,
                    (&mut self.sprites, &self.sprite_index),
                    args.core,
                    slot,
                    words,
                    args.frame_view.with_motion(self.transforms.painted(
                        RegistryEntity::Grave {
                            slot: slot as u16,
                            order: 0,
                        },
                        args.motion_fraction,
                        args.smooth_motion,
                    ))?,
                )?,
                mut overlay => {
                    let mut overlay_frame = args.frame_view;
                    if let Some(owner) = world_queue::fuse_owner(submission.owner, &overlay) {
                        overlay_frame = args.frame_view.with_motion(self.transforms.painted(
                            owner,
                            args.motion_fraction,
                            args.smooth_motion,
                        ))?;
                    }
                    if args.smooth_motion
                        && let Draw::MovingText { bitmap, .. } = &overlay
                    {
                        let (slot, order) = bitmap.cache();
                        let current = args
                            .core
                            .environment_scene_tasks()
                            .slots
                            .get(usize::from(slot))
                            .and_then(Option::as_ref)
                            .filter(|child| child.order == order)
                            .map(|child| {
                                w2_sim::ground_step::GroundPosition::new(
                                    child.words[0],
                                    child.words[1],
                                )
                            });
                        if let Some(current) = current {
                            overlay_frame = args.frame_view.with_motion(
                                self.environment_scene.scene_task_motion(
                                    usize::from(slot),
                                    order,
                                    current,
                                    args.motion_fraction,
                                ),
                            )?;
                        }
                    }
                    if !fallback && let Some(RegistryEntity::Actor { slot }) = submission.owner {
                        let slot = usize::from(slot);
                        match &mut overlay {
                            Draw::Line(points) => {
                                *points = self.transforms.line(slot, points, args.motion_fraction)
                            }
                            Draw::Label { .. } | Draw::HealthNotice { .. } => {
                                overlay_frame =
                                    args.frame_view.with_motion(self.transforms.painted(
                                        RegistryEntity::Actor { slot: slot as u8 },
                                        args.motion_fraction,
                                        args.smooth_motion,
                                    ))?;
                            }
                            Draw::Sprite {
                                position,
                                resource: 0x1db,
                                ..
                            } => {
                                overlay_frame = args.frame_view.with_motion(
                                    self.transforms.tip(slot, *position, args.motion_fraction),
                                )?;
                            }
                            _ => {}
                        }
                    }
                    world_queue::paint_overlay(
                        overlay,
                        args.painter,
                        (&mut self.sprites, &self.sprite_index),
                        ui,
                        args.core,
                        overlay_frame,
                        args.palette,
                    )?;
                }
            }
        }
        Ok(())
    }
}
