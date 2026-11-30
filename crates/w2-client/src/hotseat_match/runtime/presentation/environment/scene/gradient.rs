//! Sky gradient preparation and tiled painting for the retained environment scene.
use super::super::{
    assets::ThemeSceneRecords,
    bitmap::{PixelRect, bitmap_copy, expand_gradient_rows},
    colors::{ScenePixelColor, index_color},
    palette_pixels::PalettePixels,
    palette_prefix::DevicePalettePrefix,
    palette_transform::PaletteCache,
};
use super::Frame;
use crate::StringErr;
use w2_formats::image::ImageRecord;
use w2_ui::{self as ui, Color32, Painter, Rect, TextureHandle};

pub(super) struct Gradient {
    pub(super) rgba: Vec<u8>,
    pub(super) palette_pixels: Option<PalettePixels>,
    pub(super) height: u16,
    pub(super) palette_cache: PaletteCache,
    pub(super) texture: Option<TextureHandle>,
}

impl Gradient {
    pub(super) fn prepare(records: &ThemeSceneRecords) -> Result<Self, String> {
        let image = ImageRecord::parse(&records.gradient).string_err()?;
        if image.width != 8 {
            return Err(
                "The original gradient recipient requires eight-byte source rows.".to_owned(),
            );
        }
        let mut indices = vec![0; usize::from(image.height) * 64];
        expand_gradient_rows(image.rows, &mut indices, 64, usize::from(image.height))?;
        let mut rgba = Vec::with_capacity(indices.len() * 4);
        for &index in &indices {
            //Use the actual expanded bytes. Device zero is opaque black
            //from40b280; positive raw slots still need their actual context.
            let color = index_color(&image, index)?;
            let [r, g, b] = rgb(color, records.device_prefix.as_ref().ok())?;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
        let palette_pixels = if let Ok(prefix) = records.device_prefix.as_ref() {
            Some(if let Some(palette) = &image.palette {
                let slots = prefix.mapping(3, palette.rgb_triplets)?;
                let remap = w2_formats::palette::CompactIndexRemap::new(&slots).string_err()?;
                PalettePixels::from_compact_rows(
                    &indices,
                    64,
                    remap,
                    &rgba,
                    64 * u16::MAX as usize,
                )?
            } else {
                PalettePixels::from_device_indices(&indices, &rgba, 64 * u16::MAX as usize)?
            })
        } else {
            None
        };
        let palette_cache = PaletteCache::prepared(
            [64, usize::from(image.height)],
            palette_pixels.as_ref(),
            &rgba,
        )?;
        Ok(Self {
            rgba,
            palette_pixels,
            height: image.height,
            palette_cache,
            texture: None,
        })
    }
}

pub(super) fn rgb(
    color: ScenePixelColor,
    prefix: Option<&DevicePalettePrefix>,
) -> Result<[u8; 3], String> {
    color.rgb_with(prefix)
}

pub(super) fn paint_gradient(
    painter: &Painter,
    frame: Frame,
    y: i32,
    subpixel_y: i32,
    gradient: &mut Gradient,
) {
    let texture = gradient.texture.get_or_insert_with(|| {
        painter.ctx().load_texture(
            "normal-selected-gradient",
            gradient
                .palette_cache
                .image([64, usize::from(gradient.height)], &gradient.rgba),
            ui::TextureOptions::SHARP,
        )
    });
    let block = 32.min(i32::from(gradient.height)).min(frame.size[1]);
    let clip = PixelRect([0, 0, frame.size[0], frame.size[1]]);
    let origin = frame.origin + ui::vec2(0.0, subpixel_y as f32 / 65536.0) * frame.scale;
    for row in (0..i32::from(gradient.height)).step_by(block as usize) {
        let rows = block.min(i32::from(gradient.height) - row);
        if y.wrapping_add(row) >= frame.size[1] || y.wrapping_add(row).wrapping_add(block) <= 0 {
            continue;
        }
        for x in (0..frame.size[0]).step_by(64) {
            if let Some(copy) =
                bitmap_copy([x, y.wrapping_add(row)], [64, rows], [0, row], false, clip)
            {
                let [left, top, right, bottom] = copy.destination.0;
                let [sx, sy, sr, sb] = copy.source.0;
                painter.image(
                    texture.id(),
                    Rect::from_min_max(
                        origin + ui::vec2(left as f32, top as f32) * frame.scale,
                        origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                    ),
                    Rect::from_min_max(
                        ui::pos2(sx as f32 / 64.0, sy as f32 / f32::from(gradient.height)),
                        ui::pos2(sr as f32 / 64.0, sb as f32 / f32::from(gradient.height)),
                    ),
                    Color32::WHITE,
                );
            }
        }
    }
}
