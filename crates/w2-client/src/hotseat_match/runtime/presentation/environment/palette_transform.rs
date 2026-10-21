//! Exact45a280 channel updates in4464e0 order. Palette groups and alpha
//! belong to the checked indexed recipient, never to an RGB/filename guess.

use super::palette_pixels::{PaletteGroup, PalettePixelView};
use w2_sim::fixed_word::fixed_mul;

const ONE: i32 = 0x10000;
const MAX_RGBA_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PaletteTransform {
    fade: i32,
    gain: i32,
}

impl PaletteTransform {
    pub(in crate::hotseat_match) fn new(fade: i32, gain: i32) -> Self {
        Self {
            fade: fade.clamp(0, ONE),
            gain: gain.clamp(0, ONE),
        }
    }

    pub(in crate::hotseat_match) const fn identity() -> Self {
        Self { fade: 0, gain: 0 }
    }

    pub(in crate::hotseat_match) const fn is_identity(self) -> bool {
        self.fade == 0 && self.gain == 0
    }

    pub(in crate::hotseat_match) const fn words(self) -> [i32; 2] {
        [self.fade, self.gain]
    }

    pub(in crate::hotseat_match) fn colour(self, group: PaletteGroup, rgb: [u8; 3]) -> [u8; 3] {
        if group == PaletteGroup::Fixed {
            return rgb;
        }
        rgb.map(|value| {
            let current = if group == PaletteGroup::Two {
                channel(u16::from(value), 255, self.gain)
            } else {
                u16::from(value)
            };
            channel(current, 0, self.fade) as u8
        })
    }

    pub(in crate::hotseat_match) fn rgba(
        self,
        view: PalettePixelView<'_>,
    ) -> Result<Vec<u8>, String> {
        if view.base_rgba.len() > MAX_RGBA_BYTES
            || view.groups.len().checked_mul(4) != Some(view.base_rgba.len())
        {
            return Err("Palette transform exceeds its checked RGBA pixel extent.".to_owned());
        }
        if view
            .base_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| !matches!(pixel[3], 0 | 255))
        {
            return Err("Palette transform requires the retained binary source alpha.".to_owned());
        }
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(view.base_rgba.len())
            .map_err(|_| "Could not reserve the bounded transformed palette pixels.".to_owned())?;
        for (pixel, &group) in view.base_rgba.as_chunks::<4>().0.iter().zip(view.groups) {
            let [r, g, b] = self.colour(group, [pixel[0], pixel[1], pixel[2]]);
            rgba.extend_from_slice(&[r, g, b, pixel[3]]);
        }
        Ok(rgba)
    }
}

fn channel(current: u16, endpoint: u16, factor: i32) -> u16 {
    //MOVSX WORD for BOTH operands, signed clamped factor,4023fc flooring,
    //then ADD WORD. Do not replace the two ordered passes with one blend.
    let difference = i32::from(endpoint as i16).wrapping_sub(i32::from(current as i16));
    current.wrapping_add(fixed_mul(difference, factor.clamp(0, ONE)) as u16)
}

/// Per-recipient cache. Preparation borrows the immutable decoded pixels;
/// installation follows the scene-wide successful preflight.
#[derive(Default)]
pub(super) struct PaletteCache {
    palette: PaletteTransform,
    recipient: Option<super::palette_image::PaletteImage>,
    source: Option<(usize, usize, usize)>,
    image: Option<w2_ui::IndexedImage>,
    #[cfg(test)]
    readback: std::sync::OnceLock<Vec<u8>>,
}

pub(super) struct PaletteUpdate {
    palette: PaletteTransform,
    recipient: Option<super::palette_image::PaletteImage>,
    source: Option<(usize, usize, usize)>,
    image: Option<w2_ui::IndexedImage>,
}

impl PaletteCache {
    pub(super) fn prepared(
        size: [usize; 2],
        mask: Option<&super::palette_pixels::PalettePixels>,
        base: &[u8],
    ) -> Result<Self, String> {
        let Some(mask) = mask else {
            return Ok(Self::default());
        };
        Ok(Self {
            recipient: Some(super::palette_image::PaletteImage::new(
                size,
                mask.view(base)?,
            )?),
            source: Some((base.as_ptr() as usize, mask.cache_identity(), base.len())),
            ..Self::default()
        })
    }

    pub(super) fn image(&self, size: [usize; 2], base: &[u8]) -> w2_ui::ImageData {
        self.image
            .clone()
            .map(w2_ui::ImageData::from)
            .unwrap_or_else(|| w2_ui::ColorImage::from_rgba_unmultiplied(size, base).into())
    }

    pub(super) fn stage_sized(
        &self,
        palette: PaletteTransform,
        mask: Option<&super::palette_pixels::PalettePixels>,
        base: &[u8],
        size: [usize; 2],
    ) -> Result<Option<PaletteUpdate>, String> {
        let Some(mask) = mask else {
            if !palette.is_identity() {
                return Err(
                    "Selected scene pixels have no registered device palette groups.".into(),
                );
            }
            if self.palette == palette {
                return Ok(None);
            }
            return Ok(Some(PaletteUpdate {
                palette,
                recipient: None,
                source: None,
                image: None,
            }));
        };
        if self.palette == palette {
            return Ok(None);
        }
        let source = (base.as_ptr() as usize, mask.cache_identity(), base.len());
        let recipient = if self.source == Some(source) {
            self.recipient
                .clone()
                .ok_or("Missing checked palette recipient.")?
        } else {
            super::palette_image::PaletteImage::new(size, mask.view(base)?)?
        };
        let image = recipient.image(palette)?;
        Ok(Some(PaletteUpdate {
            palette,
            recipient: Some(recipient),
            source: Some(source),
            image: Some(image),
        }))
    }
    pub(super) fn install(
        &mut self,
        update: PaletteUpdate,
        base: &[u8],
        size: [usize; 2],
        texture: &mut Option<w2_ui::TextureHandle>,
    ) {
        self.palette = update.palette;
        self.recipient = update.recipient;
        self.source = update.source;
        self.image = update.image;
        #[cfg(test)]
        {
            self.readback = std::sync::OnceLock::new();
        }
        if let Some(texture) = texture {
            texture.set(self.image(size, base), w2_ui::TextureOptions::NEAREST);
        }
    }
}
