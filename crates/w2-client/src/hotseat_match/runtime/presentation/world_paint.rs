//! World actor/projectile painting and physical draw-key resolution.
use super::*;
use crate::StringErr;

impl MatchPresentation {
    pub(super) fn paint_world_actor(
        sprites: &mut [Sprite],
        context: WorldPaintContext<'_>,
        slot: usize,
        legacy_decorations: bool,
    ) -> Result<(), String> {
        let WorldPaintContext {
            ui,
            core,
            camera,
            painter,
            frame,
            transforms,
            fraction,
        } = context;
        let WorldFrameView {
            world_view,
            origin,
            scale,
            ..
        } = frame;
        let project = |point| frame.project(point);
        let texture_context = ui.ctx().clone();
        let actor = core
            .movement()
            .actors()
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or("The admitted actor identity is no longer live.")?;
        let words = actor.words();
        if legacy_decorations
            && let Some(line) = crate::hotseat_match::engine::ninja_rope::presentation::rope_line(
                actor,
                &core.controls.rope[slot],
            )?
        {
            let points = transforms.line(slot, line.points(), fraction);
            let points: Vec<_> = points
                .iter()
                .map(|point| {
                    let [x, y] = match world_view {
                        Some(view) => view.line_position([point.x, point.y])?,
                        None => [point.x, point.y],
                    };
                    Ok::<_, String>(
                        origin - frame.motion_offset
                            + ui::vec2(x as f32 / 65536.0, y as f32 / 65536.0) * scale,
                    )
                })
                .collect::<Result<_, _>>()?;
            painter.add(ui::Shape::line(
                points,
                ui::Stroke::new(scale.max(1.0), Color32::from_rgb(208, 184, 112)),
            ));
        }
        if words.body.contact.landing.entry.word_8c == 0x83
            && words.provider.current.resource_8 != 0x11
        {
            return Err(
                "The committed drowning actor has no checked Water0x11 provider.".to_owned(),
            );
        }
        let provider = words.provider.current;
        //41c153 swaps in the family's uphill/downhill row from the committed
        //1a4 slope latch (or the torch's220 aim). An archive without that
        //registered row keeps the flat pose rather than drawing nothing.
        let drawn = super::slope_pose::drawn_resource(
            provider.resource_8,
            actor.reconcile().word_1a4,
            core.controls.shooting[slot].aim,
        );
        let prepared = sprites
            .iter()
            .position(|sprite| sprite.resource == drawn)
            .or_else(|| {
                sprites
                    .iter()
                    .position(|sprite| sprite.resource == provider.resource_8)
            })
            .ok_or("The committed worm pose has no prepared sprite.")?;
        let sprite = &mut sprites[prepared];
        let index = usize::from(
            select_index(
                sprite.aggregate,
                if words.body.contact.landing.entry.word_8c == 0x6f {
                    //421ba0 reads the same authoritative180. Presentation
                    //samples committed position on either side of Teleport;
                    //there is no history lerp through intervening terrain.
                    w2_sim::mobility_tools::teleport_draw_phase(
                        core.controls.mobility[slot].teleport.clock_180,
                    ) as u32
                } else {
                    provider.phase_c
                },
            )
            .string_err()?,
        );
        let Some(index) = sprite.frame_slots[index] else {
            return Ok(());
        };
        let atlas = &mut sprite.atlases[index / MAX_ATLAS_FRAMES];
        let selected = atlas
            .frames
            .frame(index % MAX_ATLAS_FRAMES)
            .expect("checked prepared frame");
        let image = atlas.frames.image();
        let rgba = atlas.palette_rgba.as_deref().unwrap_or(&image.rgba);
        let texture = atlas.texture.get_or_insert_with(|| {
            texture_context.load_texture(
                "match-worm",
                atlas
                    .gpu_image
                    .clone()
                    .map(ui::ImageData::from)
                    .unwrap_or_else(|| {
                        ui::ColorImage::from_rgba_unmultiplied(
                            [usize::from(image.width), usize::from(image.height)],
                            rgba,
                        )
                        .into()
                    }),
                camera_ui::texture_options(camera),
            )
        });
        camera_ui::update_sampling(
            ui.ctx(),
            texture,
            atlas.gpu_image.as_ref().map_or_else(
                || Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]),
                ui::IndexedImage::first_pixel,
            ),
            camera,
        );
        //Complete41c0c0 XORs the horizontal mirror flag for POSITIVE
        //1a0. The prepared source art faces left; +1 is actual rightward
        //movement/fire. Keep placement and UV orientation on this same flag.
        let reversed = (words.body.contact.word_1a0 as i32) > 0;
        let flat_walk = words.body.contact.landing.entry.word_8c == 0x66
            && provider.resource_8 == w2_sim::walk::WALK_SPRITE_ID;
        let mut draw_position = words.body.contact.landing.position;
        let sprite_origin = if flat_walk {
            //41c0c0 draws flat walking at1e4: the frames already travel inside
            //their canvas. Adding collision X doubles that travel and snaps
            //back when the animation wraps. Its sub-tick X offset has the same
            //problem: it resets while a held animation frame stays unchanged.
            //Keep horizontal travel at the committed animation cadence, with
            //the frame and cycle origin changing together. Y still interpolates.
            draw_position.x = words.control.word_1e4;
            origin - ui::vec2(frame.motion_offset.x, 0.0)
        } else {
            origin
        };
        let position = project(draw_position)?;
        let geometry = w2_render::placement::place_sprite_geometry(
            u32::from(selected.info.width),
            u32::from(selected.info.height),
            w2_render::placement::SpritePlacement {
                world_x: position.x,
                world_y: position.y,
                offset_x: selected.info.offset_x,
                offset_y: selected.info.offset_y,
                direction: if reversed {
                    w2_render::indexed::IndexedDirection::ReverseX
                } else {
                    w2_render::indexed::IndexedDirection::Forward
                },
                center_x: 0,
                center_y: 0,
            },
        );
        let rect = Rect::from_min_size(
            sprite_origin + ui::vec2(geometry.dx as f32, geometry.dy as f32) * scale,
            ui::vec2(
                f32::from(selected.info.width),
                f32::from(selected.info.height),
            ) * scale,
        );
        let left = selected.left as f32 / f32::from(image.width);
        let right =
            (selected.left + usize::from(selected.info.width)) as f32 / f32::from(image.width);
        let (left, right) = if reversed {
            (right, left)
        } else {
            (left, right)
        };
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(
                pos2(left, selected.top as f32 / f32::from(image.height)),
                pos2(
                    right,
                    (selected.top + usize::from(selected.info.height)) as f32
                        / f32::from(image.height),
                ),
            ),
            Color32::WHITE,
        );
        if legacy_decorations {
            team_labels::draw(ui, painter, core, actor, slot, rect);
        }
        Ok(())
    }

    pub(super) fn paint_world_projectile(
        sprites: &mut [Sprite],
        strike_render: &mut crate::hotseat_match::engine::air_strikes::StrikeRenderCache,
        context: WorldPaintContext<'_>,
        projectile: &crate::hotseat_match::engine::MatchProjectile,
        draw_order: u32,
        placed: Option<[i32; 6]>,
        fire_preferences: Option<
            crate::hotseat_match::engine::fire_hazards::presentation::FirePresentation,
        >,
    ) -> Result<(), String> {
        let WorldPaintContext {
            ui,
            core,
            camera,
            painter,
            frame,
            ..
        } = context;
        let WorldFrameView { origin, scale, .. } = frame;
        let project = |point| frame.project(point);
        let texture_context = ui.ctx().clone();
        let shown = if let Some(words) = placed {
            Some(words)
        } else if let Some(debris) = projectile.common_debris {
            Some(debris.presentation_words())
        } else if let Some(flame) = projectile.flame {
            Some(fire_preferences.unwrap_or_default().flame_packet(&flame))
        } else if let Some(spark) = projectile.fire_spark {
            if !fire_preferences
                .unwrap_or_default()
                .admit_decorative_particle()
            {
                return Ok(());
            }
            let packet = spark.presentation_words();
            if !sprites
                .iter()
                .any(|sprite| sprite.resource == (packet[4] as u32 & 0xffff))
            {
                let position = project(w2_sim::ground_step::GroundPosition::new(
                    packet[1], packet[2],
                ))?;
                painter.circle_filled(
                    origin
                        + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0)
                            * scale,
                    (scale * 0.75).max(1.0),
                    Color32::from_rgb(255, 180, 45),
                );
                return Ok(());
            }
            Some(packet)
        } else if let Some(carrier) = projectile.strike_carrier {
            let settings = core.configuration.weapons[projectile.weapon]
                .strike
                .ok_or("The committed carrier has no checked strike presentation profile.")?;
            let words = carrier.draw_words(settings.carrier);
            if words[4] & 0xffff == 0 {
                return Ok(());
            }
            Some(words.map(|word| word as i32))
        } else if projectile.strike_payload {
            let settings = core.configuration.weapons[projectile.weapon]
                .strike
                .ok_or("The committed strike payload has no checked presentation profile.")?;
            let state = projectile
                .strike_sprite
                .ok_or("The committed strike payload has no retained sprite state.")?;
            let words = strike_render.render_words(
                projectile.order,
                settings.payload.visual(),
                state,
                &projectile.body,
                draw_order,
            )?;
            Some(words.map(|word| word as i32))
        } else if matches!(
            core.configuration.weapons[projectile.weapon].id.value(),
            38 | 48
        ) {
            Some(
                crate::hotseat_match::engine::special_weapons::render_words(
                    strike_render,
                    core.configuration.weapons[projectile.weapon].id.value(),
                    projectile,
                    draw_order,
                )?
                .map(|word| word as i32),
            )
        } else if let Some(animal) = projectile.animal {
            let profile = core.configuration.weapons[projectile.weapon]
                .animal
                .ok_or("The committed animal has no checked presentation profile.")?;
            let shown = crate::hotseat_match::engine::animals::animal_presentation(
                &profile,
                &animal,
                &projectile.body,
                core.movement().accepted_counter(),
            )?;
            Some(shown.render_words(crate::hotseat_match::resources::animal_static_resource)?)
        } else if projectile.packet[8] != 0
            && let Some(child) = core.configuration.weapons[projectile.weapon]
                .animal
                .and_then(|settings| settings.offspring)
        {
            // 436830 kind1; a wet/EC body shows its static Water row at phase0.
            let wet = projectile.body.wet_word != 0 || projectile.body.guard_ec != 0;
            Some([
                0,
                projectile.body.position.x,
                projectile.body.position.y,
                0,
                if wet { child.wet_sprite } else { child.sprite } as i32,
                if wet {
                    0
                } else {
                    projectile.body.angular_phase
                },
            ])
        } else {
            projectile.dragon_ball.map(|task| {
                let shown = task.presentation();
                [
                    0,
                    shown.position[0],
                    shown.position[1],
                    0,
                    shown.resource as i32,
                    shown.phase,
                ]
            })
        };
        let shown = match shown {
            Some(words) => words,
            None if common_scene::has_body_art(
                core.configuration.weapons[projectile.weapon].id.value(),
            ) =>
            {
                common_scene::body_render_words(
                    strike_render,
                    core.configuration.weapons[projectile.weapon].id.value(),
                    projectile.order,
                    projectile.packet,
                    &projectile.body,
                    draw_order,
                    core.movement().accepted_counter(),
                )?
            }
            None => {
                //Other family-owned visuals retain their existing scoped fallback.
                //This branch does not satisfy their full-port art acceptance.
                let position = project(projectile.body.position)?;
                painter.circle_filled(
                    origin
                        + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0)
                            * scale,
                    (3.0 * scale).max(1.0),
                    Color32::LIGHT_YELLOW,
                );
                return Ok(());
            }
        };
        {
            let resource = shown[4] as u32;
            let reversed = resource & 0x40000 != 0;
            let sprite = sprites
                .iter_mut()
                .find(|sprite| sprite.resource == (resource & 0xffff))
                .ok_or("The committed attack/fire task has no prepared sprite.")?;
            let index = usize::from(select_index(sprite.aggregate, shown[5] as u32).string_err()?);
            let Some(index) = sprite.frame_slots[index] else {
                return Ok(());
            };
            let atlas = &mut sprite.atlases[index / MAX_ATLAS_FRAMES];
            let selected = atlas
                .frames
                .frame(index % MAX_ATLAS_FRAMES)
                .expect("checked attack task frame");
            let image = atlas.frames.image();
            let rgba = atlas.palette_rgba.as_deref().unwrap_or(&image.rgba);
            let texture = atlas.texture.get_or_insert_with(|| {
                texture_context.load_texture(
                    "match-attack-task",
                    atlas
                        .gpu_image
                        .clone()
                        .map(ui::ImageData::from)
                        .unwrap_or_else(|| {
                            ui::ColorImage::from_rgba_unmultiplied(
                                [usize::from(image.width), usize::from(image.height)],
                                rgba,
                            )
                            .into()
                        }),
                    camera_ui::texture_options(camera),
                )
            });
            camera_ui::update_sampling(
                ui.ctx(),
                texture,
                atlas.gpu_image.as_ref().map_or_else(
                    || Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]),
                    ui::IndexedImage::first_pixel,
                ),
                camera,
            );
            let position = project(w2_sim::ground_step::GroundPosition::new(shown[1], shown[2]))?;
            let geometry = w2_render::placement::place_sprite_geometry(
                u32::from(selected.info.width),
                u32::from(selected.info.height),
                w2_render::placement::SpritePlacement {
                    world_x: position.x,
                    world_y: position.y,
                    offset_x: selected.info.offset_x,
                    offset_y: selected.info.offset_y,
                    direction: if reversed {
                        w2_render::indexed::IndexedDirection::ReverseX
                    } else {
                        w2_render::indexed::IndexedDirection::Forward
                    },
                    center_x: 0,
                    center_y: 0,
                },
            );
            let rect = Rect::from_min_size(
                origin + ui::vec2(geometry.dx as f32, geometry.dy as f32) * scale,
                ui::vec2(
                    f32::from(selected.info.width),
                    f32::from(selected.info.height),
                ) * scale,
            );
            let left = selected.left as f32 / f32::from(image.width);
            let right =
                (selected.left + usize::from(selected.info.width)) as f32 / f32::from(image.width);
            let (left, right) = if reversed {
                (right, left)
            } else {
                (left, right)
            };
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(
                    pos2(left, selected.top as f32 / f32::from(image.height)),
                    pos2(
                        right,
                        (selected.top + usize::from(selected.info.height)) as f32
                            / f32::from(image.height),
                    ),
                ),
                Color32::WHITE,
            );
            Ok(())
        }
    }

    pub(super) fn paint_original_announcement(
        ui: &ui::Ui,
        viewport: Rect,
        source_extent: [i32; 2],
        core: &MatchCore,
        (outer_counter, vertical_10c): (u32, i32),
        (palette, stock_visibility): (
            crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
            &[bool; 6],
        ),
        draw: &world_queue::Draw,
    ) -> bool {
        use crate::desktop::match_ui as original;
        if !matches!(
            draw,
            world_queue::Draw::Root(world_queue::RootMarker::Caption)
                | world_queue::Draw::PreAction { .. }
        ) {
            return false;
        }
        let result = (|| -> Result<Option<Rect>, String> {
            let colour = |rgb| {
                palette.colour(
                    crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
                    rgb,
                )
            };
            let font = |selector| core.resources.match_ui_art.clock_font(selector);
            match *draw {
                world_queue::Draw::Root(world_queue::RootMarker::Caption) => {
                    let Some((phase_12c, fraction_134, selector, text)) =
                        core.announcement_for_view(stock_visibility)?
                    else {
                        return Ok(None);
                    };
                    original::paint_announcement(
                        ui,
                        viewport,
                        source_extent,
                        original::Announcement {
                            selector,
                            text: &text,
                            phase_12c,
                            fraction_134,
                            vertical_10c,
                        },
                        font,
                        &colour,
                    )
                    .map_err(str::to_owned)
                }
                world_queue::Draw::PreAction { raw_team } => {
                    let (remaining_a8, name) = core.pre_action_banner_observation(raw_team)?;
                    let suffix = core.resources.pre_action_suffix.as_ref().ok_or(
                        "Original pre-action unit suffix has no admitted presentation profile.",
                    )?;
                    let text = original::format_pre_action(name, remaining_a8, suffix)
                        .map_err(str::to_owned)?;
                    original::paint_pre_action_banner(
                        ui,
                        viewport,
                        source_extent,
                        original::PreActionBanner {
                            raw_team,
                            remaining_a8,
                            outer_counter_9dd8: outer_counter as i32,
                            text: &text,
                        },
                        font,
                        &colour,
                    )
                    .map_err(str::to_owned)
                }
                _ => unreachable!("screen recipient was checked above"),
            }
        })();
        if let Err(reason) = result {
            original::record_announcement_diagnostic(ui.ctx(), &reason);
        }
        true
    }
}

