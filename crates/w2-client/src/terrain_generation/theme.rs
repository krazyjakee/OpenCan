//! Bounded Level.dir adapter. The exact palette owner is job-local and images
//! are registered in original load order, including unused soil/reflections.
use super::palette::{INDEX_END, LandgenPalette};
use super::*;
use crate::StringErr;
use sha2::{Digest, Sha256};
use w2_formats::{
    archive::Directory,
    image::{ImageDepth, ImageRecord},
};
use w2_terrain::{IndexedImage, MAX_IMAGE_BYTES, MAX_OBJECTS, MAX_THEME_BYTES, Object, Theme};

fn entry<'a>(directory: &Directory<'a>, name: &str) -> Result<&'a [u8], String> {
    directory
        .get(name)
        .map(|entry| entry.data)
        .ok_or_else(|| format!("Terrain theme is missing {name}."))
}

fn decode_image(
    bytes: &[u8],
    palette: &mut LandgenPalette,
    total: &mut usize,
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<IndexedImage, String> {
    checkpoint()?;
    let image = ImageRecord::parse(bytes).string_err()?;
    let count = usize::from(image.width) * usize::from(image.height);
    if image.depth != ImageDepth::Indexed8 || count > MAX_IMAGE_BYTES {
        return Err("Terrain theme requires bounded indexed images.".to_owned());
    }
    *total = total
        .checked_add(count)
        .ok_or("Terrain theme size overflow.")?;
    if *total > MAX_THEME_BYTES {
        return Err("Decoded terrain theme exceeds 16 MiB.".to_owned());
    }
    let pixels = palette.decode(&image)?;
    checkpoint()?;
    IndexedImage::new(image.width, image.height, pixels).string_err()
}

fn ascii_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn object_words(bytes: &[u8]) -> Result<[i32; 6], String> {
    if bytes.len() > 256 {
        return Err("Terrain object settings exceed 256 bytes.".to_owned());
    }
    let mut cursor = 0;
    let mut words = [0; 6];
    for word in &mut words {
        // Reuse the accepted checked %d consumer for numeric range/sign/prefix
        // semantics. A missing conversion rejects; its friction default has no
        // meaning here and is never substituted for an object setting.
        let value = w2_formats::theme_sidecar::parse_friction(&bytes[cursor..])
            .map_err(|_| "Terrain object has an invalid signed setting.")?;
        if value.used_default {
            return Err("Terrain object needs six signed decimal settings.".to_owned());
        }
        *word = value.raw;
        while bytes.get(cursor).copied().is_some_and(ascii_space) {
            cursor += 1;
        }
        if bytes
            .get(cursor)
            .copied()
            .is_some_and(|byte| matches!(byte, b'+' | b'-'))
        {
            cursor += 1;
        }
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            cursor += 1;
        }
    }
    // Six original fscanf calls consume only these settings, leaving a suffix.
    if words[0] < 0 || !(0..=3).contains(&words[5]) {
        return Err("Terrain object settings are outside the supported profile.".to_owned());
    }
    Ok(words)
}

