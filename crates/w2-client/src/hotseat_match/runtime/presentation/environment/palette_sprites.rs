//! Packed sprite frames retaining their actual registered device-slot groups.
//! One lazy decoder owns the resource's mapped groups. Both base RGBA and the
//! palette sidecar come from the same cropped device indices, never RGB lookup.

use super::{
    palette_pixels::{PalettePixels, PaletteSprite},
    palette_prefix::DevicePalettePrefix,
};
use crate::StringErr;
use crate::{
    preview::{MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS, PreviewImage},
    sprite_preview::{SpritePreview, SpritePreviewInfo},
};
use w2_formats::{
    palette::CompactIndexRemap,
    sprite::{SpriteEnvelope, SpriteProfile},
    sprite_decode::SpriteDecoder,
    sprite_frame::decode_frame,
    sprite_layout::SpriteLayout,
    sprite_select::select_frame,
};

pub(in crate::hotseat_match) fn prepare_packed_resource_palette_frames(
    bytes: &[u8],
    profile: SpriteProfile,
    maximum_rgba: usize,
    maximum_groups: usize,
    prefix: &DevicePalettePrefix,
    resource: u32,
) -> Result<Vec<Option<PaletteSprite>>, String> {
    if !matches!(
        profile,
        SpriteProfile::Packed80 | SpriteProfile::Packed16 | SpriteProfile::ThemePacked32
    ) {
        return Err("Packed palette frames require a checked packed sprite profile.".to_owned());
    }
    let group = prefix
        .resource_group(resource)
        .ok_or("Packed palette frames require the actual registered resource group.")?;
    let envelope = SpriteEnvelope::parse_with_profile(bytes, profile).string_err()?;
    let layout = SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
    let aggregate = layout.aggregate();
    if aggregate.frame_count == 0 {
        return Ok(Vec::new());
    }
    let multiplier = if aggregate.fields[0] & 2 != 0 {
        u32::from(aggregate.frame_count) * 2 - 1
    } else {
        u32::from(aggregate.frame_count)
    };
    //Preflight every selected frame and both aggregate retained budgets before
    //constructing the decoder or allocating decoded groups/pixel buffers.
    let mut total_rgba = 0_usize;
    let mut total_groups = 0_usize;
    for ordinal in 0..u32::from(aggregate.frame_count) {
        let phase = (ordinal * 65536).div_ceil(multiplier);
        let selected = select_frame(&layout, phase).string_err()?;
        if u32::from(selected.index) != ordinal {
            return Err("The packed sprite phase cannot address its checked frame.".to_owned());
        }
        if selected.width <= 0 || selected.height <= 0 {
            continue;
        }
        if selected.width > i32::from(MAX_PREVIEW_DIMENSION)
            || selected.height > i32::from(MAX_PREVIEW_DIMENSION)
        {
            return Err("A packed frame exceeds the normal sprite dimension bound.".to_owned());
        }
        let pixels = (selected.width as usize)
            .checked_mul(selected.height as usize)
            .filter(|count| *count <= MAX_PREVIEW_PIXELS)
            .ok_or("Packed frame expansion exceeds the normal pixel bound.")?;
        total_rgba = total_rgba
            .checked_add(
                pixels
                    .checked_mul(4)
                    .ok_or("Packed frame RGBA size overflow.")?,
            )
            .filter(|total| *total <= maximum_rgba)
            .ok_or("Packed frames exceed the bounded decoded cache.")?;
        total_groups = total_groups
            .checked_add(pixels)
            .filter(|total| *total <= maximum_groups)
            .ok_or("Packed palette frames exceed the bounded sidecar cache.")?;
    }
    let slots = prefix.mapping(group, envelope.palette_triplets).map_err(|error| format!(
        "Packed atlas resource{resource:#x}, profile{profile:?}, native group{group}: {error}"))?;
    let remap = CompactIndexRemap::new(&slots).string_err()?;
    let mut decoder = SpriteDecoder::new(&layout, remap).string_err()?;
    let mut frames = Vec::new();
    frames
        .try_reserve_exact(usize::from(aggregate.frame_count))
        .map_err(|_| "Could not reserve the bounded packed frame list.")?;
    for ordinal in 0..u32::from(aggregate.frame_count) {
        let phase = (ordinal * 65536).div_ceil(multiplier);
        let selected = select_frame(&layout, phase).string_err()?;
        if selected.width <= 0 || selected.height <= 0 {
            frames.push(None);
            continue;
        }
        let frame = decode_frame(&mut decoder, phase).string_err()?;
        let width = selected.width as u16;
        let height = selected.height as u16;
        let indices = crop_device_rows(
            frame.bytes,
            frame.stride,
            usize::from(width),
            usize::from(height),
        )?;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(indices.len() * 4)
            .map_err(|_| "Could not reserve bounded packed frame RGBA.")?;
        for &slot in &indices {
            if slot == 0 {
                //The actual sprite recipient skips device slot0, including
                //registered opaque black at another slot.
                rgba.extend_from_slice(&[0; 4]);
            } else {
                let [r, g, b] = prefix
                    .color(slot)
                    .ok_or("A packed frame uses an unresolved nonzero device color.")?;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let groups = PalettePixels::from_device_indices(&indices, &rgba, maximum_groups)?;
        frames.push(Some(PaletteSprite {
            preview: SpritePreview {
                image: PreviewImage {
                    width,
                    height,
                    rgba,
                    label: "Selected packed scene sprite".to_owned(),
                },
                info: SpritePreviewInfo {
                    phase,
                    index: selected.index,
                    frame_count: aggregate.frame_count,
                    width,
                    height,
                    offset_x: selected.offset_x,
                    offset_y: selected.offset_y,
                },
            },
            groups,
        }));
    }
    Ok(frames)
}

fn crop_device_rows(
    bytes: &[u8],
    stride: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || stride < width {
        return Err("Packed frame device rows have invalid dimensions or stride.".to_owned());
    }
    let span = (height - 1)
        .checked_mul(stride)
        .and_then(|offset| offset.checked_add(width))
        .filter(|span| *span <= bytes.len())
        .ok_or("Packed frame device rows exceed their checked span.")?;
    let pixels = width
        .checked_mul(height)
        .filter(|count| *count <= MAX_PREVIEW_PIXELS)
        .ok_or("Packed frame device rows exceed the normal pixel bound.")?;
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(pixels)
        .map_err(|_| "Could not reserve bounded packed device rows.")?;
    for row in bytes[..span].chunks(stride) {
        indices.extend_from_slice(&row[..width]);
    }
    Ok(indices)
}