#[derive(Clone, Copy)]
pub(super) struct WorldPaintContext<'a> {
    pub(super) ui: &'a ui::Ui,
    pub(super) core: &'a MatchCore,
    pub(super) camera: &'a ViewerCamera,
    pub(super) painter: &'a ui::Painter,
    pub(super) frame: WorldFrameView,
    pub(super) transforms: &'a transforms::Transforms,
    pub(super) fraction: f64,
}

#[derive(Clone, Copy)]
pub(super) struct WorldFrameView {
    pub(super) world_view:
        Option<crate::hotseat_match::runtime::presentation::environment::SceneWorldView>,
    pub(super) origin: ui::Pos2,
    pub(super) scale: f32,
    pub(super) motion_offset: ui::Vec2,
}

impl WorldFrameView {
    pub(super) fn with_motion(
        mut self,
        sample: Option<(
            w2_sim::ground_step::GroundPosition,
            crate::interpolation::WorldPosition,
        )>,
    ) -> Result<Self, String> {
        if let Some((current, sample)) = sample {
            let continuous =
                |point: w2_sim::ground_step::GroundPosition| -> Result<[i32; 2], String> {
                    match self.world_view {
                        Some(view) => view.line_position([point.x, point.y]),
                        None => Ok([point.x, point.y]),
                    }
                };
            // Sprites are placed at `>> 16`; measure from that placed pixel,
            // or the current tick's fraction is re-added and the sprite
            // steps back at every tick while it walks.
            let current = continuous(crate::interpolation::placed(current))?;
            let shown = continuous(w2_sim::ground_step::GroundPosition::new(
                (sample.x * 65536.0).round() as i32,
                (sample.y * 65536.0).round() as i32,
            ))?;
            let offset = ui::vec2(
                (f64::from(shown[0]) - f64::from(current[0])) as f32 / 65536.0,
                (f64::from(shown[1]) - f64::from(current[1])) as f32 / 65536.0,
            ) * self.scale;
            self.origin += offset;
            self.motion_offset += offset;
        }
        Ok(self)
    }
    pub(super) fn project(
        self,
        point: w2_sim::ground_step::GroundPosition,
    ) -> Result<w2_sim::ground_step::GroundPosition, String> {
        let [x, y] = match self.world_view {
            Some(view) => view.position([point.x, point.y])?,
            None => [point.x, point.y],
        };
        Ok(w2_sim::ground_step::GroundPosition { x, y })
    }
}

