//! Terrain variation and patched drawing actions over the retained editor.
//! Seed derivation is a frontend contract; it must never borrow match RNG or
//! treat the five independent start.dat records as a generated variation family.

use super::{TerrainEditor, TerrainSettings};

impl TerrainSettings {
    ///448689 changes the retained type only. Random preference consumes one
    ///CRT draw; seeds, roughness, amount and custom pixels remain untouched.
    pub fn with_generation_preference(
        &self,
        preference: u8,
        random: &mut w2_content::FrontendRandom,
    ) -> Self {
        let mut next = self.clone();
        next.kind = if preference == 0 {
            if random.next_u15() & 1 == 0 {
                w2_terrain::TerrainKind::Cavern
            } else {
                w2_terrain::TerrainKind::Open
            }
        } else if preference == 2 {
            w2_terrain::TerrainKind::Cavern
        } else {
            w2_terrain::TerrainKind::Open
        };
        next
    }

    /// Serialized +18 preference: zero chooses kind from a fifth frontend
    /// draw, two forces Cavern, and other nonzero values use the original
    /// non-Cavern shape boundary. Raw preference storage stays with the card.
    pub fn regenerated_with_preference(
        &self,
        factor: u32,
        preference: u8,
        random: &mut w2_content::FrontendRandom,
    ) -> Self {
        let mut next = self.clone();
        let shape = u32::from(random.next_u15()).wrapping_mul(factor);
        next.decoration_seed = u32::from(random.next_u15());
        next.roughness = [
            (u32::from(random.next_u15()).wrapping_mul(factor) % 100) as u8,
            (u32::from(random.next_u15()).wrapping_mul(factor) % 100) as u8,
        ];
        next.kind = if preference == 0 {
            if random.next_u15() & 1 == 0 {
                w2_terrain::TerrainKind::Cavern
            } else {
                w2_terrain::TerrainKind::Open
            }
        } else if preference == 2 {
            w2_terrain::TerrainKind::Cavern
        } else {
            w2_terrain::TerrainKind::Open
        };
        next.shape_seed = w2_terrain::Request::shape_code(shape, next.kind);
        next
    }
}

impl TerrainEditor {
    /// Complement the editable source plane, retaining the previous complete
    /// landscape until the existing Grafitti job regenerates texture, collision
    /// and placements. Import owns the history/custom-drawing transaction.
    pub fn invert_drawing(&mut self) -> Result<(), String> {
        let mut drawing = self
            .document()
            .ok_or("Choose terrain before inverting.")?
            .drawing_image();
        for byte in &mut drawing.rows {
            *byte = !*byte;
        }
        self.import_drawing(&drawing)
    }
}
