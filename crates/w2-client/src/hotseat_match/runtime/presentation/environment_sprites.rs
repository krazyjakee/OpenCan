//! Environmental children borrow the SAME normal prepared ordinary atlases.
//! The task/base/RNG owner is MatchCore; this module only resolves pixels.
use super::*;
use crate::StringErr;
use crate::hotseat_match::runtime::presentation::environment::SceneSprite;

pub(super) fn paint(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    requests: impl Iterator<Item = SceneSprite>,
) -> Result<(), String> {
    paint_inner(painter, sprites, requests, false)
}

///The caller already admitted and sorted this pointer in the complete normal
///world/scene queue. Its neighbours can overlap; their order is authoritative.
pub(super) fn paint_admitted(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    request: SceneSprite,
) -> Result<(), String> {
    paint_inner(painter, sprites, core::iter::once(request), true)
}

///4472a0 draws the original red pointer at the menu input owner's mouse
///coordinates plus ten pixels. Its phase is fixed, independent of the clock.
pub(super) fn paint_menu_marker(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    position: ui::Pos2,
) -> Result<bool, String> {
    paint_pointer_marker(painter, sprites, position, 0x268, 0xa000)
}

///Availability of the actual selected cell, including optional empty frames.
///A resource registration alone is insufficient to hide the native pointer.
pub(super) fn frame_available(
    sprites: &[Sprite],
    resource: u32,
    phase: u32,
) -> Result<bool, String> {
    let Some(sprite) = sprites.iter().find(|sprite| sprite.resource == resource) else {
        return Ok(false);
    };
    let index = usize::from(select_index(sprite.aggregate, phase).string_err()?);
    Ok(sprite.frame_slots.get(index).is_some_and(Option::is_some))
}

///Same checked screen-sprite path for407690's raw-team cursor. The caller
///proves that this pointer owner has priority; no fallback resource is borrowed.
pub(super) fn paint_pointer_marker(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    position: ui::Pos2,
    resource: u32,
    phase: u32,
) -> Result<bool, String> {
    if !position.x.is_finite() || !position.y.is_finite() {
        return Ok(false);
    }
    if !frame_available(sprites, resource, phase)? {
        return Ok(false);
    }
    paint_admitted(
        painter,
        sprites,
        SceneSprite {
            origin: position + ui::vec2(10.0, 10.0),
            scale: 1.0,
            position: [0, 0],
            resource,
            phase,
        },
    )?;
    Ok(true)
}

fn paint_inner(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    requests: impl Iterator<Item = SceneSprite>,
    complete_queue: bool,
) -> Result<(), String> {
    let mut draws = Vec::new();
    let mut visible_bounds = Vec::new();
    for request in requests {
        //449120 skips absent selected Water entries. Cached40ca60 tests the
        //registered handle for null before selection, so absence is a no-op,
        //not a Gfx alias or failure of another already checked image.
        let Some(slot) = sprites
            .iter()
            .position(|sprite| sprite.resource == (request.resource & 0xffff))
        else {
            continue;
        };
        let reversed = request.resource & 0x40000 != 0;
        let sprite = &sprites[slot];
        let phase_index = usize::from(select_index(sprite.aggregate, request.phase).string_err()?);
        let Some(index) = sprite.frame_slots[phase_index] else {
            continue;
        };
        let atlas = &sprite.atlases[index / MAX_ATLAS_FRAMES];
        let selected = atlas
            .frames
            .frame(index % MAX_ATLAS_FRAMES)
            .ok_or("Missing checked environment effect frame.")?;
        let geometry = w2_render::placement::place_sprite_geometry(
            u32::from(selected.info.width),
            u32::from(selected.info.height),
            w2_render::placement::SpritePlacement {
                world_x: request.position[0],
                world_y: request.position[1],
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
            request.origin + ui::vec2(geometry.dx as f32, geometry.dy as f32) * request.scale,
            ui::vec2(
                f32::from(selected.info.width),
                f32::from(selected.info.height),
            ) * request.scale,
        );
        let visible = rect.intersect(painter.clip_rect());
        if visible.width() > 0.0 && visible.height() > 0.0 {
            //All these children submit order120000. The CRT permutation is
            //now known, but this effect subset does not retain the complete
            //common world/scene pointer admission order. Sorting this subset
            //cannot establish the original overlapping alpha order.
            if !complete_queue
                && visible_bounds.iter().any(|prior: &Rect| {
                    let overlap = prior.intersect(visible);
                    overlap.width() > 0.0 && overlap.height() > 0.0
                })
            {
                return Err("Overlapping theme effects still require their original equal-order composition.".to_owned());
            }
            visible_bounds.push(visible);
            draws.push((slot, index, rect, reversed));
        }
    }
    //Preflight the whole equal-order batch before uploading/painting any of
    //it. An unavailable ordering contract produces no partial mix.
    for (slot, index, rect, reversed) in draws {
        let atlas = &mut sprites[slot].atlases[index / MAX_ATLAS_FRAMES];
        let selected = atlas
            .frames
            .frame(index % MAX_ATLAS_FRAMES)
            .expect("checked effect frame");
        let image = atlas.frames.image();
        let texture = atlas.texture.get_or_insert_with(|| {
            painter.ctx().load_texture(
                "normal-environment-effect",
                atlas
                    .gpu_image
                    .clone()
                    .map(ui::ImageData::from)
                    .unwrap_or_else(|| {
                        ui::ColorImage::from_rgba_unmultiplied(
                            [usize::from(image.width), usize::from(image.height)],
                            atlas.palette_rgba.as_deref().unwrap_or(&image.rgba),
                        )
                        .into()
                    }),
                ui::TextureOptions::NEAREST,
            )
        });
        let (left, right) = (
            selected.left as f32 / f32::from(image.width),
            (selected.left + usize::from(selected.info.width)) as f32 / f32::from(image.width),
        );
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
    }
    Ok(())
}
