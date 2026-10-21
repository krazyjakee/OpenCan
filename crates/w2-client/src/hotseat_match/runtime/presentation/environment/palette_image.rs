//! An exact palette recipient; group identity is part of its colour key.
use super::{PaletteGroup, PalettePixelView, PaletteTransform};
use std::{collections::BTreeMap, sync::Arc};
use w2_ui::{Color32, IndexedImage, IndexedPixels};

#[derive(Clone)]
pub(in crate::hotseat_match) struct PaletteImage {
    pixels: Arc<IndexedPixels>,
    colours: Arc<Vec<(PaletteGroup, [u8; 4])>>,
}
impl PaletteImage {
    /// Optional scene-art failure uses the already admitted source colours.
    /// It has no registered fade/gain owner, so the ordinary fallback is fixed.
    pub(in crate::hotseat_match) fn fixed(size: [usize; 2], rgba: &[u8]) -> Result<Self, String> {
        if rgba.len() > 32 * 1024 * 1024 {
            return Err("Palette image exceeds its checked pixel extent.".into());
        }
        let groups = vec![PaletteGroup::Fixed; rgba.len() / 4];
        Self::new(
            size,
            PalettePixelView {
                base_rgba: rgba,
                groups: &groups,
            },
        )
    }
    pub(in crate::hotseat_match) fn new(
        size: [usize; 2],
        view: PalettePixelView<'_>,
    ) -> Result<Self, String> {
        if view.base_rgba.len() > 32 * 1024 * 1024
            || view.groups.len().checked_mul(4) != Some(view.base_rgba.len())
        {
            return Err("Palette image exceeds its checked pixel extent.".into());
        }
        let mut colours = Vec::new();
        let mut slots = BTreeMap::new();
        let mut indices = Vec::with_capacity(view.groups.len());
        for (rgba, &group) in view.base_rgba.as_chunks::<4>().0.iter().zip(view.groups) {
            if !matches!(rgba[3], 0 | 255) {
                return Err("Palette image requires retained binary source alpha.".into());
            }
            let key = (group as u8, *rgba);
            let index = match slots.get(&key) {
                Some(&index) => index,
                None => {
                    if colours.len() >= 4096 {
                        return Err("Palette image exceeds its4096-colour bound.".into());
                    }
                    let index = colours.len() as u16;
                    colours.push((group, *rgba));
                    slots.insert(key, index);
                    index
                }
            };
            indices.push(index);
        }
        Ok(Self {
            pixels: IndexedPixels::from_u16(size, &indices)?,
            colours: Arc::new(colours),
        })
    }
    pub(in crate::hotseat_match) fn indexed(
        pixels: Arc<IndexedPixels>,
        colours: Vec<(PaletteGroup, [u8; 4])>,
    ) -> Self {
        Self {
            pixels,
            colours: Arc::new(colours),
        }
    }
    pub(in crate::hotseat_match) fn image(
        &self,
        palette: PaletteTransform,
    ) -> Result<IndexedImage, String> {
        IndexedImage::new(
            self.pixels.clone(),
            self.colours
                .iter()
                .map(|&(group, rgba)| {
                    let [r, g, b] = palette.colour(group, [rgba[0], rgba[1], rgba[2]]);
                    Color32::from_rgba_unmultiplied(r, g, b, rgba[3])
                })
                .collect(),
        )
    }
}
