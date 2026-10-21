//! Pack palette identity through the SAME retained RGBA atlas geometry.
//! No layout, colour lookup, palette transform or base pixel copy is owned here.

use crate::hotseat_match::runtime::presentation::environment::{PaletteGroup, PalettePixels};
use crate::scene_atlas::{MAX_ATLAS_FRAMES, SceneAtlas};
use crate::sprite_preview::SpritePreview;

//SceneAtlas's existing8192-side /32MiB RGBA bound. The mask uses one byte
//per actual atlas pixel, including unused padding and every extruded gutter.
const MAX_ATLAS_SIDE: usize = 8192;
const MAX_ATLAS_PIXELS: usize = 32 * 1024 * 1024 / 4;

#[derive(Clone, Copy)]
struct FrameGroups<'a> {
    groups: &'a [PaletteGroup],
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

pub(super) fn pack(
    atlas: &SceneAtlas,
    frames: &[(&SpritePreview, &PalettePixels)],
) -> Result<Vec<PaletteGroup>, String> {
    if frames.is_empty() || frames.len() > MAX_ATLAS_FRAMES || frames.len() != atlas.frame_count() {
        return Err("Palette atlas source count differs from its prepared RGBA atlas.".to_owned());
    }
    let image = atlas.image();
    let width = usize::from(image.width);
    let height = usize::from(image.height);
    let pixels = capacity(width, height, image.rgba.len())?;

    //Every source must match its SAME ordered AtlasFrame before allocation
    //or copying. A malformed late frame cannot publish a partial group atlas.
    let mut checked = [None; MAX_ATLAS_FRAMES];
    for (index, &(preview, groups)) in frames.iter().enumerate() {
        let slot = atlas
            .frame(index)
            .ok_or("Palette atlas is missing its prepared frame geometry.")?;
        let fw = usize::from(preview.image.width);
        let fh = usize::from(preview.image.height);
        if fw == 0
            || fh == 0
            || preview.info != slot.info
            || preview.info.width != preview.image.width
            || preview.info.height != preview.image.height
            || fw.checked_mul(fh).and_then(|count| count.checked_mul(4))
                != Some(preview.image.rgba.len())
            || slot.left == 0
            || slot.top == 0
            || slot
                .left
                .checked_add(fw)
                .and_then(|right| right.checked_add(1))
                .is_none_or(|right| right > width)
            || slot
                .top
                .checked_add(fh)
                .and_then(|bottom| bottom.checked_add(1))
                .is_none_or(|bottom| bottom > height)
        {
            return Err(
                "Palette atlas frame metadata differs from its prepared RGBA frame.".to_owned(),
            );
        }
        checked[index] = Some(FrameGroups {
            groups: groups.view(&preview.image.rgba)?.groups,
            left: slot.left - 1,
            top: slot.top - 1,
            width: fw,
            height: fh,
        });
    }

    let mut packed = Vec::new();
    packed
        .try_reserve_exact(pixels)
        .map_err(|_| "Could not reserve the bounded palette group atlas.".to_owned())?;
    //SceneAtlas initializes unused RGBA pixels to zero. Their group is fixed;
    //source transparency is copied below and never inferred from RGB/alpha.
    packed.resize(pixels, PaletteGroup::Fixed);
    for frame in checked[..frames.len()].iter().flatten() {
        for y in 0..frame.height + 2 {
            let sy = y.saturating_sub(1).min(frame.height - 1);
            for x in 0..frame.width + 2 {
                let sx = x.saturating_sub(1).min(frame.width - 1);
                packed[(frame.top + y) * width + frame.left + x] =
                    frame.groups[sy * frame.width + sx];
            }
        }
    }
    Ok(packed)
}

fn capacity(width: usize, height: usize, rgba_bytes: usize) -> Result<usize, String> {
    let pixels = width
        .checked_mul(height)
        .filter(|&pixels| {
            width != 0
                && height != 0
                && width <= MAX_ATLAS_SIDE
                && height <= MAX_ATLAS_SIDE
                && pixels <= MAX_ATLAS_PIXELS
        })
        .ok_or("Palette atlas exceeds the existing bounded RGBA atlas capacity.")?;
    if pixels.checked_mul(4) != Some(rgba_bytes) {
        return Err("Palette atlas RGBA dimensions and byte count differ.".to_owned());
    }
    Ok(pixels)
}
