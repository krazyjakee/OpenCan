//! Device-slot group identity retained beside the original decoded RGBA.
//!
//! The three allocator ranges are disjoint even when their RGBs coincide.
//! A resource's registration group cannot classify its unremapped row tails.
//! Alpha belongs to the checked pixel recipient, independently of slot zero.

use crate::sprite_preview::SpritePreview;
use w2_formats::palette::CompactIndexRemap;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum PaletteGroup {
    Fixed,
    One,
    Two,
    Three,
}

impl PaletteGroup {
    pub(super) fn from_device_slot(slot: u8) -> Self {
        match slot {
            1..=105 => Self::One,
            106..=137 => Self::Two,
            138..=249 => Self::Three,
            //Reserved0 and slots outside the three allocated ranges acquire
            //no group transform here. This assigns neither RGB nor opacity.
            0 | 250..=255 => Self::Fixed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PalettePixels {
    groups: Vec<PaletteGroup>,
}

///The normal owner keeps the base pixels; texture recolouring borrows them.
///No second RGBA allocation or RGB-to-group lookup is needed.
#[derive(Clone, Copy, Debug)]
pub(in crate::hotseat_match) struct PalettePixelView<'a> {
    pub base_rgba: &'a [u8],
    pub groups: &'a [PaletteGroup],
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PaletteSprite {
    pub preview: SpritePreview,
    pub groups: PalettePixels,
}

impl PalettePixels {
    ///Ordinary frames already contain final device indices after every eager
    ///overlap visit. Classify these exact bytes, including positive raw tails.
    pub(in crate::hotseat_match) fn from_device_indices(
        indices: &[u8],
        base_rgba: &[u8],
        max_groups: usize,
    ) -> Result<Self, String> {
        Self::validate_pixels(indices.len(), base_rgba, max_groups)?;
        Ok(Self {
            groups: indices
                .iter()
                .copied()
                .map(PaletteGroup::from_device_slot)
                .collect(),
        })
    }

    ///Plain SPR rows map only their complete DWORD prefix. IMG gradient rows
    ///have width64, so this same explicit mapping covers every expanded byte.
    ///The supplied remap is the actual completed registration of that source;
    ///tail bytes are already device slots and never pass through it again.
    pub(in crate::hotseat_match) fn from_compact_rows(
        rows: &[u8],
        width: usize,
        remap: CompactIndexRemap<'_>,
        base_rgba: &[u8],
        max_groups: usize,
    ) -> Result<Self, String> {
        if width == 0 || !rows.len().is_multiple_of(width) {
            return Err("Palette group rows require a nonzero exact row width.".to_owned());
        }
        Self::validate_pixels(rows.len(), base_rgba, max_groups)?;
        let mapped_width = width / 4 * 4;
        //Validate before allocating. A failed compact index cannot return a
        //partial sidecar or change the borrowed rows/base pixels.
        for row in rows.chunks_exact(width) {
            for &index in &row[..mapped_width] {
                remap
                    .mapped_index(index)
                    .ok_or("A palette group pixel has no checked compact mapping.")?;
            }
        }
        let mut groups = Vec::with_capacity(rows.len());
        for row in rows.chunks_exact(width) {
            for (column, &index) in row.iter().enumerate() {
                let slot = if column < mapped_width {
                    remap
                        .mapped_index(index)
                        .ok_or("A palette group pixel has no checked compact mapping.")?
                } else {
                    index
                };
                groups.push(PaletteGroup::from_device_slot(slot));
            }
        }
        Ok(Self { groups })
    }

    pub(super) fn cache_identity(&self) -> usize {
        self.groups.as_ptr() as usize
    }

    pub(in crate::hotseat_match) fn view<'a>(
        &'a self,
        base_rgba: &'a [u8],
    ) -> Result<PalettePixelView<'a>, String> {
        Self::validate_pixels(self.groups.len(), base_rgba, self.groups.len())?;
        Ok(PalettePixelView {
            base_rgba,
            groups: &self.groups,
        })
    }

    fn validate_pixels(pixels: usize, base_rgba: &[u8], max_groups: usize) -> Result<(), String> {
        if pixels > max_groups {
            return Err("Palette group pixels exceed the bounded sidecar cache.".to_owned());
        }
        let bytes = pixels
            .checked_mul(4)
            .ok_or("Palette group RGBA length overflow.")?;
        if bytes != base_rgba.len() {
            return Err("Palette group and base RGBA pixel counts differ.".to_owned());
        }
        if base_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| !matches!(pixel[3], 0 | 255))
        {
            return Err("Indexed palette pixels require the original binary alpha.".to_owned());
        }
        Ok(())
    }
}
