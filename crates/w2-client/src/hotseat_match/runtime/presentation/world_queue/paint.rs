//! Painting of admitted overlay, label, polyline and grave packets.
use super::*;

pub(in crate::hotseat_match::runtime::presentation) fn paint_overlay(
    draw: Draw,
    painter: &ui::Painter,
    (sprites, sprite_index): (&mut [Sprite], &std::collections::HashMap<u32, usize>),
    ui: &ui::Ui,
    core: &MatchCore,
    frame: WorldFrameView,
    palette: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
) -> Result<(), String> {
    match draw {
        Draw::Line(points) => {
            let points = points
                .into_iter()
                .map(|point| match frame.world_view {
                    Some(view) => view.line_position([point.x, point.y]),
                    None => Ok([point.x, point.y]),
                })
                .collect::<Result<Vec<_>, String>>()?;
            paint_original_polyline(painter, frame, palette, &points);
        }
        Draw::Sprite {
            position,
            resource,
            phase,
        } => {
            let position = frame.project(position)?;
            environment_sprites::paint_admitted(
                painter,
                sprites,
                sprite_index,
                crate::hotseat_match::runtime::presentation::environment::SceneSprite {
                    origin: frame.origin,
                    scale: frame.scale,
                    position: [position.x, position.y],
                    resource,
                    phase,
                },
            )?;
        }
        Draw::Girder { position, variant } => {
            super::super::team_draw::paint_girder(
                painter, core, frame, position, variant, palette,
            )?;
        }
        Draw::MovingText {
            bitmap,
            position,
            selector,
            bytes,
        } => {
            if bitmap.position[2] != 0 || bitmap.source[..2] != [0, 0] || bitmap.flags != 0 {
                return Err(
                    "The moving-text bitmap exceeds its original mode-zero crop profile."
                        .to_owned(),
                );
            }
            let (slot, generation) = bitmap.cache;
            if core
                .environment_scene_tasks()
                .slots
                .get(usize::from(slot))
                .and_then(Option::as_ref)
                .is_none_or(|child| child.order != generation)
            {
                return Err(
                    "The admitted moving-text bitmap cache has a stale recipient.".to_owned(),
                );
            }
            debug_assert_eq!(position, bitmap.point());
            let position = frame.project(bitmap.point())?;
            let center = frame.origin
                + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0) * frame.scale;
            let bytes = &bytes[..bytes
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(bytes.len())];
            let original = core.resources.team_label_styles.style(selector)
                .ok_or("Removed damage font is unavailable.")
                .and_then(|style| {
                    let colour = |rgb| {
                        let [r, g, b] = palette.colour(
                            crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One, rgb);
                        Color32::from_rgb(r, g, b)
                    };
                    style.bitmap().paint_cached_with_colours(painter, selector, bytes, center, frame.scale,
                        (crate::desktop::match_ui::TextCacheStyle {
                            limits: [bitmap.source[2] as i32, bitmap.source[3] as i32],
                            background: Some(colour([0, 0, 0])), border: Some(colour([157, 157, 157])),
                        }, &super::super::palette::font_colours(style.bitmap(), palette)))
                });
            if original.is_err() {
                painter.text(
                    center,
                    ui::Align2::CENTER_CENTER,
                    String::from_utf8_lossy(bytes),
                    ui::TextStyle::Small.resolve(ui.style()),
                    Color32::WHITE,
                );
            }
        }
        Draw::Text {
            position,
            selector,
            bytes,
        }
        | Draw::Fuse {
            position,
            selector,
            bytes,
        } => {
            let position = frame.project(position)?;
            let center = frame.origin
                + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0) * frame.scale;
            if core
                .resources
                .team_label_styles
                .style(selector)
                .and_then(|style| {
                    style
                        .bitmap()
                        .paint_scaled_with_colours(
                            painter,
                            selector,
                            &bytes,
                            center,
                            frame.scale,
                            &super::super::palette::font_colours(style.bitmap(), palette),
                        )
                        .ok()
                })
                .is_none()
            {
                painter.text(
                    center,
                    ui::Align2::CENTER_CENTER,
                    String::from_utf8_lossy(&bytes),
                    ui::TextStyle::Small.resolve(ui.style()),
                    ui.visuals().text_color(),
                );
            }
        }
        Draw::Label {
            slot,
            role,
            selector,
            position,
        } => {
            paint_label(
                painter,
                ui,
                core,
                frame,
                LabelPaint {
                    slot,
                    role,
                    selector,
                    position,
                },
                palette,
            )?;
        }
        Draw::HealthNotice { slot, position } => {
            let actor = core.movement().actors()[slot]
                .as_ref()
                .ok_or("The admitted health notice has no actor.")?;
            let team = actor.words().body.contact.landing.entry.word_134;
            //41a460 draws actor+2da, the acknowledged damage, through the 2ec
            //cache: the nameplate's team selector, black/grey157 frame and
            //48-wide health-label limits.
            let selector = u8::try_from(team.wrapping_add(8))
                .map_err(|_| "The health notice team is outside the font selector domain.")?;
            let damage = core.controls.actor_draw[slot].notice_2da.to_string();
            let position = frame.project(position)?;
            let center = frame.origin
                + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0) * frame.scale;
            let original = core
                .resources
                .team_label_styles
                .style(selector)
                .ok_or("The health notice font selector is unavailable.")
                .and_then(|style| {
                    style.bitmap().paint_cached_with_colours(
                        painter,
                        selector,
                        damage.as_bytes(),
                        center,
                        frame.scale,
                        (
                            crate::desktop::match_ui::TextCacheStyle {
                                limits: [48, label_cache_height(core)],
                                background: Some(group_one(palette, [0, 0, 0])),
                                border: Some(group_one(palette, [157, 157, 157])),
                            },
                            &super::super::palette::font_colours(style.bitmap(), palette),
                        ),
                    )
                });
            if original.is_err() {
                painter.text(
                    center,
                    ui::Align2::CENTER_CENTER,
                    damage,
                    ui::TextStyle::Small.resolve(ui.style()),
                    Color32::WHITE,
                );
            }
        }
        Draw::Root(_)
        | Draw::PreAction { .. }
        | Draw::Replay(_)
        | Draw::Scene(_)
        | Draw::World(_) => {
            unreachable!("scene/world packets have their retained painters")
        }
    }
    Ok(())
}

