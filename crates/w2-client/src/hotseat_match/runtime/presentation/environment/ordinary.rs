//! Ordinary unpacked theme frames, borrowing the existing format decoder.
//! Debris and Water effects feed the SAME normal atlas/painter from this owner.
//! Start supplies the completed original palette groups. Ordinary directory
//! spans are remapped eagerly in file order, including overlapping spans;
//! unchanged tail bytes retain their device identity.

use crate::StringErr;
use crate::{
    preview::{MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS, PreviewImage},
    sprite_preview::{SpritePreview, SpritePreviewInfo},
};
use w2_formats::{
    ordinary_theme_sprite::OrdinaryThemeSprite, palette::CompactIndexRemap,
    palette_display::Rgb8Palette, palette_registry::PaletteRegistry, sprite::SpriteProfile,
    sprite_select::select_frame,
};

///Normal atlas preparation selects the group from the same successful449120
///registrations, including later Gfx replacement of a Water handle.
pub(in crate::hotseat_match) fn prepare_ordinary_resource_frames(
    bytes: &[u8],
    maximum: usize,
    prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
    resource: u32,
) -> Result<Vec<Option<SpritePreview>>, String> {
    prepare_ordinary_resource_frames_with_profile(
        bytes,
        SpriteProfile::ThemeUnpacked80,
        maximum,
        prefix,
        resource,
    )
}

pub(in crate::hotseat_match) fn prepare_ordinary_resource_frames_with_profile(
    bytes: &[u8],
    profile: SpriteProfile,
    maximum: usize,
    prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
    resource: u32,
) -> Result<Vec<Option<SpritePreview>>, String> {
    prepare_ordinary_frames_retaining(
        bytes,
        profile,
        maximum,
        prefix,
        prefix.and_then(|palette| palette.resource_group(resource)),
        None,
        |_, _| Ok(()),
    )
    .map_err(|error| format!("Ordinary atlas resource{resource:#x}: {error}"))
}

///The normal dynamic-palette consumer retains actual device group identity
///beside the same base frame. Legacy callers keep their existing RGBA API.
pub(in crate::hotseat_match) fn prepare_ordinary_resource_palette_frames(
    bytes: &[u8],
    maximum: usize,
    maximum_groups: usize,
    prefix: &super::palette_prefix::DevicePalettePrefix,
    resource: u32,
) -> Result<Vec<Option<super::palette_pixels::PaletteSprite>>, String> {
    prepare_ordinary_resource_palette_frames_with_profile(
        bytes,
        SpriteProfile::ThemeUnpacked80,
        maximum,
        maximum_groups,
        prefix,
        resource,
    )
}

pub(in crate::hotseat_match) fn prepare_ordinary_resource_palette_frames_with_profile(
    bytes: &[u8],
    profile: SpriteProfile,
    maximum: usize,
    maximum_groups: usize,
    prefix: &super::palette_prefix::DevicePalettePrefix,
    resource: u32,
) -> Result<Vec<Option<super::palette_pixels::PaletteSprite>>, String> {
    let group = prefix
        .resource_group(resource)
        .ok_or("The ordinary palette sidecar requires its actual registered resource group.")?;
    let mut groups = Vec::new();
    let frames = prepare_ordinary_frames_retaining(
        bytes,
        profile,
        maximum,
        Some(prefix),
        Some(group),
        Some(maximum_groups),
        |indices, rgba| {
            groups.push(super::palette_pixels::PalettePixels::from_device_indices(
                indices,
                rgba,
                maximum_groups,
            )?);
            Ok(())
        },
    )
    .map_err(|error| {
        format!("Ordinary palette atlas resource{resource:#x}, native group{group}: {error}")
    })?;
    let mut groups = groups.into_iter();
    frames
        .into_iter()
        .map(|frame| {
            frame
                .map(|preview| {
                    Ok(super::palette_pixels::PaletteSprite {
                        preview,
                        groups: groups
                            .next()
                            .ok_or("The ordinary palette sidecar lost its prepared frame.")?,
                    })
                })
                .transpose()
        })
        .collect()
}

pub(super) fn prepare_ordinary_frames_in_group(
    bytes: &[u8],
    maximum: usize,
    prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
    group: Option<usize>,
) -> Result<Vec<Option<SpritePreview>>, String> {
    prepare_ordinary_frames_retaining(
        bytes,
        SpriteProfile::ThemeUnpacked80,
        maximum,
        prefix,
        group,
        None,
        |_, _| Ok(()),
    )
}