///Prepared identities borrow the actual family owner. No sprite provider,
///task, animation clock or authoritative body is copied into this queue.
#[derive(Clone, Copy)]
pub(super) enum WorldFrameDraw {
    Actor {
        slot: usize,
    },
    Projectile {
        slot: usize,
        placed: Option<[i32; 6]>,
    },
    Grave {
        slot: usize,
        words: [i32; 6],
    },
}

#[derive(Clone, Copy)]
pub(super) struct WorldFrameSubmission {
    pub(super) order: u32,
    pub(super) draw: WorldFrameDraw,
}

///Resolve physical draw keys through the common registry. The caller supplies
///the original broadcaster's identity sequence; mutable drawing rank never
///stands in for traversal order. This producer deliberately does not sort.
pub(super) fn prepare_world_submissions(
    core: &MatchCore,
    registry: &crate::hotseat_match::engine::environment_rules::registry::CommonRegistry,
    identities: impl IntoIterator<
        Item = crate::hotseat_match::engine::environment_rules::registry::RegistryEntity,
    >,
) -> Result<Vec<WorldFrameSubmission>, String> {
    use crate::hotseat_match::engine::environment_rules::registry::RegistryEntity;
    let mut submissions = Vec::new();
    for identity in identities {
        match identity {
            RegistryEntity::Actor { slot } => {
                let rank = registry
                    .rank(identity)
                    .ok_or("The admitted actor has no common physical rank.")?;
                if core
                    .movement()
                    .actors()
                    .get(usize::from(slot))
                    .and_then(Option::as_ref)
                    .is_none()
                {
                    return Err("The admitted actor identity is no longer live.".to_owned());
                }
                submissions.push(WorldFrameSubmission {
                    order: 0xb0000_u32.wrapping_add(rank.wrapping_mul(4)),
                    draw: WorldFrameDraw::Actor {
                        slot: usize::from(slot),
                    },
                });
            }
            RegistryEntity::Projectile { slot, order } => {
                let entry = core
                    .projectiles()
                    .get(usize::from(slot))
                    .and_then(Option::as_ref)
                    .filter(|entry| entry.order == order)
                    .ok_or("The admitted projectile identity is no longer live.")?;
                let rank = if entry.flame.is_none()
                    && entry.fire_spark.is_none()
                    && entry.common_debris.is_none()
                    && entry.strike_carrier.is_none()
                    && entry.dragon_ball.is_none()
                {
                    Some(
                        registry
                            .rank(identity)
                            .ok_or("The admitted physical projectile has no common rank.")?,
                    )
                } else {
                    None
                };
                let placed = if entry.world.is_some() {
                    crate::hotseat_match::engine::world_objects::world_render_words_at_rank(
                        entry,
                        core.movement().accepted_counter(),
                        rank.ok_or("World body has no physical rank.")?,
                    )?
                } else {
                    core.configuration
                        .weapons
                        .get(entry.weapon)
                        .and_then(|weapon| weapon.placed)
                        .filter(|settings| matches!(settings.family.physical_id(), 17 | 18 | 34))
                        .map(|settings| {
                            crate::hotseat_match::engine::placed_explosives::placed_render_words(
                                &settings,
                                &entry.body,
                                entry.mine.as_ref(),
                                entry.packet[10] as i32,
                                rank.ok_or("Placed body has no physical rank.")?,
                                crate::hotseat_match::resources::placed_static_resource,
                            )
                        })
                        .transpose()?
                };
                let key = if let Some(words) = placed {
                    words[0] as u32
                } else if let Some(flame) = entry.flame {
                    flame.presentation_words()[0] as u32
                } else if let Some(debris) = entry.common_debris {
                    debris.presentation_words()[0] as u32
                } else if let Some(spark) = entry.fire_spark {
                    spark.order as u32
                }
                //Cached melee54/40a1e0.asm: both3eb direction paths
                //40a38a/40a3ad submit the same nonphysical40000 key.
                else if entry.strike_carrier.is_some() || entry.dragon_ball.is_some() {
                    0x40000
                } else {
                    0x50001_u32.wrapping_add(
                        rank.ok_or("Projectile draw key has no physical rank.")?
                            .wrapping_mul(2),
                    )
                };
                submissions.push(WorldFrameSubmission {
                    order: key,
                    draw: WorldFrameDraw::Projectile {
                        slot: usize::from(slot),
                        placed,
                    },
                });
            }
            RegistryEntity::Grave { slot, order } => {
                if order != 0 {
                    return Err("The admitted grave generation is unsupported.".to_owned());
                }
                let grave = core
                    .graves()
                    .get(usize::from(slot))
                    .and_then(Option::as_ref)
                    .ok_or("The admitted grave identity is no longer live.")?;
                let rank = registry
                    .rank(identity)
                    .ok_or("The admitted grave has no common physical rank.")?;
                let words = graves::render_words(grave, rank);
                //42c435..42c4fa submits the retained physical grave sprite
                //at110000+rank, independently of its damage-selected resource.
                submissions.push(WorldFrameSubmission {
                    order: words[0] as u32,
                    draw: WorldFrameDraw::Grave {
                        slot: usize::from(slot),
                        words,
                    },
                });
            }
        }
    }
    Ok(submissions)
}