pub(super) struct LabelPaint {
    pub(super) slot: usize,
    pub(super) role: LabelRole,
    pub(super) selector: u8,
    pub(super) position: GroundPosition,
}

///Tag-7 polylines (rope `421c4c`, attached constraint `414ad7`) reach graphics
///slot23 `40d710`, which adds its surface origin and calls image slot7
///`440160` once per segment with 45bf40 style9 (white core) and style7
///(grey157 outline) from `448bb0`. Each segment draws its whole outline ring
///and then its core in surface pixels; later pixels overwrite earlier ones.
pub(in crate::hotseat_match::runtime::presentation) fn original_polyline_pixels(
    clip: w2_render::line::RasterClip,
    points: &[[i32; 2]],
) -> Vec<(i32, i32, w2_render::line::LinePart)> {
    let mut pixels = Vec::new();
    for pair in points.windows(2) {
        w2_render::line::outlined_line(
            clip,
            w2_render::line::FixedSegment {
                start: pair[0],
                end: pair[1],
            },
            |x, y, part| pixels.push((x, y, part)),
        );
    }
    pixels
}

///The scene surface is the painter clip (`prepare_frame`), so the original
///surface clip is that rectangle in the same centre-relative pixels.
fn paint_original_polyline(
    painter: &ui::Painter,
    frame: WorldFrameView,
    palette: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
    points: &[[i32; 2]],
) {
    use w2_render::line::{LinePart, RasterClip};
    let scale = frame.scale;
    if points.len() < 2 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let colour = |rgb| {
        let [r, g, b] = palette.colour(
            crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
            rgb,
        );
        Color32::from_rgb(r, g, b)
    };
    let core = colour([255, 255, 255]);
    let outline = colour([157, 157, 157]);
    let visible = painter.clip_rect();
    let min = (visible.min - frame.origin) / scale;
    let max = (visible.max - frame.origin) / scale;
    let Some(clip) = RasterClip::new(
        min.x.floor() as i32,
        min.y.floor() as i32,
        max.x.ceil() as i32,
        max.y.ceil() as i32,
    ) else {
        return;
    };
    let mut mesh = ui::Mesh::default();
    for (x, y, part) in original_polyline_pixels(clip, points) {
        mesh.add_colored_rect(
            ui::Rect::from_min_size(
                frame.origin + ui::vec2(x as f32, y as f32) * scale,
                ui::vec2(scale, scale),
            ),
            match part {
                LinePart::Outline => outline,
                LinePart::Core => core,
            },
        );
    }
    if !mesh.is_empty() {
        painter.add(ui::Shape::mesh(mesh));
    }
}
///418880 sizes the name, health and notice caches by font15's space metric.
///40c460 returns0 for an absent font;42b480 returns its signed header.
///45b770 adds1, substituting9 only for0.
fn label_cache_height(core: &MatchCore) -> i32 {
    let height = core
        .resources
        .team_label_styles
        .style(15)
        .map_or(0, |font| font.bitmap().height_for_byte(b' '))
        + 1;
    if height == 0 { 9 } else { height }
}

fn group_one(
    palette: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
    rgb: [u8; 3],
) -> Color32 {
    let [r, g, b] = palette.colour(
        crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
        rgb,
    );
    Color32::from_rgb(r, g, b)
}

