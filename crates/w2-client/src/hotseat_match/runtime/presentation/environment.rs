//! Immutable normal-client environmental status and world-space water overlay.
mod assets;
mod bitmap;
mod colors;
mod composition;
mod detail;
mod layers;
mod ordinary;
mod palette_image;
mod palette_pixels;
mod palette_prefix;
mod palette_sprites;
mod palette_transform;
pub(in crate::hotseat_match) use palette_image::PaletteImage;
mod projection;
pub(in crate::hotseat_match) use projection::SceneView as CameraView;
mod queue;
mod registration;
pub(in crate::hotseat_match) use ordinary::prepare_ordinary_resource_frames;
pub(in crate::hotseat_match) use ordinary::prepare_ordinary_resource_palette_frames;
pub(in crate::hotseat_match) use ordinary::{
    prepare_ordinary_resource_frames_with_profile,
    prepare_ordinary_resource_palette_frames_with_profile,
};
pub(in crate::hotseat_match) use palette_pixels::{PaletteGroup, PalettePixelView, PalettePixels};
pub(in crate::hotseat_match) use palette_sprites::prepare_packed_resource_palette_frames;
pub(in crate::hotseat_match) use palette_transform::PaletteTransform;
pub(in crate::hotseat_match) use registration::GRAPHICS;
mod debris;
mod plain;
mod scene;
pub(in crate::hotseat_match) use assets::ThemeSceneRecords;
#[cfg(test)]
pub(in crate::hotseat_match) use assets::tests::install_synthetic_scene_art;
pub(in crate::hotseat_match) use scene::{
    EnvironmentScene, SceneBaseCheckpoint, SceneDraw, ScenePass, SceneSprite, SceneWorldView,
};
mod aim;
pub(in crate::hotseat_match) use aim::{AimShadow, AimWords};
mod motion;
pub(in crate::hotseat_match) use motion::{SceneMotion, WindSceneSnapshot};
mod clock;
mod clouds;
pub(in crate::hotseat_match) use clock::SceneClock;

use crate::hotseat_match::MatchCore;
use w2_ui::{self as ui, Color32, Painter, Pos2, Rect};

pub(in crate::hotseat_match) fn status(core: &MatchCore, turn_text: &str) -> String {
    let time = if core.configuration.hide_time {
        "Time hidden"
    } else {
        turn_text
    };
    let round = if core.sudden_death.active {
        "Sudden death".to_owned()
    } else if core.configuration.hide_time {
        "Round time hidden".to_owned()
    } else {
        format!(
            "Round {:.1} s",
            f64::from(core.sudden_death.round_ms) / 1000.0
        )
    };
    format!(
        "{time} · {round} · Water level {}",
        core.movement().environment().waterline
    )
}

pub(in crate::hotseat_match) fn water_overlay(
    painter: &Painter,
    origin: Pos2,
    scale: f32,
    width: u16,
    waterline: i32,
) {
    //The same camera transform used for the terrain and actors. Clipping and
    //viewport scale have no influence on the authoritative water coordinate.
    let y = origin.y + waterline as f32 * scale;
    let clip = painter.clip_rect();
    let left = origin.x.max(clip.left());
    let right = (origin.x + f32::from(width) * scale).min(clip.right());
    if right <= left || y > clip.bottom() {
        return;
    }
    let top = y.max(clip.top());
    painter.rect_filled(
        Rect::from_min_max(ui::pos2(left, top), ui::pos2(right, clip.bottom())),
        0.0,
        Color32::from_rgba_unmultiplied(25, 65, 99, 200),
    );
    if y >= clip.top() {
        painter.line_segment(
            [ui::pos2(left, y), ui::pos2(right, y)],
            ui::Stroke::new(1.5, Color32::WHITE),
        );
    }
}
