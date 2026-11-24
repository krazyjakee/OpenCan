//! Terrain, fire, melee, and cluster mask builders and queries.

use w2_assets::AssetSource;
use w2_formats::image::{ImageDepth, ImageRecord};

use super::{MatchFootprint, MatchResourceSelection, PreparedMatchResources, cluster_terrain};
use crate::StringErr;
use crate::source::SHELL_READ_BYTES;

impl PreparedMatchResources {
    fn read_sprite_archive(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<std::sync::Arc<w2_formats::archive::OwnedDirectory>, String> {
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        self.preparation_archives.parse(&gfx)
    }

    fn prepare_masks_from_atlas<const N: usize>(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        specs: [([u16; 4], [i32; 2]); N],
    ) -> Result<([MatchFootprint; N], [MatchFootprint; N]), String> {
        let checked = self.read_sprite_archive(source, selection)?;
        let directory = checked.view();
        let data = masks_img(&directory)?;
        let mut primary = Vec::with_capacity(N);
        let mut rings = Vec::with_capacity(N);
        for (crop, origin) in specs {
            primary.push(footprint(data, crop, origin)?);
        }
        for mask in &primary {
            rings.push(holder_ring(mask)?);
        }
        let primary: [MatchFootprint; N] = primary
            .try_into()
            .unwrap_or_else(|_| unreachable!("exact mask count"));
        let rings: [MatchFootprint; N] = rings
            .try_into()
            .unwrap_or_else(|_| unreachable!("exact ring count"));
        Ok((primary, rings))
    }

    pub(in crate::hotseat_match) fn prepare_terrain_tools(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        digging: bool,
        girder: bool,
    ) -> Result<(), String> {
        let checked = self.read_sprite_archive(source, selection)?;
        let directory = checked.view();
        let masks = if digging {
            Some(
                super::super::engine::terrain_tools::PreparedToolMasks::prepare(
                    masks_img(&directory)?,
                    holder_ring,
                )?,
            )
        } else {
            None
        };
        let mut palette = self.terrain_palette.clone();
        let bank = if girder {
            let mut bank =
                super::super::engine::terrain_tools::PreparedGirderBank::prepare(&directory)?;
            bank.bind_palette(
                palette
                    .as_mut()
                    .ok_or("Girder requires the prepared terrain palette.")?,
            )?;
            Some(bank)
        } else {
            None
        };
        if girder {
            let surface = self
                .cluster_terrain
                .as_mut()
                .ok_or("Girder requires the indexed terrain plane.")?;
            for &slot in palette
                .as_ref()
                .expect("checked Girder palette")
                .used_slots()
            {
                let rgb = palette
                    .as_ref()
                    .unwrap()
                    .slot_rgb(slot)
                    .expect("registered colour");
                surface.colors[usize::from(slot)] = rgb.map(|value| value as u8);
            }
        }
        self.terrain_palette = palette;
        self.tool_masks = masks;
        self.girder_bank = bank;
        Ok(())
    }

    pub(in crate::hotseat_match) fn tool_mask(
        &self,
        kind: w2_sim::terrain_tools::DigMask,
    ) -> Result<&MatchFootprint, String> {
        self.tool_masks
            .as_ref()
            .map(|masks| masks.primary(kind))
            .ok_or_else(|| "The selected digging footprint is unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn tool_ring(
        &self,
        kind: w2_sim::terrain_tools::DigMask,
    ) -> Result<&MatchFootprint, String> {
        self.tool_masks
            .as_ref()
            .map(|masks| masks.ring(kind))
            .ok_or_else(|| "The selected digging ring is unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn girder_image(
        &self,
        variant: w2_sim::terrain_tools::GirderVariant,
    ) -> Result<&super::super::engine::terrain_tools::PreparedGirderImage, String> {
        self.girder_bank
            .as_ref()
            .ok_or("The Girder resource bank is unavailable.")?
            .image(variant)
    }

    pub(in crate::hotseat_match) fn projectile_footprint(
        &self,
        selector: u32,
    ) -> Result<&MatchFootprint, String> {
        match selector {
            3 => Ok(&self.projectile),
            4 | 6 => self
                .world_footprints
                .as_ref()
                .map(|holders| {
                    holders.get(if selector == 4 {
                        super::super::engine::world_objects::WorldFootprint::Crate
                    } else {
                        super::super::engine::world_objects::WorldFootprint::OilDrum
                    })
                })
                .ok_or_else(|| "The checked world-object footprint is unavailable.".into()),
            5 => self
                .strike_footprint5
                .as_ref()
                .ok_or_else(|| "The checked selector5 footprint is unavailable.".into()),
            _ => Err(format!(
                "The projectile footprint selector {selector} is unsupported."
            )),
        }
    }

    pub(in crate::hotseat_match) fn prepare_fire_masks(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        if self.fire_masks.is_some() && self.fire_rings.is_some() {
            return Ok(());
        }
        use w2_sim::fire_hazards::FireMaskTier;
        let (prepared, rings) = self.prepare_masks_from_atlas(
            source,
            selection,
            [
                FireMaskTier::Strong,
                FireMaskTier::Medium,
                FireMaskTier::Weak,
                FireMaskTier::Faint,
            ]
            .map(|tier| (tier.atlas_crop(), tier.atlas_origin())),
        )?;
        self.fire_rings = Some(rings);
        self.fire_masks = Some(prepared);
        Ok(())
    }

    pub(in crate::hotseat_match) fn fire_mask(
        &self,
        tier: w2_sim::fire_hazards::FireMaskTier,
    ) -> Result<&MatchFootprint, String> {
        self.fire_masks
            .as_ref()
            .map(|masks| &masks[fire_tier_index(tier)])
            .ok_or_else(|| "The selected fire terrain mask is unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn fire_ring(
        &self,
        tier: w2_sim::fire_hazards::FireMaskTier,
    ) -> Result<&MatchFootprint, String> {
        self.fire_rings
            .as_ref()
            .map(|masks| &masks[fire_tier_index(tier)])
            .ok_or_else(|| "The selected fire terrain ring is unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn melee_ring(
        &self,
        kind: super::super::engine::melee::MeleeMask,
    ) -> Result<&MatchFootprint, String> {
        self.melee_rings
            .as_ref()
            .map(|masks| &masks[melee_mask_index(kind)])
            .ok_or_else(|| "The selected melee terrain ring is unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn prepare_melee_masks(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        use super::super::engine::melee::MeleeMask;
        let (prepared, rings) = self.prepare_masks_from_atlas(
            source,
            selection,
            MeleeMask::ALL.map(|kind| (kind.atlas_crop(), kind.atlas_origin())),
        )?;
        self.melee_rings = Some(rings);
        self.melee_masks = Some(prepared);
        Ok(())
    }

    pub(in crate::hotseat_match) fn melee_mask(
        &self,
        kind: super::super::engine::melee::MeleeMask,
    ) -> Result<&MatchFootprint, String> {
        self.melee_masks
            .as_ref()
            .map(|masks| &masks[melee_mask_index(kind)])
            .ok_or_else(|| "The selected melee terrain masks are unavailable.".to_owned())
    }

    pub(in crate::hotseat_match) fn prepare_cluster_terrain(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        retained: Option<&[u8]>,
    ) -> Result<(), String> {
        if self.cluster_terrain.is_some() {
            return Ok(());
        }
        if let Some(prepared) = self.prepared_cluster.take() {
            let (terrain, palette) = prepared?;
            self.cluster_terrain = Some(terrain);
            self.terrain_palette = Some(palette);
            return Ok(());
        }
        let loaded;
        let bytes = match retained {
            Some(bytes) => bytes,
            None => {
                loaded = source.read(&selection.landscape_path).string_err()?;
                if loaded.bytes.len() > SHELL_READ_BYTES {
                    return Err(
                        "Cluster landscape exceeds the supported resource byte limit.".to_owned(),
                    );
                }
                &loaded.bytes
            }
        };
        let (prepared, palette) = cluster_terrain::ClusterTerrain::prepare(source, bytes)?;
        self.cluster_terrain = Some(prepared);
        self.terrain_palette = Some(palette);
        Ok(())
    }
}

fn masks_img<'a>(directory: &w2_formats::archive::Directory<'a>) -> Result<&'a [u8], String> {
    directory
        .get(r"data\img\masks.img")
        .map(|entry| entry.data)
        .ok_or_else(|| "The sprite archive is missing Masks.IMG.".to_owned())
}

fn fire_tier_index(tier: w2_sim::fire_hazards::FireMaskTier) -> usize {
    use w2_sim::fire_hazards::FireMaskTier;
    match tier {
        FireMaskTier::Strong => 0,
        FireMaskTier::Medium => 1,
        FireMaskTier::Weak => 2,
        FireMaskTier::Faint => 3,
    }
}

fn melee_mask_index(kind: super::super::engine::melee::MeleeMask) -> usize {
    use super::super::engine::melee::MeleeMask;
    match kind {
        MeleeMask::PunchUp => 0,
        MeleeMask::KamikazeCardinal => 1,
        MeleeMask::KamikazeDiagonal => 2,
    }
}

pub(in crate::hotseat_match) fn footprint(
    bytes: &[u8],
    crop: [u16; 4],
    origin: [i32; 2],
) -> Result<MatchFootprint, String> {
    let atlas = ImageRecord::parse(bytes).string_err()?;
    if atlas.depth != ImageDepth::Indexed8 || atlas.width < crop[2] || atlas.height < crop[3] {
        return Err("Masks.IMG does not contain the supported match footprints.".to_owned());
    }
    let mut image = MatchFootprint::zeroed(crop[2] - crop[0], crop[3] - crop[1])?;
    let layout = image.layout;
    for y in 0..usize::from(layout.height()) {
        for x in 0..usize::from(layout.width()) {
            if atlas.rows[(usize::from(crop[1]) + y) * atlas.row_bytes + usize::from(crop[0]) + x]
                != 0
            {
                image.rows[y * layout.stride() + (x >> 3)] |= 1 << (x & 7);
            }
        }
    }
    image.offset = (
        i32::from(crop[0]) - origin[0],
        i32::from(crop[1]) - origin[1],
    );
    Ok(image)
}

///416460 copies the crop inside a five-pixel border, then writes an11×11
///square centred at each set primary pixel into holder+4. Tight primary rows
///are equivalent at their retained anchor; the ring preserves the full halo.
fn holder_ring(primary: &MatchFootprint) -> Result<MatchFootprint, String> {
    let source = primary.mask();
    let width = source
        .layout()
        .width()
        .checked_add(10)
        .ok_or("Terrain holder width overflow.")?;
    let height = source
        .layout()
        .height()
        .checked_add(10)
        .ok_or("Terrain holder height overflow.")?;
    let mut image = MatchFootprint::zeroed(width, height)?;
    let mut ring = w2_sim::terrain::MonoMaskMut::new(image.layout, &mut image.rows).string_err()?;
    for y in 0..i32::from(source.layout().height()) {
        for x in 0..i32::from(source.layout().width()) {
            if source.get(x, y) == 0 {
                continue;
            }
            for dy in 0..=10 {
                for dx in 0..=10 {
                    ring.set(x + dx, y + dy, 1);
                }
            }
        }
    }
    image.offset = (
        primary.offset.0.wrapping_sub(5),
        primary.offset.1.wrapping_sub(5),
    );
    Ok(image)
}
