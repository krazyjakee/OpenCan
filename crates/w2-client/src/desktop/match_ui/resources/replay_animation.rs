//! Optional602 from the same already-parsed Gfx archive. Retain every checked
//! frame once; selection later supplies the original caller's phase word.
use crate::StringErr;
use crate::{
    preview::PreviewImage,
    sprite_preview::{SpritePreview, SpritePreviewInfo},
};
use sha2::{Digest, Sha256};
use w2_formats::{
    ordinary_theme_sprite::OrdinaryThemeSprite,
    palette::CompactIndexRemap,
    palette_display::Rgb8Palette,
    palette_registry::PaletteRegistry,
    sprite::{SpriteEnvelope, SpriteProfile},
    sprite_decode::SpriteDecoder,
    sprite_frame::decode_frame,
    sprite_layout::{SpriteAggregate, SpriteLayout},
    sprite_select::{SpriteSelection, select_frame, select_index},
};

const MAX_RGBA: usize = 8 * 1024 * 1024;

pub(super) struct ReplayAnimation {
    aggregate: SpriteAggregate,
    frames: Vec<Option<SpritePreview>>,
    digest: [u8; 32],
}

impl ReplayAnimation {
    pub(super) fn prepare(bytes: &[u8]) -> Result<Self, String> {
        let (profile, envelope) = [
            SpriteProfile::Packed80,
            SpriteProfile::ThemePacked32,
            SpriteProfile::ThemeUnpacked80,
        ]
        .into_iter()
        .find_map(|profile| {
            SpriteEnvelope::parse_with_profile(bytes, profile)
                .ok()
                .map(|envelope| (profile, envelope))
        })
        .ok_or("Original replay602 has no checked ordinary sprite envelope.")?;
        let layout = SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
        let aggregate = layout.aggregate();
        if aggregate.frame_count == 0 {
            return Ok(Self {
                aggregate,
                frames: Vec::new(),
                digest: Sha256::digest(bytes).into(),
            });
        }
        let multiplier = if aggregate.fields[0] & 2 != 0 {
            u32::from(aggregate.frame_count) * 2 - 1
        } else {
            u32::from(aggregate.frame_count)
        };
        let mut total = 0_usize;
        for ordinal in 0..u32::from(aggregate.frame_count) {
            let phase = (ordinal * 65536).div_ceil(multiplier);
            let selected = select_frame(&layout, phase).string_err()?;
            if u32::from(selected.index) != ordinal {
                return Err("Original replay602 phase cannot address its checked frame.".to_owned());
            }
            if selected.width <= 0 || selected.height <= 0 {
                continue;
            }
            if selected.width > 1024 || selected.height > 768 {
                return Err(
                    "Original replay602 exceeds the bounded1024x768 frame extent.".to_owned(),
                );
            }
            let pixels = (selected.width as usize)
                .checked_mul(selected.height as usize)
                .ok_or("Original replay602 frame extent overflow.")?;
            total = total
                .checked_add(
                    pixels
                        .checked_mul(4)
                        .ok_or("Original replay602 RGBA overflow.")?,
                )
                .filter(|total| *total <= MAX_RGBA)
                .ok_or("Original replay602 exceeds the bounded eight-MiB frame cache.")?;
        }
        let mut registry = PaletteRegistry::new(1, 255).string_err()?;
        let mut slots = Vec::with_capacity(usize::from(profile.palette_count()));
        for rgb in envelope.palette_triplets.as_chunks::<3>().0 {
            slots.push(
                registry
                    .register(rgb.map(u16::from))
                    .ok_or("Original replay602 palette is exhausted.")?,
            );
        }
        let palette = Rgb8Palette::from_registry(&registry);
        let remap = CompactIndexRemap::new(&slots).string_err()?;
        let mut frames = Vec::new();
        frames
            .try_reserve_exact(usize::from(aggregate.frame_count))
            .map_err(|_| "Could not reserve the bounded replay602 frame list.")?;
        if aggregate.frame_count != 0 {
            if profile == SpriteProfile::ThemeUnpacked80 {
                let sprite = OrdinaryThemeSprite::parse(bytes).string_err()?;
                let mut spans = Vec::new();
                for record in layout.frames() {
                    let width = i32::from(record.right) - i32::from(record.left);
                    let height = i32::from(record.bottom) - i32::from(record.top);
                    if width <= 0 || height <= 0 {
                        continue;
                    }
                    let start = record.word as usize;
                    let end = start
                        .checked_add(width as usize * height as usize)
                        .ok_or("Original replay602 span overflow.")?;
                    if spans.iter().any(|&(low, high)| start < high && low < end) {
                        return Err("Overlapping replay602 spans require the original global palette context.".to_owned());
                    }
                    spans.push((start, end));
                }
                let pixels = sprite.mapped(remap).string_err()?;
                for ordinal in 0..u32::from(aggregate.frame_count) {
                    let phase = (ordinal * 65536).div_ceil(multiplier);
                    let selected = select_frame(&layout, phase).string_err()?;
                    if selected.width <= 0 || selected.height <= 0 {
                        frames.push(None);
                        continue;
                    }
                    let frame = pixels.frame(phase).string_err()?;
                    frames.push(Some(preview(
                        frame.bytes,
                        frame.stride,
                        selected,
                        phase,
                        aggregate.frame_count,
                        &palette,
                        true,
                    )?));
                }
            } else {
                let mut decoder = SpriteDecoder::new(&layout, remap).string_err()?;
                for ordinal in 0..u32::from(aggregate.frame_count) {
                    let phase = (ordinal * 65536).div_ceil(multiplier);
                    let selected = select_frame(&layout, phase).string_err()?;
                    if selected.width <= 0 || selected.height <= 0 {
                        frames.push(None);
                        continue;
                    }
                    let frame = decode_frame(&mut decoder, phase).string_err()?;
                    frames.push(Some(preview(
                        frame.bytes,
                        frame.stride,
                        selected,
                        phase,
                        aggregate.frame_count,
                        &palette,
                        false,
                    )?));
                }
            }
        }
        Ok(Self {
            aggregate,
            frames,
            digest: Sha256::digest(bytes).into(),
        })
    }

