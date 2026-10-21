//! Ordinary resource6 frames for the same retained scene. This is neither
//! the plain water class nor a new asset loader/animation clock.
use super::{assets::ThemeSceneRecords, scene::Frame};
use crate::StringErr;
use crate::{preview::PreviewImage, sprite_preview::decode_sprite_preview_with_profile_at_phase};
use w2_formats::{
    sprite::{SpriteEnvelope, SpriteProfile},
    sprite_layout::{SpriteAggregate, SpriteLayout},
    sprite_select::select_index,
};
use w2_ui::{self as ui, Color32, Painter, Rect, TextureHandle};

const MAX_DEBRIS_RGBA_BYTES: usize = 16 * 1024 * 1024;

struct DebrisFrame {
    image: PreviewImage,
    palette_pixels: Option<super::palette_pixels::PalettePixels>,
    offset: [i32; 2],
    palette_cache: super::palette_transform::PaletteCache,
    texture: Option<TextureHandle>,
}

pub(super) struct SceneDebris {
    aggregate: SpriteAggregate,
    frames: Vec<Option<DebrisFrame>>,
}

impl SceneDebris {
    pub(super) fn exceeds_texture_limit(&self, side: usize) -> bool {
        self.frames.iter().flatten().any(|frame| {
            usize::from(frame.image.width) > side || usize::from(frame.image.height) > side
        })
    }

    pub(super) fn prepare(records: &ThemeSceneRecords) -> Result<Self, String> {
        let profile = records.debris_profile;
        let envelope = SpriteEnvelope::parse_with_profile(&records.debris, profile).string_err()?;
        let layout = SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
        let aggregate = layout.aggregate();
        if aggregate.frame_count == 0 {
            return Err("The selected debris has no frames.".to_owned());
        }
        let mut palette_frames = if let Ok(prefix) = records.device_prefix.as_ref() {
            Some(if profile == SpriteProfile::ThemeUnpacked80 {
                super::ordinary::prepare_ordinary_resource_palette_frames(
                    &records.debris,
                    MAX_DEBRIS_RGBA_BYTES,
                    MAX_DEBRIS_RGBA_BYTES / 4,
                    prefix,
                    6,
                )?
            } else {
                super::palette_sprites::prepare_packed_resource_palette_frames(
                    &records.debris,
                    profile,
                    MAX_DEBRIS_RGBA_BYTES,
                    MAX_DEBRIS_RGBA_BYTES / 4,
                    prefix,
                    6,
                )?
            })
        } else {
            None
        };
        let mut ordinary = if palette_frames.is_none() && profile == SpriteProfile::ThemeUnpacked80
        {
            Some(super::ordinary::prepare_ordinary_frames_in_group(
                &records.debris,
                MAX_DEBRIS_RGBA_BYTES,
                records.device_prefix.as_ref().ok(),
                records.device_prefix.as_ref().ok().map(|_| 1),
            )?)
        } else {
            None
        };
        let mut frames = Vec::with_capacity(usize::from(aggregate.frame_count));
        let mut total_bytes = 0_usize;
        let multiplier = if aggregate.fields[0] & 2 != 0 {
            u32::from(aggregate.frame_count) * 2 - 1
        } else {
            u32::from(aggregate.frame_count)
        };
        for index in 0..u32::from(aggregate.frame_count) {
            let phase = (index * 65536).div_ceil(multiplier);
            let record = layout
                .frame(index as usize)
                .ok_or("Missing checked debris frame.")?;
            let width = i32::from(record.right) - i32::from(record.left);
            let height = i32::from(record.bottom) - i32::from(record.top);
            if width <= 0 || height <= 0 {
                frames.push(None);
                continue;
            }
            let frame_bytes = (width as usize)
                .checked_mul(height as usize)
                .and_then(|count| count.checked_mul(4))
                .ok_or("Debris frame size overflow.")?;
            total_bytes = total_bytes
                .checked_add(frame_bytes)
                .ok_or("Debris cache size overflow.")?;
            if total_bytes > MAX_DEBRIS_RGBA_BYTES {
                return Err("The selected debris frames exceed the bounded scene cache.".to_owned());
            }
            let (image, offset, palette_pixels) = if let Some(frames) = &mut palette_frames {
                let frame = frames
                    .get_mut(index as usize)
                    .and_then(Option::take)
                    .ok_or("Missing checked debris palette frame.")?;
                (
                    frame.preview.image,
                    [frame.preview.info.offset_x, frame.preview.info.offset_y],
                    Some(frame.groups),
                )
            } else if let Some(frames) = &mut ordinary {
                let frame = frames[index as usize]
                    .take()
                    .ok_or("Missing checked ordinary debris frame.")?;
                (
                    frame.image,
                    [frame.info.offset_x, frame.info.offset_y],
                    None,
                )
            } else {
                let decoded =
                    decode_sprite_preview_with_profile_at_phase(&records.debris, profile, phase)
                        .string_err()?;
                if u32::from(decoded.info.index) != index {
                    return Err(
                        "The selected debris phase cannot address its checked frame.".to_owned(),
                    );
                }
                (
                    decoded.image,
                    [decoded.info.offset_x, decoded.info.offset_y],
                    None,
                )
            };
            let palette_cache = super::palette_transform::PaletteCache::prepared(
                [usize::from(image.width), usize::from(image.height)],
                palette_pixels.as_ref(),
                &image.rgba,
            )?;
            frames.push(Some(DebrisFrame {
                image,
                palette_pixels,
                offset,
                palette_cache,
                texture: None,
            }));
        }
        Ok(Self { aggregate, frames })
    }

