//! Family mask construction from the common bounded archive read. The shared
//! resource owner supplies its recovered416460 ring builder; this child owns
//! the4403e0 crop and shifted-copy rules, without a second terrain plane.

use crate::StringErr;
use crate::hotseat_match::resources::MatchFootprint;
use w2_formats::image::{ImageDepth, ImageRecord};
use w2_sim::terrain::MaskLayout;
use w2_sim::terrain_tools::DigMask;

mod girder_bank;
pub(in crate::hotseat_match) use girder_bank::{PreparedGirderBank, PreparedGirderImage};

#[derive(Clone, Debug)]
pub(in crate::hotseat_match) struct PreparedToolMasks {
    primary: [MatchFootprint; 7],
    rings: [MatchFootprint; 7],
}

impl PreparedToolMasks {
    ///The archive reader retains byte/allocation bounds. Only the seven small
    ///footprints are allocated here; no full copied or recoloured atlas exists.
    pub fn prepare(
        bytes: &[u8],
        holder_ring: fn(&MatchFootprint) -> Result<MatchFootprint, String>,
    ) -> Result<Self, String> {
        let atlas = ImageRecord::parse(bytes).string_err()?;
        if atlas.depth != ImageDepth::Indexed8 || atlas.width < 352 || atlas.height < 64 {
            return Err("Masks.IMG does not contain the terrain-tool footprints.".to_owned());
        }
        let mut primary = Vec::with_capacity(DigMask::ALL.len());
        let mut rings = Vec::with_capacity(DigMask::ALL.len());
        for mask in DigMask::ALL {
            let crop = mask.atlas_crop();
            let origin = mask.atlas_origin();
            let layout = MaskLayout::aligned(crop[2] - crop[0], crop[3] - crop[1]).string_err()?;
            let mut rows = vec![0; layout.storage_bytes()];
            for y in 0..usize::from(layout.height()) {
                for x in 0..usize::from(layout.width()) {
                    let [raw_x, raw_y] = DigMask::raw_atlas_pixel(
                        i32::from(crop[0]) + x as i32,
                        i32::from(crop[1]) + y as i32,
                    );
                    if atlas.rows[raw_y as usize * atlas.row_bytes + raw_x as usize] != 0 {
                        rows[y * layout.stride() + (x >> 3)] |= 1 << (x & 7);
                    }
                }
            }
            let footprint = MatchFootprint {
                layout,
                rows,
                offset: (
                    i32::from(crop[0]) - origin[0],
                    i32::from(crop[1]) - origin[1],
                ),
            };
            rings.push(holder_ring(&footprint)?);
            primary.push(footprint);
        }
        Ok(Self {
            primary: primary
                .try_into()
                .map_err(|_| "Terrain-tool mask count changed.")?,
            rings: rings
                .try_into()
                .map_err(|_| "Terrain-tool ring count changed.")?,
        })
    }

    pub fn primary(&self, mask: DigMask) -> &MatchFootprint {
        &self.primary[index(mask)]
    }

    pub fn ring(&self, mask: DigMask) -> &MatchFootprint {
        &self.rings[index(mask)]
    }
}

const fn index(mask: DigMask) -> usize {
    match mask {
        DigMask::Drill => 0,
        DigMask::TorchLeftUp => 1,
        DigMask::TorchLeftFlat => 2,
        DigMask::TorchLeftDown => 3,
        DigMask::TorchRightUp => 4,
        DigMask::TorchRightFlat => 5,
        DigMask::TorchRightDown => 6,
    }
}