    pub(super) fn frame(&self, phase: u32) -> Result<Option<(&SpritePreview, [u8; 32])>, String> {
        if self.aggregate.frame_count == 0 {
            return Ok(None);
        }
        let index = select_index(self.aggregate, phase).string_err()?;
        Ok(self.frames[usize::from(index)]
            .as_ref()
            .map(|frame| (frame, self.digest)))
    }
}

fn preview(
    bytes: &[u8],
    stride: usize,
    selected: SpriteSelection,
    phase: u32,
    frame_count: u16,
    palette: &Rgb8Palette,
    raw_tails: bool,
) -> Result<SpritePreview, String> {
    let width = selected.width as u16;
    let height = selected.height as u16;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(usize::from(width) * usize::from(height) * 4)
        .map_err(|_| "Could not reserve the bounded replay602 frame.")?;
    for row in bytes.chunks_exact(stride) {
        for (column, &slot) in row[..usize::from(width)].iter().enumerate() {
            if slot == 0 {
                rgba.extend_from_slice(&[0; 4]);
                continue;
            }
            if raw_tails && column >= usize::from(width) / 4 * 4 {
                return Err(
                    "Original replay602 raw row tails require their actual global palette context."
                        .to_owned(),
                );
            }
            let [r, g, b] = palette
                .color(slot)
                .ok_or("Original replay602 has an unresolved device color.")?;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Ok(SpritePreview {
        image: PreviewImage {
            width,
            height,
            rgba,
            label: "Original animated replay602".to_owned(),
        },
        info: SpritePreviewInfo {
            phase,
            index: selected.index,
            frame_count,
            width,
            height,
            offset_x: selected.offset_x,
            offset_y: selected.offset_y,
        },
    })
}