    pub(super) fn palette_index(&self, phase: u32) -> Result<usize, String> {
        let index = usize::from(select_index(self.aggregate, phase).string_err()?);
        self.frames
            .get(index)
            .ok_or("Missing selected debris palette frame.")?;
        Ok(index)
    }

    pub(super) fn stage_palette(
        &self,
        index: usize,
        palette: super::palette_transform::PaletteTransform,
    ) -> Result<Option<super::palette_transform::PaletteUpdate>, String> {
        let frame = self
            .frames
            .get(index)
            .ok_or("Missing selected debris palette frame.")?;
        //An explicitly empty SPR frame has no pixels or texture to recolour.
        let Some(frame) = frame else {
            return Ok(None);
        };
        frame.palette_cache.stage_sized(
            palette,
            frame.palette_pixels.as_ref(),
            &frame.image.rgba,
            [
                usize::from(frame.image.width),
                usize::from(frame.image.height),
            ],
        )
    }

    pub(super) fn install_palette(
        &mut self,
        index: usize,
        update: super::palette_transform::PaletteUpdate,
    ) {
        let Some(frame) = &mut self.frames[index] else {
            return;
        };
        frame.palette_cache.install(
            update,
            &frame.image.rgba,
            [
                usize::from(frame.image.width),
                usize::from(frame.image.height),
            ],
            &mut frame.texture,
        );
    }

    pub(super) fn paint(
        &mut self,
        painter: &Painter,
        frame: Frame,
        position: [i32; 2],
        phase: u32,
    ) {
        //Original selection has no clock. This bounded retained aggregate
        //was checked at preparation; malformed phases do not select frame0.
        let Ok(index) = select_index(self.aggregate, phase) else {
            return;
        };
        let Some(Some(sprite)) = self.frames.get_mut(usize::from(index)) else {
            return;
        };
        let texture = sprite.texture.get_or_insert_with(|| {
            painter.ctx().load_texture(
                "normal-selected-debris",
                sprite.palette_cache.image(
                    [
                        usize::from(sprite.image.width),
                        usize::from(sprite.image.height),
                    ],
                    &sprite.image.rgba,
                ),
                ui::TextureOptions::NEAREST,
            )
        });
        let rect = Rect::from_min_size(
            frame.origin
                + ui::vec2(
                    ((position[0] >> 16).wrapping_sub(sprite.offset[0])) as f32,
                    ((position[1] >> 16).wrapping_sub(sprite.offset[1])) as f32,
                ) * frame.scale,
            ui::vec2(
                f32::from(sprite.image.width),
                f32::from(sprite.image.height),
            ) * frame.scale,
        );
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}
