//! Landgen's recovered allocator/IMG registration matches the existing checked
//! palette primitives. Keep one job-local owner and exact image load order.
use crate::StringErr;
use w2_formats::{
    image::{ImageDepth, ImageRecord},
    palette::CompactIndexRemap,
    palette_registry::PaletteRegistry,
};

pub(super) const INDEX_END: &str = "!";
pub(super) struct LandgenPalette {
    registry: PaletteRegistry,
}
impl LandgenPalette {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            registry: PaletteRegistry::new(1, 255).string_err()?,
        })
    }
    pub fn decode(&mut self, image: &ImageRecord<'_>) -> Result<Vec<u8>, String> {
        if image.depth != ImageDepth::Indexed8 {
            return Err("Terrain themes require indexed IMG resources.".to_owned());
        }
        let Some(palette) = image.palette.as_ref() else {
            // 402020 skips registration/remapping when the palette flag is
            // absent. Such pixels are already global slots; undefined colors
            // remain outside the checked profile rather than becoming black.
            if image
                .rows
                .iter()
                .any(|index| *index != 0 && self.registry.slot_rgb(*index).is_none())
            {
                return Err(
                    "Terrain image refers to a color unavailable in the current theme palette."
                        .to_owned(),
                );
            }
            return Ok(image.rows.to_vec());
        };
        let mut mappings = Vec::with_capacity(palette.rgb_triplets.len() / 3);
        for rgb in palette.rgb_triplets.as_chunks::<3>().0 {
            // 402020 zero-extends each stored channel; no 6-bit scaling.
            let slot = self
                .registry
                .register([u16::from(rgb[0]), u16::from(rgb[1]), u16::from(rgb[2])])
                .ok_or("Terrain theme exceeds 255 distinct colors.")?;
            mappings.push(slot);
        }
        let mut pixels = image.rows.to_vec();
        CompactIndexRemap::new(&mappings)
            .string_err()?
            .remap_in_place(&mut pixels)
            .string_err()?;
        Ok(pixels)
    }
    pub fn colors(&self) -> Result<[[u8; 3]; 256], String> {
        let mut colors = [[0; 3]; 256];
        for &slot in self.registry.used_slots() {
            let rgb = self
                .registry
                .slot_rgb(slot)
                .ok_or("Registered terrain color is unavailable.")?;
            colors[usize::from(slot)] = [
                u8::try_from(rgb[0]).map_err(|_| "Terrain red channel exceeds its stored byte.")?,
                u8::try_from(rgb[1])
                    .map_err(|_| "Terrain green channel exceeds its stored byte.")?,
                u8::try_from(rgb[2])
                    .map_err(|_| "Terrain blue channel exceeds its stored byte.")?,
            ];
        }
        Ok(colors)
    }
}
