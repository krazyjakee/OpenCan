//! Bounded original-data preparation consumed by the ordinary match factory.

use sha2::{Digest, Sha256};
use w2_assets::AssetSource;
use w2_formats::archive::Directory;
use w2_formats::sprite::{SpriteEnvelope, SpriteProfile};
use w2_formats::sprite_layout::SpriteLayout;
use w2_sim::terrain::{MaskLayout, MonoMask};
use w2_sim::worm_movement::{MovementResourceRecord, MovementResources};

use crate::StringErr;
use crate::match_scene::{SceneAnchor, WorldScene};
use crate::resource_identity::{DECODER_REVISION, SceneResourceIdentity};
use crate::source::SHELL_READ_BYTES;
use crate::terrain_source::{OwnedTerrain, TerrainSource};

pub(in crate::hotseat_match) mod archives;
mod bindings;
mod capabilities;
mod cluster_terrain;
pub(in crate::hotseat_match) mod common_scene;
mod masks;
mod poses;
pub(in crate::hotseat_match) mod root_captions;
mod sprite_tables;
mod team_fonts;
pub(super) use bindings::animal_static_resource;
pub(super) use bindings::placed_static_resource;
pub(super) use bindings::{
    cluster_sprite_bindings, mobility_sprite_bindings, ninja_rope_sprite_bindings,
    placed_sprite_bindings, placed_water_sprite_bindings, sprite_profile, sprite_profile_for_bytes,
};
pub(super) use cluster_terrain::ClusterTerrain;
pub(in crate::hotseat_match) use masks::footprint;
pub(super) use sprite_tables::{
    ACTION_SPRITES, ANIMAL_SPRITES, ANIMAL_WATER_SPRITES, CLUSTER_SPRITES, FIDGET_SPRITES,
    HOMING_SPRITES, MELEE_SPRITES, MOBILITY_SPRITES, MOVEMENT_SPRITES, PETROL_SPRITES,
    PLACED_WATER_SPRITES, ROPE_AIM_SPRITES, TERRAIN_TOOL_SPRITES, WORLD_PRESENTATION_SPRITES,
};
pub(in crate::hotseat_match::resources) use sprite_tables::{
    ADDITIONAL_WORLD_PRESENTATION_SPRITES, DYNAMITE_GFX_SPRITES, HOLY_GFX_SPRITES, MINE_GFX_SPRITES,
};

/// Retained selections are handed to the factory on every Start and rematch.
/// Preparing a new match never reuses terrain damaged by the preceding match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchResourceSelection {
    pub landscape_path: String,
    pub sprite_archive_path: String,
}

#[derive(Clone, Debug)]
pub struct MatchFootprint {
    pub layout: MaskLayout,
    pub rows: Vec<u8>,
    pub offset: (i32, i32),
}
impl MatchFootprint {
    /// The ordinary holder image profile of43e650: one-bit rows rounded
    /// to complete dwords, a full zero-origin clip, and cleared physical tail
    /// bytes. The crop's world anchor is assigned by its separate caller.
    pub(in crate::hotseat_match) fn zeroed(width: u16, height: u16) -> Result<Self, String> {
        let layout = MaskLayout::aligned(width, height).string_err()?;
        Ok(Self {
            layout,
            rows: vec![0; layout.storage_bytes()],
            offset: (0, 0),
        })
    }

    pub fn mask(&self) -> MonoMask<'_> {
        MonoMask::new(self.layout, &self.rows).expect("checked owned footprint")
    }
}