pub(super) fn paint_label(
    painter: &ui::Painter,
    ui: &ui::Ui,
    core: &MatchCore,
    frame: WorldFrameView,
    label: LabelPaint,
    palette: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
) -> Result<(), String> {
    let LabelPaint {
        slot,
        role,
        selector,
        position,
    } = label;
    let actor = core.movement().actors()[slot]
        .as_ref()
        .ok_or("The admitted label has no live actor.")?;
    let entry = actor.words().body.contact.landing.entry;
    let identity = super::super::team_identity::TeamLabelIdentity::from_raw_team(entry.word_134)
        .ok_or("The admitted label has no checked team identity.")?;
    let team = core
        .configuration
        .teams
        .iter()
        .find(|team| u32::from(team.raw_team) == entry.word_134)
        .ok_or("The admitted label has no retained team record.")?;
    let label = identity
        .project_base_label(
            team,
            entry.word_138,
            actor
                .health()
                .ok_or("The admitted label has no health owner.")?
                .current,
        )
        .ok_or("The admitted label has no checked worm identity.")?;
    let raw_name = super::super::team_identity::worm_label_name(
        team,
        entry.word_138,
        core.configuration.cpu_team(team.raw_team),
    )
    .ok_or("The admitted worm label has no retained raw name.")?;
    let bytes = match role {
        LabelRole::Name => raw_name.as_slice(),
        LabelRole::Health => label.health.as_bytes(),
    };
    let position = frame.project(position)?;
    let center = frame.origin
        + ui::vec2(position.x as f32 / 65536.0, position.y as f32 / 65536.0) * frame.scale;
    let original = core
        .resources
        .team_label_styles
        .style(selector)
        .ok_or("The admitted original font selector is unavailable.")
        .and_then(|style| {
            //418880 constructs name/health caches with widths256/48.
            let height = label_cache_height(core);
            let colour = |rgb| group_one(palette, rgb);
            style.bitmap().paint_cached_with_colours(
                painter,
                selector,
                bytes,
                center,
                frame.scale,
                (
                    crate::desktop::match_ui::TextCacheStyle {
                        limits: [
                            match role {
                                LabelRole::Name => 256,
                                LabelRole::Health => 48,
                            },
                            height,
                        ],
                        //41a2a0 supplies45bf40 styles8/7.448bb0 binds
                        //black background/grey157 border in the same group1.
                        background: Some(colour([0, 0, 0])),
                        border: Some(colour([157, 157, 157])),
                    },
                    &super::super::palette::font_colours(style.bitmap(), palette),
                ),
            )
        });
    let (rect, diagnostic) = match original {
        Ok(rect) => (
            rect,
            "Original raw byte glyphs; world queue key and label position use retained actor state.",
        ),
        Err(reason) => {
            let text = match role {
                LabelRole::Name => format!("{} · Health: {}", label.name, label.health),
                LabelRole::Health => label.health.clone(),
            };
            let galley = painter.layout_no_wrap(
                text,
                ui::TextStyle::Small.resolve(ui.style()),
                ui.visuals().text_color(),
            );
            let rect = Rect::from_center_size(center, galley.size());
            painter.galley(rect.min, galley, ui.visuals().text_color());
            (rect, reason)
        }
    };
    let role_key = match role {
        LabelRole::Name => 0,
        LabelRole::Health => 1,
    };
    let response = ui.interact(
        rect,
        ui.id().with(("normal-original-worm-label", slot, role_key)),
        ui::Sense::hover(),
    );
    response.widget_info(|| {
        ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &label.accessible_text)
    });
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(diagnostic));
    response.on_hover_text(diagnostic);
    Ok(())
}

///42c435 reads the same grave damage/team/facing/phase cells used by the
///normal body/event owner. No age or second animation counter is invented.
pub(in crate::hotseat_match::runtime::presentation) fn paint_grave(
    painter: &ui::Painter,
    (sprites, sprite_index): (&mut [Sprite], &std::collections::HashMap<u32, usize>),
    core: &MatchCore,
    slot: usize,
    words: [i32; 6],
    frame: WorldFrameView,
) -> Result<(), String> {
    core.graves()
        .get(slot)
        .and_then(Option::as_ref)
        .ok_or("The admitted grave identity is no longer live.")?;
    let resource = words[4] as u32;
    let position = frame.project(GroundPosition::new(words[1], words[2]))?;
    //449120 leaves a missing optional handle absent. The complete original
    //queue keeps its pointer/key but does not substitute preview marker art.
    environment_sprites::paint_admitted(
        painter,
        sprites,
        sprite_index,
        crate::hotseat_match::runtime::presentation::environment::SceneSprite {
            origin: frame.origin,
            scale: frame.scale,
            position: [position.x, position.y],
            resource,
            phase: words[5] as u32,
        },
    )
}
