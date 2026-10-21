//! The five-card frontend chooser's flat two-colour mono projection.
//! This presentation never changes generator output, collision bits or drawings.
use super::{MonoImage, ResourcePreview, encode_mono_img};
use crate::StringErr;

const SKY: [u8; 4] = [0, 160, 255, 255];
const SOIL: [u8; 4] = [102, 60, 0, 255];

/// Presentation revision followed by the exact sky/soil RGBA palette. Bind
/// these bytes only into derived chooser identities, never generator/schema IDs.
pub(crate) const CHOOSER_PRESENTATION: [u8; 12] = [
    1, 0, 0, 0, SKY[0], SKY[1], SKY[2], SKY[3], SOIL[0], SOIL[1], SOIL[2], SOIL[3],
];

/// Reuse the checked IMG encoder and bounded resource metadata, then project
/// retained LSB-first rows: one is soil, zero is sky. Padding bits are invisible.
pub(crate) fn prepare_chooser_preview(
    mono: &MonoImage,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<ResourcePreview, String> {
    checkpoint()?;
    if mono.width > crate::preview::MAX_PREVIEW_DIMENSION
        || mono.height > crate::preview::MAX_PREVIEW_DIMENSION
        || usize::from(mono.width) * usize::from(mono.height) > crate::preview::MAX_PREVIEW_PIXELS
    {
        return Err("Terrain chooser image exceeds the bounded preview dimensions.".to_owned());
    }
    let encoded = encode_mono_img(mono)?;
    checkpoint()?;
    let mut preview = crate::preview::decode_preview(&encoded, None, 0).string_err()?;
    checkpoint()?;
    let image = preview
        .image
        .as_mut()
        .ok_or("Terrain chooser requires a checked mono image.")?;
    let width = usize::from(mono.width);
    let stride = width.div_ceil(8);
    for (row, rgba) in mono
        .rows
        .chunks_exact(stride)
        .zip(image.rgba.chunks_exact_mut(width * 4))
    {
        checkpoint()?;
        for (x, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *pixel = if row[x / 8] & (1 << (x & 7)) != 0 {
                SOIL
            } else {
                SKY
            };
        }
    }
    let description = format!(
        "Terrain chooser: {} × {}; flat sky #00a0ff and soil #663c00, retained LSB-first mono rows.",
        mono.width, mono.height
    );
    image.label = description.clone();
    preview.summary = description;
    checkpoint()?;
    Ok(preview)
}