fn prepare_ordinary_frames_retaining(
    bytes: &[u8],
    profile: SpriteProfile,
    maximum: usize,
    prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
    group: Option<usize>,
    maximum_groups: Option<usize>,
    mut retain: impl FnMut(&[u8], &[u8]) -> Result<(), String>,
) -> Result<Vec<Option<SpritePreview>>, String> {
    let sprite = OrdinaryThemeSprite::parse_with_profile(bytes, profile).string_err()?;
    let layout = sprite.layout();
    let aggregate = layout.aggregate();
    if aggregate.frame_count == 0 {
        return Ok(Vec::new());
    }
    let mut spans = Vec::with_capacity(usize::from(aggregate.frame_count));
    let mut total = 0_usize;
    for record in layout.frames() {
        let width = i32::from(record.right) - i32::from(record.left);
        let height = i32::from(record.bottom) - i32::from(record.top);
        if width <= 0 || height <= 0 {
            continue;
        }
        if width > i32::from(MAX_PREVIEW_DIMENSION) || height > i32::from(MAX_PREVIEW_DIMENSION) {
            return Err(
                "An ordinary theme frame exceeds the normal sprite dimension bound.".to_owned(),
            );
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|count| *count <= MAX_PREVIEW_PIXELS)
            .ok_or("Ordinary theme frame expansion exceeds the normal pixel bound.")?;
        total = total
            .checked_add(
                count
                    .checked_mul(4)
                    .ok_or("Ordinary theme frame size overflow.")?,
            )
            .filter(|total| *total <= maximum)
            .ok_or("Ordinary theme frames exceed the bounded decoded cache.")?;
        if maximum_groups.is_some_and(|maximum| total / 4 > maximum) {
            return Err("Ordinary palette frames exceed the bounded sidecar cache.".to_owned());
        }
        let start = record.word as usize;
        let end = start
            .checked_add(count)
            .ok_or("Ordinary theme frame span overflow.")?;
        if group.is_none()
            && spans
                .iter()
                .any(|&(prior_start, prior_end)| start < prior_end && prior_start < end)
        {
            return Err(
                "Overlapping ordinary theme frames require the original shared palette context."
                    .to_owned(),
            );
        }
        spans.push((start, end));
    }
    let mut registry = PaletteRegistry::new(1, 255).string_err()?;
    let mut slots = Vec::with_capacity(80);
    for rgb in sprite.envelope().palette_triplets.as_chunks::<3>().0 {
        slots.push(
            registry
                .register(rgb.map(u16::from))
                .ok_or("The ordinary theme palette cannot be retained.")?,
        );
    }
    let palette = Rgb8Palette::from_registry(&registry);
    if let (Some(group), Some(prefix)) = (group, prefix) {
        slots = prefix.mapping(group, sprite.envelope().palette_triplets)?;
    }
    let pixels = sprite
        .mapped(CompactIndexRemap::new(&slots).string_err()?)
        .string_err()?;
    let mut frames = Vec::with_capacity(usize::from(aggregate.frame_count));
    let multiplier = if aggregate.fields[0] & 2 != 0 {
        u32::from(aggregate.frame_count) * 2 - 1
    } else {
        u32::from(aggregate.frame_count)
    };
    for ordinal in 0..u32::from(aggregate.frame_count) {
        let phase = (ordinal * 65536).div_ceil(multiplier);
        let selected = select_frame(layout, phase).string_err()?;
        if u32::from(selected.index) != ordinal {
            return Err("The ordinary theme phase cannot address its checked frame.".to_owned());
        }
        if selected.width <= 0 || selected.height <= 0 {
            frames.push(None);
            continue;
        }
        let frame = pixels.frame(phase).string_err()?;
        let mut rgba = Vec::with_capacity(frame.bytes.len() * 4);
        for row in frame.bytes.chunks_exact(frame.stride) {
            for (column, &slot) in row.iter().enumerate() {
                //Only complete DWORD groups were remapped by402c90. A raw
                //positive tail is a device slot, never a compact RGB ordinal.
                if slot == 0 {
                    rgba.extend_from_slice(&[0; 4]);
                } else {
                    let [r, g, b] = if group.is_some() || column >= frame.stride / 4 * 4 {
                        super::colors::ScenePixelColor::GlobalIndex(slot).rgb_with(prefix)
                            .map_err(|_| "Selected ordinary theme has an unresolved nonzero global tail color.".to_owned())?
                    } else {
                        palette
                            .color(slot)
                            .ok_or("Unbound ordinary theme global color.")?
                    };
                    rgba.extend_from_slice(&[r, g, b, 255]);
                }
            }
        }
        retain(frame.bytes, &rgba)?;
        frames.push(Some(SpritePreview {
            image: PreviewImage {
                width: selected.width as u16,
                height: selected.height as u16,
                rgba,
                label: "Selected ordinary theme sprite".to_owned(),
            },
            info: SpritePreviewInfo {
                phase,
                index: selected.index,
                frame_count: aggregate.frame_count,
                width: selected.width as u16,
                height: selected.height as u16,
                offset_x: selected.offset_x,
                offset_y: selected.offset_y,
            },
        }));
    }
    Ok(frames)
}
