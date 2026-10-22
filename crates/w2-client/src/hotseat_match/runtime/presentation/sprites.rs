//! Prepared sprite atlases shared by the world, scene and overlay painters.
use super::*;
use crate::StringErr;

#[derive(Clone)]
pub(super) struct Atlas {
    pub(super) indexed:
        Option<crate::hotseat_match::runtime::presentation::environment::PaletteImage>,
    pub(super) gpu_image: Option<ui::IndexedImage>,
    pub(super) frames: std::sync::Arc<SceneAtlas>,
    pub(super) texture: Option<TextureHandle>,
    pub(super) palette_groups: Option<
        std::sync::Arc<[crate::hotseat_match::runtime::presentation::environment::PaletteGroup]>,
    >,
    pub(super) palette_rgba: Option<Vec<u8>>,
}
#[derive(Clone)]
pub(super) struct Sprite {
    pub(super) resource: u32,
    pub(super) aggregate: SpriteAggregate,
    /// Original phase indices include nondrawable frames; atlas slots do not.
    pub(super) frame_slots: Vec<Option<usize>>,
    pub(super) atlases: Vec<Atlas>,
}

#[derive(Clone)]
pub(in crate::hotseat_match) struct PreparedSprites(pub(super) Vec<Sprite>);

impl MatchPresentation {
    pub(super) fn prepare_sprites(core: &MatchCore) -> Result<Vec<Sprite>, String> {
        let mut sprites = Vec::with_capacity(core.resources.sprites.len());
        let mut decoded_bytes = 0usize;
        let mut atlas_bytes = 0usize;
        let effects = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .ok()
            .into_iter()
            .flat_map(|records| records.effects.iter())
            .map(|source| (source.resource, source.bytes.as_ref(), source.profile));
        for (resource, bytes, profile) in core
            .resources
            .sprites
            .iter()
            .chain(&core.resources.slope_sprites)
            .map(|source| {
                (
                    source.resource,
                    source.bytes.as_slice(),
                    core.resources.checked_sprite_profile(source.resource),
                )
            })
            .chain(effects)
        {
            let envelope = SpriteEnvelope::parse_with_profile(bytes, profile).string_err()?;
            let layout = SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
            let aggregate = layout.aggregate();
            let metadata = w2_sim::provider_phase::ProviderPhaseEntry::from_loaded_sprite(
                resource,
                0,
                aggregate.word,
                aggregate.fields[0],
                aggregate.frame_count,
            );
            let prefix = core
                .resources
                .environment_scene_art
                .as_ref()
                .as_ref()
                .ok()
                .and_then(|records| records.device_prefix.as_ref().ok());
            let remaining_rgba = 32 * 1024 * 1024 - decoded_bytes;
            let mut palette_frames = if let Some(prefix) = prefix {
                Some(
                    if profile == w2_formats::sprite::SpriteProfile::ThemeUnpacked32 {
                        crate::hotseat_match::runtime::presentation::environment::prepare_ordinary_resource_palette_frames_with_profile(
                            bytes, profile, remaining_rgba, remaining_rgba / 4, prefix, resource)?
                    } else if profile == w2_formats::sprite::SpriteProfile::ThemeUnpacked80 {
                        crate::hotseat_match::runtime::presentation::environment::prepare_ordinary_resource_palette_frames(
                        bytes, remaining_rgba, remaining_rgba / 4, prefix, resource)?
                    } else {
                        crate::hotseat_match::runtime::presentation::environment::prepare_packed_resource_palette_frames(
                        bytes, profile, remaining_rgba, remaining_rgba / 4, prefix, resource)?
                    },
                )
            } else {
                None
            };
            let mut ordinary = if palette_frames.is_none()
                && profile == w2_formats::sprite::SpriteProfile::ThemeUnpacked32
            {
                Some(crate::hotseat_match::runtime::presentation::environment::prepare_ordinary_resource_frames_with_profile(
                    bytes, profile, 32 * 1024 * 1024, core.resources.environment_scene_art.as_ref().as_ref()
                        .ok().and_then(|records| records.device_prefix.as_ref().ok()), resource)?)
            } else if palette_frames.is_none()
                && profile == w2_formats::sprite::SpriteProfile::ThemeUnpacked80
            {
                Some(crate::hotseat_match::runtime::presentation::environment::prepare_ordinary_resource_frames(
                    bytes, 32 * 1024 * 1024, core.resources.environment_scene_art.as_ref().as_ref()
                        .ok().and_then(|records| records.device_prefix.as_ref().ok()), resource)?)
            } else {
                None
            };
            let mut decoded = Vec::with_capacity(usize::from(aggregate.frame_count));
            let mut decoded_masks = Vec::with_capacity(usize::from(aggregate.frame_count));
            let mut frame_slots = Vec::with_capacity(usize::from(aggregate.frame_count));
            for frame in 0..u32::from(aggregate.frame_count) {
                let phase = (frame * 65536).div_ceil(metadata.divisor_18 as u32);
                let selected =
                    w2_formats::sprite_select::select_frame(&layout, phase).string_err()?;
                // Original40cac5 skips nonpositive frames before drawing.
                // Retain the phase slot without nonexistent or invented pixels.
                if selected.width <= 0 || selected.height <= 0 {
                    frame_slots.push(None);
                    continue;
                }
                let (frame, palette_pixels) = if let Some(frames) = &mut palette_frames {
                    let sprite = frames
                        .get_mut(frame as usize)
                        .and_then(Option::take)
                        .ok_or("Missing checked indexed palette frame.")?;
                    (sprite.preview, Some(sprite.groups))
                } else if let Some(frames) = &mut ordinary {
                    (
                        frames[frame as usize]
                            .take()
                            .ok_or("Missing checked ordinary theme frame.")?,
                        None,
                    )
                } else {
                    (
                        decode_sprite_preview_with_profile_at_phase(bytes, profile, phase)
                            .map_err(|error| {
                                format!("Match sprite {resource:#x} phase {phase}: {error}")
                            })?,
                        None,
                    )
                };
                frame_slots.push(Some(decoded.len()));
                decoded_bytes = decoded_bytes
                    .checked_add(frame.image.rgba.len())
                    .ok_or("Match sprite size overflow.")?;
                if decoded_bytes > 32 * 1024 * 1024 {
                    return Err("Match sprites exceed the decoded cache limit.".to_owned());
                }
                decoded.push(frame);
                decoded_masks.push(palette_pixels);
            }
            let mut atlases = Vec::new();
            for (ordinal, chunk) in decoded.chunks(MAX_ATLAS_FRAMES).enumerate() {
                let frames =
                    SceneAtlas::prepare(chunk).map_err(|error| error.message().to_owned())?;
                let masks = &decoded_masks
                    [ordinal * MAX_ATLAS_FRAMES..ordinal * MAX_ATLAS_FRAMES + chunk.len()];
                let palette_groups: Option<
                    std::sync::Arc<
                        [crate::hotseat_match::runtime::presentation::environment::PaletteGroup],
                    >,
                > = if masks.iter().all(Option::is_some) {
                    let sources = chunk
                        .iter()
                        .zip(masks)
                        .map(|(preview, groups)| {
                            groups
                                .as_ref()
                                .map(|groups| (preview, groups))
                                .ok_or("Missing indexed frame palette identity.")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Some(atlas_palette::pack(&frames, &sources)?.into())
                } else if masks.iter().all(Option::is_none) {
                    None
                } else {
                    return Err(
                        "A normal atlas cannot mix checked and unavailable palette identities."
                            .to_owned(),
                    );
                };
                atlas_bytes = atlas_bytes
                    .checked_add(frames.image().rgba.len())
                    .ok_or("Match atlas size overflow.")?;
                if atlas_bytes > 48 * 1024 * 1024 {
                    return Err("Match sprites exceed the atlas cache limit.".to_owned());
                }
                let size = [
                    usize::from(frames.image().width),
                    usize::from(frames.image().height),
                ];
                let indexed = if let Some(groups) = palette_groups.as_ref() {
                    Some(crate::hotseat_match::runtime::presentation::environment::PaletteImage::new(
                        size,
                        crate::hotseat_match::runtime::presentation::environment::PalettePixelView {
                            base_rgba: &frames.image().rgba, groups,
                        },
                    )?)
                } else if core.resources.environment_scene_art.as_ref().is_err() {
                    Some(
                        crate::hotseat_match::runtime::presentation::environment::PaletteImage::fixed(
                            size,
                            &frames.image().rgba,
                        )?,
                    )
                } else {
                    None
                };
                atlases.push(Atlas {
                    indexed,
                    gpu_image: None,
                    frames: std::sync::Arc::new(frames),
                    texture: None,
                    palette_groups,
                    palette_rgba: None,
                });
            }
            sprites.push(Sprite {
                resource,
                aggregate,
                frame_slots,
                atlases,
            });
        }
        Ok(sprites)
    }

    pub(in crate::hotseat_match::runtime) fn prepared_sprites(&self) -> PreparedSprites {
        let mut sprites = self.sprites.clone();
        // Cache immutable source atlases only; no context-bound texture or
        // transformed recipient is retained by the factory or a later match.
        for sprite in &mut sprites {
            for atlas in &mut sprite.atlases {
                atlas.texture = None;
                atlas.palette_rgba = None;
                atlas.gpu_image = None;
            }
        }
        PreparedSprites(sprites)
    }
}