pub(super) fn load_theme(
    source: &dyn AssetSource,
    theme_path: &str,
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<(Theme, [u8; 32]), String> {
    w2_assets::AssetPath::parse(theme_path).string_err()?;
    let path = format!("{}/Level.dir", theme_path.trim_end_matches(['\\', '/']));
    checkpoint()?;
    let asset = source.read(&path).string_err()?;
    if asset.bytes.len() > crate::source::SHELL_READ_BYTES {
        return Err("Terrain theme archive exceeds 16 MiB.".to_owned());
    }
    checkpoint()?;
    let digest = Sha256::digest(&asset.bytes).into();
    let directory = Directory::parse(&asset.bytes).string_err()?;
    let mut palette = LandgenPalette::new()?;
    let mut total = 0;
    let text = decode_image(
        entry(&directory, "text.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let soil = decode_image(
        entry(&directory, "soil.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let grass = decode_image(
        entry(&directory, "grass.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let left = decode_image(
        entry(&directory, "bridge-l.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let middle = decode_image(
        entry(&directory, "bridge.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let right = decode_image(
        entry(&directory, "bridge-r.img")?,
        &mut palette,
        &mut total,
        checkpoint,
    )?;
    let index = entry(&directory, "index.txt")?;
    if index.len() > 4096 {
        return Err("Terrain object index exceeds 4096 bytes.".to_owned());
    }
    let mut names = Vec::new();
    let mut ended = false;
    for token in index
        .split(|byte| ascii_space(*byte))
        .filter(|token| !token.is_empty())
    {
        if token == INDEX_END.as_bytes() {
            ended = true;
            break;
        }
        if token.len() > 31 || names.len() >= MAX_OBJECTS {
            return Err("Terrain object index exceeds the supported name/count bounds.".to_owned());
        }
        let token = std::str::from_utf8(token)
            .map_err(|_| "Terrain object index has an unsupported name.")?;
        w2_assets::AssetPath::parse(token).string_err()?;
        names.push(token);
    }
    if !ended && names.len() != MAX_OBJECTS {
        return Err("Terrain object index is missing its terminator.".to_owned());
    }
    let mut objects = Vec::new();
    for name in names {
        for reflected in [false, true] {
            checkpoint()?;
            let words = object_words(entry(&directory, &format!("{name}.inf"))?)?;
            // Each variant loads its own image into the same palette owner before
            // reflection. Deduplicating the load would change palette chronology.
            let mut image = decode_image(
                entry(&directory, &format!("{name}.img"))?,
                &mut palette,
                &mut total,
                checkpoint,
            )?;
            let mut direction = words[5] as u8;
            if reflected {
                let original = image.clone();
                image.pixels.fill(0);
                // Reflection shares the same checked indexed primitive as the core.
                let mut target = w2_render::indexed::IndexedTarget::new(
                    &mut image.pixels,
                    u32::from(image.width),
                    u32::from(image.height),
                    usize::from(image.width),
                    w2_render::indexed::IndexedClip {
                        left: 0,
                        top: 0,
                        right: i32::from(image.width),
                        bottom: i32::from(image.height),
                    },
                )
                .string_err()?;
                let source = w2_render::indexed::IndexedSource::new(
                    &original.pixels,
                    u32::from(original.width),
                    u32::from(original.height),
                    usize::from(original.width),
                )
                .string_err()?;
                w2_render::indexed::draw_indexed_zero_skip(
                    &mut target,
                    &source,
                    w2_render::indexed::IndexedDrawRequest {
                        dx: 0,
                        dy: 0,
                        width: i32::from(original.width),
                        height: i32::from(original.height),
                        source_x: 0,
                        source_y: 0,
                        direction: w2_render::indexed::IndexedDirection::ReverseX,
                    },
                )
                .string_err()?;
                if direction < 2 {
                    direction ^= 1;
                }
            }
            objects.push(Object {
                weight: words[0] as u32,
                operation: words[1] as u32,
                second_mask: words[2] != 0,
                first_mask: words[3] != 0,
                reserve_cells: words[4] != 0,
                direction,
                image,
            });
        }
    }
    let theme = Theme {
        palette: palette.colors()?,
        text,
        soil,
        grass,
        bridges: [left, middle, right],
        objects,
    };
    theme.validate().string_err()?;
    checkpoint()?;
    Ok((theme, digest))
}

/// The theme's tiled land texture, `text.img`, in its own palette colours:
/// the colours generation gives solid pixels before grass and objects.
pub(super) fn land_texture(source: &dyn AssetSource, theme_path: &str) -> Result<Vec<u8>, String> {
    w2_assets::AssetPath::parse(theme_path).string_err()?;
    let path = format!("{}/Level.dir", theme_path.trim_end_matches(['\\', '/']));
    let asset = source.read(&path).string_err()?;
    if asset.bytes.len() > crate::source::SHELL_READ_BYTES {
        return Err("Terrain theme archive exceeds 16 MiB.".to_owned());
    }
    let directory = Directory::parse(&asset.bytes).string_err()?;
    let record = ImageRecord::parse(entry(&directory, "text.img")?).string_err()?;
    if record.width != 256 || record.height != 256 {
        return Err("Terrain theme land texture must be 256 × 256.".to_owned());
    }
    Ok(crate::indexed_preview::decode_indexed_preview(&record)
        .string_err()?
        .rgba)
}
