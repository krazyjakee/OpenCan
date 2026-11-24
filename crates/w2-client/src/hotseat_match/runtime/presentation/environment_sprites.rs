//! Environmental children borrow the SAME normal prepared ordinary atlases.
//! The task/base/RNG owner is MatchCore; this module only resolves pixels.
use super::*;
use crate::StringErr;
use crate::hotseat_match::runtime::presentation::environment::SceneSprite;
use std::collections::HashMap;

struct ResolvedSprite {
    slot: usize,
    index: usize,
    rect: Rect,
    visible: Rect,
    reversed: bool,
}

fn resolve_visible_sprite(
    painter: &ui::Painter,
    sprites: &[Sprite],
    sprite_index: &HashMap<u32, usize>,
    request: SceneSprite,
) -> Result<Option<ResolvedSprite>, String> {
    //449120 skips absent selected Water entries. Cached40ca60 tests the
    //registered handle for null before selection, so absence is a no-op,
    //not a Gfx alias or failure of another already checked image.
    let Some(&slot) = sprite_index.get(&(request.resource & 0xffff)) else {
        return Ok(None);
    };
    let reversed = request.resource & 0x40000 != 0;
    let sprite = &sprites[slot];
    let phase_index = usize::from(select_index(sprite.aggregate, request.phase).string_err()?);
    let Some(index) = sprite.frame_slots[phase_index] else {
        return Ok(None);
    };
    let atlas = &sprite.atlases[index / MAX_ATLAS_FRAMES];
    let selected = atlas
        .frames
        .frame(index % MAX_ATLAS_FRAMES)
        .ok_or("Missing checked environment effect frame.")?;
    let rect = world_paint::place_atlas_frame(
        selected,
        request.origin,
        request.scale,
        request.position,
        reversed,
    );
    let visible = rect.intersect(painter.clip_rect());
    if visible.width() > 0.0 && visible.height() > 0.0 {
        Ok(Some(ResolvedSprite {
            slot,
            index,
            rect,
            visible,
            reversed,
        }))
    } else {
        Ok(None)
    }
}

fn paint_resolved(painter: &ui::Painter, sprites: &mut [Sprite], draw: ResolvedSprite) {
    let atlas = &mut sprites[draw.slot].atlases[draw.index / MAX_ATLAS_FRAMES];
    world_paint::paint_atlas_frame(
        painter,
        atlas,
        draw.index % MAX_ATLAS_FRAMES,
        draw.rect,
        draw.reversed,
        "normal-environment-effect",
        None,
    );
}

pub(super) fn paint(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    sprite_index: &HashMap<u32, usize>,
    requests: impl Iterator<Item = SceneSprite>,
) -> Result<(), String> {
    let mut draws = Vec::new();
    let mut visible_bounds = Vec::new();
    for request in requests {
        let Some(draw) = resolve_visible_sprite(painter, sprites, sprite_index, request)? else {
            continue;
        };
        //All these children submit order120000. The CRT permutation is
        //now known, but this effect subset does not retain the complete
        //common world/scene pointer admission order. Sorting this subset
        //cannot establish the original overlapping alpha order.
        if visible_bounds.iter().any(|prior: &Rect| {
            let overlap = prior.intersect(draw.visible);
            overlap.width() > 0.0 && overlap.height() > 0.0
        }) {
            return Err(
                "Overlapping theme effects still require their original equal-order composition."
                    .to_owned(),
            );
        }
        visible_bounds.push(draw.visible);
        draws.push(draw);
    }
    //Preflight the whole equal-order batch before uploading/painting any of
    //it. An unavailable ordering contract produces no partial mix.
    for draw in draws {
        paint_resolved(painter, sprites, draw);
    }
    Ok(())
}

///The caller already admitted and sorted this pointer in the complete normal
///world/scene queue. Its neighbours can overlap; their order is authoritative.
pub(super) fn paint_admitted(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    sprite_index: &HashMap<u32, usize>,
    request: SceneSprite,
) -> Result<(), String> {
    if let Some(draw) = resolve_visible_sprite(painter, sprites, sprite_index, request)? {
        paint_resolved(painter, sprites, draw);
    }
    Ok(())
}

///4472a0 draws the original red pointer at the menu input owner's mouse
///coordinates plus ten pixels. Its phase is fixed, independent of the clock.
pub(super) fn paint_menu_marker(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    sprite_index: &HashMap<u32, usize>,
    position: ui::Pos2,
) -> Result<bool, String> {
    paint_pointer_marker(painter, sprites, sprite_index, position, 0x268, 0xa000)
}

///Availability of the actual selected cell, including optional empty frames.
///A resource registration alone is insufficient to hide the native pointer.
pub(super) fn frame_available(
    sprites: &[Sprite],
    sprite_index: &HashMap<u32, usize>,
    resource: u32,
    phase: u32,
) -> Result<bool, String> {
    let Some(&slot) = sprite_index.get(&resource) else {
        return Ok(false);
    };
    let sprite = &sprites[slot];
    let index = usize::from(select_index(sprite.aggregate, phase).string_err()?);
    Ok(sprite.frame_slots.get(index).is_some_and(Option::is_some))
}

///Same checked screen-sprite path for407690's raw-team cursor. The caller
///proves that this pointer owner has priority; no fallback resource is borrowed.
pub(super) fn paint_pointer_marker(
    painter: &ui::Painter,
    sprites: &mut [Sprite],
    sprite_index: &HashMap<u32, usize>,
    position: ui::Pos2,
    resource: u32,
    phase: u32,
) -> Result<bool, String> {
    if !position.x.is_finite() || !position.y.is_finite() {
        return Ok(false);
    }
    if !frame_available(sprites, sprite_index, resource, phase)? {
        return Ok(false);
    }
    paint_admitted(
        painter,
        sprites,
        sprite_index,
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
