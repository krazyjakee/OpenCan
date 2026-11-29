//! Alternate plain-row SPR surface selection (`454d20`) and repeat blits
//! (`40ca60`'s plain branch). Phase belongs to the scene caller, not a clock.

use super::{
    bitmap::{BitmapCopy, PixelRect, bitmap_copy},
    scene::Frame,
};
use crate::StringErr;
use w2_formats::{
    sprite_layout::SpriteAggregate,
    sprite_select::select_index,
    theme_sprite::{PlainThemeAggregate, PlainThemeSprite},
};
use w2_ui::{self as ui, Color32, Painter, Rect, TextureHandle};

const MAX_PLAIN_RGBA_BYTES: usize = 16 * 1024 * 1024;

fn index(aggregate: PlainThemeAggregate, phase: u32) -> Result<usize, String> {
    //The saved accessor has the same complete low-bit selection algebra as
    //403020. Reuse that single arithmetic owner, but NOT its unsigned centers.
    select_index(
        SpriteAggregate {
            word: aggregate.word,
            fields: [aggregate.flags, aggregate.width, aggregate.height],
            frame_count: aggregate.frame_count,
        },
        phase,
    )
    .map(usize::from)
    .string_err()
}

struct PlainFrame {
    size: [u16; 2],
    offset: [i32; 2],
    rgba: Vec<u8>,
    palette_pixels: Option<super::palette_pixels::PalettePixels>,
    palette_cache: super::palette_transform::PaletteCache,
    texture: Option<TextureHandle>,
}

pub(super) struct ScenePlain {
    aggregate: PlainThemeAggregate,
    frames: Vec<PlainFrame>,
}