#[derive(Clone)]
pub struct MatchSprite {
    pub resource: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct PreparedMatchResources {
    pub(in crate::hotseat_match) preparation_archives: archives::Archives,
    theme_archive_paths: Result<crate::terrain_source::TerrainArchivePaths, String>,
    normal_preparation: bool,
    prepared_cluster: Option<
        Result<
            (
                ClusterTerrain,
                w2_formats::palette_registry::PaletteRegistry,
            ),
            String,
        >,
    >,
    pub(in crate::hotseat_match) root_captions: root_captions::CaptionCatalog,
    ///View-only checked recipient bytes or the declared observed English profile.
    ///Unknown language profiles remain unavailable rather than defaulting to Sec.
    pub(in crate::hotseat_match) pre_action_suffix:
        Option<crate::desktop::match_ui::PreparedPreActionSuffix>,
    /// Sole mutable collision authority. Scene storage is a presentation baseline.
    pub terrain: OwnedTerrain,
    pub scene: std::sync::Arc<WorldScene>,
    pub worm: MatchFootprint,
    pub projectile: MatchFootprint,
    pub(super) strike_footprint5: Option<MatchFootprint>,
    pub(super) world_footprints: Option<super::engine::world_objects::WorldFootprints>,
    pub sprites: Vec<MatchSprite>,
    ///41c0c0 uphill/downhill rows of prepared families. Drawn, never
    ///simulated, so they stay out of `sprites` and its replay identity.
    pub(in crate::hotseat_match) slope_sprites: Vec<MatchSprite>,
    pub movement_metadata: MovementResources,
    ///Checked selected-Water provider, independent of generic movement capacity.
    common_drowning_pose: Option<w2_sim::provider_phase::ProviderPhaseEntry>,
    // Only the four selected-Water ordinary bubble registrations vary by source class.
    common_bubble_profiles: [Option<SpriteProfile>; 4],
    pub identity: SceneResourceIdentity,
    // Retain resolution success or failure from the same parsed LND. Default
    // friction needs its selected Level directory; explicit friction need not.
    level_archive_path: Result<Option<w2_assets::AssetPath>, String>,
    pub(super) cluster_terrain: Option<cluster_terrain::ClusterTerrain>,
    ///Retained checked terrain colour context, extended only during Start
    ///when selected Girder IMG palettes are registered by43e2a0 semantics.
    pub(super) terrain_palette: Option<w2_formats::palette_registry::PaletteRegistry>,
    pub(super) melee_masks: Option<[MatchFootprint; 3]>,
    pub(super) melee_rings: Option<[MatchFootprint; 3]>,
    pub(super) fire_masks: Option<[MatchFootprint; 4]>,
    pub(super) fire_rings: Option<[MatchFootprint; 4]>,
    pub(super) tool_masks: Option<super::engine::terrain_tools::PreparedToolMasks>,
    pub(super) girder_bank: Option<super::engine::terrain_tools::PreparedGirderBank>,
    pub(super) team_label_styles: team_fonts::TeamFontStyles,
    pub(crate) match_ui_art: std::sync::Arc<crate::desktop::match_ui::MatchUiArt>,
    ///Selected theme preparation is immutable and precedes normal runtime
    ///construction. Missing/unsupported art retains its explicit diagnostic;
    ///it never substitutes another theme or changes the physical landscape.
    pub(in crate::hotseat_match) environment_scene_art: std::sync::Arc<
        Result<crate::hotseat_match::runtime::presentation::environment::ThemeSceneRecords, String>,
    >,
}

impl PreparedMatchResources {
    pub(in crate::hotseat_match) fn level_archive_path(
        &self,
    ) -> Result<Option<&w2_assets::AssetPath>, String> {
        self.level_archive_path
            .as_ref()
            .map(Option::as_ref)
            .map_err(Clone::clone)
    }
    ///Bound only additional owned allocations for an action replay origin.
    ///The immutable scene/soil baselines are shared; mutable match planes and
    ///sprite bytes are independent. No source is read or decoder rerun here.
    pub(crate) fn action_replay_retained_bytes(&self) -> Result<usize, String> {
        //Conservative fixed allowance for checked configuration, font inks,
        //diagnostics, palette/control records and collection headers.
        let mut bytes = 1024usize * 1024;
        let mut add = |length: usize| -> Result<(), String> {
            bytes = bytes
                .checked_add(length)
                .ok_or("Replay resource size overflow.")?;
            Ok(())
        };
        //The replay origin now retains the initial entries before they move
        //into MatchCore. Count this bounded dynamic allocation explicitly.
        add(
            core::mem::size_of::<Option<super::engine::MatchProjectile>>()
                .checked_mul(super::engine::MAX_MATCH_PROJECTILES)
                .ok_or("Replay world registry size overflow.")?,
        )?;
        add(self.terrain.mask().rows().len())?;
        add(self.worm.rows.len())?;
        add(self.projectile.rows.len())?;
        if let Some(holders) = &self.world_footprints {
            for kind in [
                super::engine::world_objects::WorldFootprint::Crate,
                super::engine::world_objects::WorldFootprint::OilDrum,
            ] {
                add(holders.get(kind).rows.len())?;
            }
        }
        if let Some(mask) = &self.strike_footprint5 {
            add(mask.rows.len())?;
        }
        for sprite in self.sprites.iter().chain(&self.slope_sprites) {
            add(sprite.bytes.len())?;
        }
        for masks in [&self.melee_masks, &self.melee_rings].into_iter().flatten() {
            for mask in masks {
                add(mask.rows.len())?;
            }
        }
        for masks in [&self.fire_masks, &self.fire_rings].into_iter().flatten() {
            for mask in masks {
                add(mask.rows.len())?;
            }
        }
        if let Some(terrain) = &self.cluster_terrain {
            add(terrain.material.rows.len())?;
            add(terrain.indexed.len())?;
        }
        if self.tool_masks.is_some() {
            for kind in w2_sim::terrain_tools::DigMask::ALL {
                add(self.tool_mask(kind)?.rows.len())?;
                add(self.tool_ring(kind)?.rows.len())?;
            }
        }
        if let Some(bank) = &self.girder_bank {
            for index in 0..bank.len() {
                let variant =
                    w2_sim::terrain_tools::GirderVariant::checked(index as i32, bank.len())
                        .ok_or("Replay Girder resource index is invalid.")?;
                let image = bank.image(variant)?;
                add(image.bytes().len())?;
                add(image.indices()?.len())?;
            }
        }
        Ok(bytes)
    }
    #[cfg(test)]
    pub(crate) fn prepare(
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<Self, String> {
        Self::prepare_inner(source, selection, None, false)
    }

    /// Generated/edited bytes use the same checked LND, collision, placement,
    /// scene and identity preparation. No temporary file or asset index edit.
    pub fn prepare_with_landscape(
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: &[u8],
    ) -> Result<Self, String> {
        Self::prepare_inner(source, selection, Some(landscape), false)
    }

    pub(super) fn finish_preparation(&mut self) {
        self.normal_preparation = false;
        self.prepared_cluster = None;
    }

    pub(super) fn prepare_start(
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
    ) -> Result<Self, String> {
        Self::prepare_inner(source, selection, landscape, true)
    }

    fn prepare_inner(
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        complete: bool,
    ) -> Result<Self, String> {
        let landscape = match landscape {
            Some(bytes) => {
                if bytes.len() > SHELL_READ_BYTES {
                    return Err("Match resources exceed the supported byte limit.".to_owned());
                }
                w2_assets::AssetData {
                    info: w2_assets::AssetInfo {
                        path: selection.landscape_path.clone(),
                        bytes: bytes.len() as u64,
                    },
                    bytes: bytes.to_vec(),
                }
            }
            None => source.read(&selection.landscape_path).string_err()?,
        };
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if landscape.bytes.len() > SHELL_READ_BYTES || gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let terrain = TerrainSource::parse(&landscape.bytes).string_err()?;
        let level_archive_path = if terrain.landscape().names[0].is_empty() {
            Ok(None)
        } else {
            terrain
                .archive_paths()
                .map(|paths| Some(paths.level))
                .string_err()
        };
        let theme_archive_paths = terrain.archive_paths().string_err();
        let mut preparation_archives = archives::Archives::default();
        let checked = preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        let environment_scene_art = std::sync::Arc::new(theme_archive_paths.clone().and_then(|paths|
                crate::hotseat_match::runtime::presentation::environment::ThemeSceneRecords::prepare_with_graphics(source, &paths, &directory, terrain.landscape(), &mut preparation_archives)));
        let prepared_cluster = complete.then(|| {
            ClusterTerrain::prepare_from_source(source, &terrain, &mut preparation_archives)
        });
        let scene_source = terrain.clone();
        let terrain = terrain.into_owned();
        if terrain.mask().layout().width() != 1920 || terrain.mask().layout().height() != 696 {
            return Err("This match profile requires original 1920 × 696 terrain.".to_owned());
        }
        let team_label_styles = team_fonts::TeamFontStyles::prepare(&directory);
        let match_ui_art = crate::desktop::match_ui::MatchUiArt::prepare(&directory);
        let masks = directory
            .get(r"data\img\masks.img")
            .ok_or("The sprite archive is missing Masks.IMG.")?;
        let worm = footprint(masks.data, [13, 10, 22, 26], [17, 19])?;
        let projectile = footprint(masks.data, [45, 7, 52, 12], [48, 9])?;
        let mut sprites = Vec::with_capacity(MOVEMENT_SPRITES.len() + ACTION_SPRITES.len());
        let mut metadata = Vec::with_capacity(MOVEMENT_SPRITES.len());
        let mut bytes = 0usize;
        for (index, (resource, path)) in MOVEMENT_SPRITES
            .into_iter()
            .chain(ACTION_SPRITES)
            .chain(WORLD_PRESENTATION_SPRITES)
            .chain(
                ADDITIONAL_WORLD_PRESENTATION_SPRITES
                    .into_iter()
                    .filter(|&(_, path)| directory.get(path).is_some()),
            )
            .chain(
                FIDGET_SPRITES
                    .into_iter()
                    .filter(|&(_, path)| directory.get(path).is_some()),
            )
            .enumerate()
        {
            let entry = directory
                .get(path)
                .ok_or_else(|| format!("The sprite archive is missing {path}."))?;
            bytes = bytes
                .checked_add(entry.data.len())
                .ok_or("Match sprite size overflow.")?;
            if bytes > SHELL_READ_BYTES {
                return Err("Match sprites exceed the supported byte limit.".to_owned());
            }
            let profile = sprite_profile_for_bytes(resource, entry.data);
            let envelope = SpriteEnvelope::parse_with_profile(entry.data, profile)
                .map_err(|error| format!("Match sprite {resource:#x} ({path}): {error}"))?;
            let aggregate = SpriteLayout::parse_with_profile(&envelope, profile)
                .map_err(|error| format!("Match sprite {resource:#x} ({path}): {error}"))?
                .aggregate();
            // Complete poses can span several bounded presentation atlases.
            // The checked parser and cumulative byte budgets bound allocation.
            if aggregate.frame_count == 0 {
                return Err(format!("{path} has an unsupported frame count."));
            }
            // Water recovery 0x7e uses the checked WFly1 provider (0x12),
            // although its sprite is also an ordinary action resource.
            if index < MOVEMENT_SPRITES.len() || resource == 0x12 {
                metadata.push(MovementResourceRecord::from_loaded_sprite(
                    resource,
                    aggregate.word,
                    aggregate.fields[0],
                    aggregate.frame_count,
                ));
            }
            sprites.push(MatchSprite {
                resource,
                bytes: entry.data.to_vec(),
            });
        }
        let slope_sprites = slope_variant_sprites(&directory, &sprites, &[])?;
        let walk = directory
            .get(crate::match_scene::DEFAULT_WORM_ENTRY)
            .expect("loaded movement sprite");
        let mut scene = WorldScene::prepare_from_source(
            scene_source,
            landscape.bytes.len(),
            walk.data,
            SceneAnchor { x: 0, y: 0 },
        )
        .string_err()?;
        let identity = SceneResourceIdentity::from_digests(
            Sha256::digest(&landscape.bytes).into(),
            Sha256::digest(&gfx.bytes).into(),
            walk.name,
            DECODER_REVISION,
        )
        .string_err()?;
        scene.bind_resource_identity(identity.clone());
        Ok(Self {
            preparation_archives,
            normal_preparation: complete,
            theme_archive_paths,
            prepared_cluster,
            root_captions: root_captions::CaptionCatalog::prepare(source)?,
            pre_action_suffix: None,
            terrain,
            scene: std::sync::Arc::new(scene),
            worm,
            projectile,
            strike_footprint5: None,
            world_footprints: None,
            sprites,
            slope_sprites,
            movement_metadata: MovementResources::new(&metadata).string_err()?,
            common_drowning_pose: None,
            common_bubble_profiles: [None; 4],
            identity,
            level_archive_path,
            cluster_terrain: None,
            melee_masks: None,
            melee_rings: None,
            fire_masks: None,
            tool_masks: None,
            girder_bank: None,
            terrain_palette: None,
            fire_rings: None,
            team_label_styles,
            match_ui_art,
            environment_scene_art,
        })
    }
}

///Prepare the4496e0 +1/+2 rows of every slope family in `sprites` that is
///not yet held. 449120 skips rows absent from the archive; the painter then
///keeps the flat row. Present rows are checked like any other pose.
pub(super) fn slope_variant_sprites(
    directory: &Directory<'_>,
    sprites: &[MatchSprite],
    held: &[MatchSprite],
) -> Result<Vec<MatchSprite>, String> {
    use super::runtime::presentation::slope_pose::variant_bindings;
    let mut total = sprites
        .iter()
        .chain(held)
        .map(|sprite| sprite.bytes.len())
        .sum::<usize>();
    let mut prepared: Vec<MatchSprite> = Vec::new();
    for base in sprites {
        for (resource, path) in variant_bindings(base.resource) {
            if sprites
                .iter()
                .chain(held)
                .chain(&prepared)
                .any(|sprite| sprite.resource == resource)
            {
                continue;
            }
            let Some(entry) = directory.get(&path) else {
                continue;
            };
            total = total
                .checked_add(entry.data.len())
                .ok_or("Match sprite size overflow.")?;
            if total > SHELL_READ_BYTES {
                return Err("Match sprites exceed the supported byte limit.".to_owned());
            }
            let profile = sprite_profile_for_bytes(resource, entry.data);
            let envelope = SpriteEnvelope::parse_with_profile(entry.data, profile)
                .map_err(|error| format!("Match sprite {resource:#x} ({path}): {error}"))?;
            let aggregate = SpriteLayout::parse_with_profile(&envelope, profile)
                .map_err(|error| format!("Match sprite {resource:#x} ({path}): {error}"))?
                .aggregate();
            if aggregate.frame_count == 0 {
                return Err(format!("{path} has an unsupported frame count."));
            }
            prepared.push(MatchSprite {
                resource,
                bytes: entry.data.to_vec(),
            });
        }
    }
    Ok(prepared)
}