impl ScenePlain {
    ///The actual scene loader supplies Back's group3 or Layer's group2.
    ///Per-pixel membership follows the remapped device slot, including tails.
    pub(super) fn prepare_in_group(
        bytes: &[u8],
        prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
        group: Option<usize>,
    ) -> Result<Self, String> {
        let sprite = PlainThemeSprite::parse(bytes).string_err()?;
        let aggregate = sprite.aggregate();
        if aggregate.frame_count == 0 {
            return Err("Selected plain theme has no frames.".to_owned());
        }
        let mut total = 0_usize;
        let mut frames = Vec::with_capacity(usize::from(aggregate.frame_count));
        for frame in sprite.frames() {
            let bytes = frame
                .rows()
                .len()
                .checked_mul(4)
                .ok_or("Plain frame expansion overflow.")?;
            total = total
                .checked_add(bytes)
                .ok_or("Plain cache expansion overflow.")?;
            if total > MAX_PLAIN_RGBA_BYTES {
                return Err("Selected plain frames exceed the bounded scene cache.".to_owned());
            }
            let width = usize::from(frame.width());
            let mapped_width = width / 4 * 4;
            let mut rgba = Vec::with_capacity(bytes);
            for (ordinal, &value) in frame.rows().iter().enumerate() {
                if value == 0 {
                    //40c770 receives source-color-key1. Registered RGB black
                    //is still opaque; only the reserved global slot0 is clear.
                    rgba.extend_from_slice(&[0; 4]);
                } else {
                    let rgb = if ordinal % width >= mapped_width {
                        super::colors::ScenePixelColor::GlobalIndex(value)
                            .rgb_with(prefix)
                            .map_err(|_| {
                                "Selected plain frame has an unresolved global tail color."
                                    .to_owned()
                            })?
                    } else {
                        let offset = usize::from(value - 1) * 3;
                        let rgb = sprite
                            .palette()
                            .rgb_triplets
                            .get(offset..offset + 3)
                            .ok_or("Selected plain frame has an invalid compact color.")?;
                        [rgb[0], rgb[1], rgb[2]]
                    };
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
            }
            let palette_pixels = match (prefix, group) {
                (Some(prefix), Some(group)) => {
                    let slots = prefix.mapping(group, sprite.palette().rgb_triplets)?;
                    let remap = w2_formats::palette::CompactIndexRemap::new(&slots).string_err()?;
                    Some(super::palette_pixels::PalettePixels::from_compact_rows(
                        frame.rows(),
                        width,
                        remap,
                        &rgba,
                        MAX_PLAIN_RGBA_BYTES / 4,
                    )?)
                }
                _ => None,
            };
            let record = frame.record();
            //MOVSX WORD, CDQ/SUB/SAR divides signed centers toward zero;
            //the ordinary accessor's unsigned half-size is not equivalent.
            let palette_cache = super::palette_transform::PaletteCache::prepared(
                [usize::from(frame.width()), usize::from(frame.height())],
                palette_pixels.as_ref(),
                &rgba,
            )?;
            frames.push(PlainFrame {
                size: [frame.width(), frame.height()],
                offset: [
                    i32::from(aggregate.width as i16) / 2 - i32::from(record.left),
                    i32::from(aggregate.height as i16) / 2 - i32::from(record.top),
                ],
                rgba,
                palette_pixels,
                palette_cache,
                texture: None,
            });
        }
        Ok(Self { aggregate, frames })
    }

    pub(super) fn exceeds_texture_limit(&self, side: usize) -> bool {
        self.frames
            .iter()
            .filter(|frame| !frame.size.contains(&0))
            .any(|frame| frame.size.iter().any(|&size| usize::from(size) > side))
    }

    pub(super) fn copies(
        &self,
        position: [i32; 2],
        phase: u32,
        resource: u32,
        clip: PixelRect,
    ) -> Result<(usize, Vec<BitmapCopy>), String> {
        let index = index(self.aggregate, phase)?;
        let sprite = self
            .frames
            .get(index)
            .ok_or("Missing selected plain cache.")?;
        let size = sprite.size.map(i32::from);
        if size.contains(&0) {
            return Ok((index, Vec::new()));
        }
        let mut x = (position[0] >> 16).wrapping_sub(sprite.offset[0]);
        let y = (position[1] >> 16).wrapping_sub(sprite.offset[1]);
        let repeat = resource & 0x10000 != 0;
        if repeat {
            //Closed form of the original add/subtract loops: greatest origin
            //congruent to X and <=clip.left. Widen the difference to avoid a
            //host overflow; admitted positive sprite/viewport bounds cap work.
            x = (i64::from(clip.0[0])
                - (i64::from(clip.0[0]) - i64::from(x)).rem_euclid(i64::from(size[0])))
                as i32;
        }
        let mut copies = Vec::new();
        loop {
            if let Some(copy) = bitmap_copy([x, y], size, [0, 0], true, clip) {
                copies.push(copy);
            }
            if !repeat {
                break;
            }
            let next = x
                .checked_add(size[0])
                .ok_or("Plain repeat coordinate overflow.")?;
            if next >= clip.0[2] {
                break;
            }
            x = next;
        }
        Ok((index, copies))
    }

    pub(super) fn stage_palette(
        &self,
        index: usize,
        palette: super::palette_transform::PaletteTransform,
    ) -> Result<Option<super::palette_transform::PaletteUpdate>, String> {
        let frame = self
            .frames
            .get(index)
            .ok_or("Missing selected plain palette frame.")?;
        frame.palette_cache.stage_sized(
            palette,
            frame.palette_pixels.as_ref(),
            &frame.rgba,
            frame.size.map(usize::from),
        )
    }

    pub(super) fn install_palette(
        &mut self,
        index: usize,
        update: super::palette_transform::PaletteUpdate,
    ) {
        let frame = &mut self.frames[index];
        frame.palette_cache.install(
            update,
            &frame.rgba,
            frame.size.map(usize::from),
            &mut frame.texture,
        );
    }

    pub(super) fn paint(
        &mut self,
        painter: &Painter,
        frame: Frame,
        index: usize,
        copies: &[BitmapCopy],
        subpixel_x: i32,
    ) {
        let Some(sprite) = self.frames.get_mut(index) else {
            return;
        };
        if copies.is_empty() {
            return;
        }
        let texture = sprite.texture.get_or_insert_with(|| {
            painter.ctx().load_texture(
                "normal-selected-plain-layer",
                sprite
                    .palette_cache
                    .image(sprite.size.map(usize::from), &sprite.rgba),
                ui::TextureOptions::SHARP,
            )
        });
        let [width, height] = sprite.size.map(f32::from);
        let origin = frame.origin + ui::vec2(subpixel_x as f32 / 65536.0, 0.0) * frame.scale;
        for copy in copies {
            let [left, top, right, bottom] = copy.destination.0;
            let [sx, sy, sr, sb] = copy.source.0;
            painter.image(
                texture.id(),
                Rect::from_min_max(
                    origin + ui::vec2(left as f32, top as f32) * frame.scale,
                    origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                ),
                Rect::from_min_max(
                    ui::pos2(sx as f32 / width, sy as f32 / height),
                    ui::pos2(sr as f32 / width, sb as f32 / height),
                ),
                Color32::WHITE,
            );
        }
    }
}
