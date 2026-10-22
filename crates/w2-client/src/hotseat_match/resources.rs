//! Bounded original-data preparation consumed by the ordinary match factory.

use sha2::{Digest, Sha256};
use w2_assets::AssetSource;
use w2_formats::archive::Directory;
use w2_formats::image::{ImageDepth, ImageRecord};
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
mod poses;
pub(in crate::hotseat_match) mod root_captions;
mod team_fonts;
pub(super) use bindings::animal_static_resource;
pub(super) use bindings::placed_static_resource;
pub(super) use bindings::{
    cluster_sprite_bindings, mobility_sprite_bindings, ninja_rope_sprite_bindings,
    placed_sprite_bindings, placed_water_sprite_bindings, sprite_profile, sprite_profile_for_bytes,
};
pub(super) use cluster_terrain::ClusterTerrain;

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

// Original4496e0 registered IDs, including distinct aliases for wflydn.
// These filenames are lookup facts; no original asset bytes are shipped.
pub(super) const MOVEMENT_SPRITES: [(u32, &str); 16] = [
    (0x18, r"data\spr\wjump.spr"),
    (0x1b, r"data\spr\wflyup.spr"),
    (0x1c, r"data\spr\wflydn.spr"),
    (0x1d, r"data\spr\wflylnk.spr"),
    (0x1e, r"data\spr\wbackflp.spr"),
    (0x1f, r"data\spr\wland1.spr"),
    (0x22, r"data\spr\wland2.spr"),
    (0x25, r"data\spr\wwalk.spr"),
    (0x28, r"data\spr\wbrth1.spr"),
    (0x2b, r"data\spr\wbrth2.spr"),
    (0x17, r"data\spr\wroll.spr"),
    (0x1ad, r"data\spr\wslide.spr"),
    (0x1b0, r"data\spr\wsldlk1.spr"),
    (0x1b3, r"data\spr\wsldlk2.spr"),
    (0x1b6, r"data\spr\wtwang.spr"),
    (0x2e, r"data\spr\wflydn.spr"),
];

// Selected weapon draw/aim/throw/undraw and ordinary death registrations.
pub(super) const ACTION_SPRITES: [(u32, &str); 11] = [
    (0xe, r"data\spr\wdie.spr"),
    (0xf, r"data\spr\wdieu.spr"),
    (0x12, r"data\spr\wfly1.spr"),
    (0x159, r"data\spr\wbazlnk.spr"),
    (0x15c, r"data\spr\wbaz.spr"),
    (0x15f, r"data\spr\wbazbak.spr"),
    (0x87, r"data\spr\wthrow.spr"),
    (0x8a, r"data\spr\wthrbak.spr"),
    (0xa6, r"data\spr\wgrnlnk.spr"),
    (0x8d, r"data\spr\wthrgrn.spr"),
    (0xa9, r"data\spr\wgrnbak.spr"),
];

// Original4496e0 normal world overlays: the two admitted team identities,
// all three grave damage bands and the shared rope/cursor/status providers.
pub(super) const WORLD_PRESENTATION_SPRITES: [(u32, &str); 16] = [
    (0x1da, r"data\spr\ropecuff.spr"),
    (0x1db, r"data\spr\ropetip.spr"),
    (0x23f, r"data\spr\crossr1.spr"),
    (0x240, r"data\spr\crossb1.spr"),
    (0x245, r"data\spr\crossr2.spr"),
    (0x246, r"data\spr\crossb2.spr"),
    (0x24b, r"data\spr\crossr3.spr"),
    (0x24c, r"data\spr\crossb3.spr"),
    (0x25b, r"data\spr\blob.spr"),
    (0x262, r"data\spr\arrowdnr.spr"),
    (0x263, r"data\spr\arrowdnb.spr"),
    (0x27a, r"data\spr\tcloud.spr"),
    (0x25c, r"data\spr\crshairr.spr"),
    (0x25d, r"data\spr\crshairb.spr"),
    (0x268, r"data\spr\cursorr.spr"),
    (0x269, r"data\spr\cursorb.spr"),
];

//The remaining four original team colours are optional449120 registrations.
//Load present rows through the same checked/paletted path, preserving the
//existing mandatory16-row fixture contract and original missing-handle no-op.
const ADDITIONAL_WORLD_PRESENTATION_SPRITES: [(u32, &str); 33] = [
    (3, r"data\spr\clouds.spr"),
    (4, r"data\spr\cloudm.spr"),
    (5, r"data\spr\cloudl.spr"),
    (0x241, r"data\spr\crossg1.spr"),
    (0x242, r"data\spr\crossy1.spr"),
    (0x243, r"data\spr\crossp1.spr"),
    (0x244, r"data\spr\crossc1.spr"),
    (0x247, r"data\spr\crossg2.spr"),
    (0x248, r"data\spr\crossy2.spr"),
    (0x249, r"data\spr\crossp2.spr"),
    (0x24a, r"data\spr\crossc2.spr"),
    (0x24d, r"data\spr\crossg3.spr"),
    (0x24e, r"data\spr\crossy3.spr"),
    (0x24f, r"data\spr\crossp3.spr"),
    (0x250, r"data\spr\crossc3.spr"),
    (0x25e, r"data\spr\crshairg.spr"),
    (0x25f, r"data\spr\crshairy.spr"),
    (0x260, r"data\spr\crshairp.spr"),
    (0x261, r"data\spr\crshairc.spr"),
    (0x264, r"data\spr\arrowdng.spr"),
    (0x265, r"data\spr\arrowdny.spr"),
    (0x266, r"data\spr\arrowdnp.spr"),
    (0x267, r"data\spr\arrowdnc.spr"),
    (0x26a, r"data\spr\cursorg.spr"),
    (0x26b, r"data\spr\cursory.spr"),
    (0x26c, r"data\spr\cursorp.spr"),
    (0x26d, r"data\spr\cursorc.spr"),
    (0x26e, r"data\spr\markerr.spr"),
    (0x26f, r"data\spr\markerb.spr"),
    (0x270, r"data\spr\markerg.spr"),
    (0x271, r"data\spr\markery.spr"),
    (0x272, r"data\spr\markerp.spr"),
    (0x273, r"data\spr\markerc.spr"),
];

// Original4496e0 registers every 41d150 standing fidget (0x41d150). Normal
// installations supply all fifteen; profiles without the complete set never
// reach that visit, so its countdown and both 1138 draws stay untouched.
pub(super) const FIDGET_SPRITES: [(u32, &str); 15] = [
    (0x30, r"data\spr\wblink1.spr"),
    (0x33, r"data\spr\wblink2.spr"),
    (0x36, r"data\spr\wglnce1.spr"),
    (0x39, r"data\spr\wglnce2.spr"),
    (0x3c, r"data\spr\wbghead.spr"),
    (0x42, r"data\spr\wpeek.spr"),
    (0x45, r"data\spr\wulook.spr"),
    (0x48, r"data\spr\wolook.spr"),
    (0x4b, r"data\spr\wscrtch.spr"),
    (0x51, r"data\spr\wmunch.spr"),
    (0x54, r"data\spr\wtache.spr"),
    (0x57, r"data\spr\wlazy.spr"),
    (0x5a, r"data\spr\wscarey.spr"),
    (0x3f, r"data\spr\wfist.spr"),
    (0x4e, r"data\spr\waccuse.spr"),
];

// Original4496e0 registration; selected only when IDs2/4 are offered.
pub(super) const HOMING_SPRITES: [(u32, &str); 3] = [
    (0x162, r"data\spr\wbz2lnk.spr"),
    (0x165, r"data\spr\wbaz2.spr"),
    (0x168, r"data\spr\wbz2bak.spr"),
];

// Original4496e0 registration, selected by4238f0 descriptor94 and420060.
pub(super) const CLUSTER_SPRITES: [(u32, &str); 9] = [
    (0xaf, r"data\spr\wclslnk.spr"),
    (0xac, r"data\spr\wthrcls.spr"),
    (0xb2, r"data\spr\wclsbak.spr"),
    (0xb8, r"data\spr\whcllnk.spr"),
    (0xb5, r"data\spr\wthrhcl.spr"),
    (0xbb, r"data\spr\whclbak.spr"),
    (0xc1, r"data\spr\wbanlnk.spr"),
    (0xbe, r"data\spr\wthrban.spr"),
    (0xc4, r"data\spr\wbanbak.spr"),
];

// Exact selected4496e0 registration rows retained by the bounded57 group.
// Flags0 on every row; preparation still checks actual archive SPR metadata.
pub(super) const ANIMAL_SPRITES: &[(u32, &str)] = &[
    (0xeb, r"data\spr\wcowlnk.spr"),
    (0xf1, r"data\spr\wshplnk.spr"),
    (0xfd, r"data\spr\wwmnlnk.spr"),
    (0x103, r"data\spr\wwmn2lk.spr"),
    (0xf7, r"data\spr\wclnlnk.spr"),
    (456, r"data\spr\cowwalk.spr"),
    (458, r"data\spr\sally.spr"),
    (459, r"data\spr\woman.spr"),
    (460, r"data\spr\sheepwlk.spr"),
    (461, r"data\spr\clonewlk.spr"),
    (466, r"data\spr\spsheep1.spr"),
    (467, r"data\spr\spsheep2.spr"),
    //4377f0's complete animal flight particle uses this same4496e0 Gfx row.
    (0x1f9, r"data\spr\kamismk.spr"),
    (629, r"data\spr\hexhaust.spr"),
    (509, r"data\spr\sheepfal.spr"),
    //42cde0 Salvation Army +148: her tambourine children.
    (0x1e5, r"data\spr\tamborin.spr"),
];

// Cached44d990/query232 registers these in group2 from the selected
// Water.dir with an empty prefix; these are distinct SPR bytes from Gfx.dir.
pub(super) const ANIMAL_WATER_SPRITES: &[(u32, &str)] = &[
    (0x216, "cowwalk.spr"),
    (0x217, "sally.spr"),
    (0x218, "woman.spr"),
    (0x219, "sheep.spr"),
    (0x21a, "clone.spr"),
    (0x22d, "tamborin.spr"),
];

// Selected4496e0 registrations, all flags0. The common after-fire87 pose is
// already prepared by the ordinary movement/action profile. These Gfx records
// remain distinct from the selected theme's static Water records below.
const DYNAMITE_GFX_SPRITES: &[(u32, &str)] = &[
    (0xd9, r"data\spr\wdynlnk.spr"),
    (0x1ee, r"data\spr\dynamite.spr"),
];
const MINE_GFX_SPRITES: &[(u32, &str)] = &[
    (0xe5, r"data\spr\wminlnk.spr"),
    (0x1d5, r"data\spr\mineon.spr"),
    (0x1d6, r"data\spr\mineoff.spr"),
];
const HOLY_GFX_SPRITES: &[(u32, &str)] = &[
    (0xd0, r"data\spr\wthrhgr.spr"),
    (0xd3, r"data\spr\whgrlnk.spr"),
    (0x1e3, r"data\spr\hgrenade.spr"),
];

// Cached44d990/query232: selected Water.dir group2, flags0. These
// ThemePacked32 records are independent of the still-required Gfx poses.
pub(super) const PLACED_WATER_SPRITES: &[(u32, &str)] = &[
    (0x21f, "mineon.spr"),
    (0x220, "mineoff.spr"),
    (0x22b, "hgrenade.spr"),
    (0x236, "dynamite.spr"),
];

pub(super) const MOBILITY_SPRITES: &[(u32, &str)] = &[
    (0x135, r"data\spr\wtellnk.spr"),
    (0x138, r"data\spr\wteltlk.spr"),
    (0x13e, r"data\spr\wteldsv.spr"),
    (0x13b, r"data\spr\wtelbak.spr"),
    (0x15, r"data\spr\wbungee.spr"),
    (0x76, r"data\spr\wparalnk.spr"),
    (0x77, r"data\spr\wparacht.spr"),
    (0x78, r"data\spr\wparbak.spr"),
];
pub(super) const TERRAIN_TOOL_SPRITES: &[(u32, &str)] = &[
    (0x6a, r"data\spr\wblowlk.spr"),
    (0x70, r"data\spr\wblowa.spr"),
    (0x73, r"data\spr\wbloww.spr"),
    (0x90, r"data\spr\wdrllnk.spr"),
    (0x93, r"data\spr\wdrill.spr"),
    (0x94, r"data\spr\wdrlbak.spr"),
    (0x5e, r"data\spr\whatlnk.spr"),
    (0x61, r"data\spr\whatbak.spr"),
];
pub(super) const ROPE_AIM_SPRITES: &[(u32, &str)] = &[
    (0x16b, r"data\spr\wbatlnk.spr"),
    (0x16e, r"data\spr\wbataim.spr"),
    (0x171, r"data\spr\wbatfrd.spr"),
    (0x16, r"data\spr\wbatrope.spr"),
];

pub(super) const PETROL_SPRITES: &[(u32, &str)] = &[
    (0xc7, r"data\spr\wthrpbm.spr"),
    (0xca, r"data\spr\wpbmlnk.spr"),
];

pub(super) const MELEE_SPRITES: &[(u32, &str)] = &[
    (0x1f7, r"data\spr\fireball.spr"),
    (0x1f8, r"data\spr\firehit.spr"),
    (0x1f9, r"data\spr\kamismk.spr"),
    (0x1fa, r"data\spr\basehit.spr"),
    (0x141, r"data\spr\wbndlnk.spr"),
    (0x144, r"data\spr\wfirbl1.spr"),
    (0x147, r"data\spr\wfirbl2.spr"),
    (0x7b, r"data\spr\wkamlnk.spr"),
    (0x7e, r"data\spr\wkamjmp.spr"),
    (0x7f, r"data\spr\wkami1.spr"),
    (0x80, r"data\spr\wkami2.spr"),
    (0x81, r"data\spr\wkami3.spr"),
    (0x82, r"data\spr\wkami4.spr"),
    (0x83, r"data\spr\wkami5.spr"),
    (0x14e, r"data\spr\wpnclnk.spr"),
    (0x151, r"data\spr\wpncup.spr"),
    (0x152, r"data\spr\wpnctop.spr"),
    (0x153, r"data\spr\wpncbak.spr"),
    (0x97, r"data\spr\wbsblnk.spr"),
    (0x9a, r"data\spr\wbsbaim.spr"),
    (0x9d, r"data\spr\wbsbswn.spr"),
    (0x109, r"data\spr\wprdlnk.spr"),
    (0x123, r"data\spr\wprod.spr"),
];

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
    pub(super) fn prepare_terrain_tools(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        digging: bool,
        girder: bool,
    ) -> Result<(), String> {
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let checked = self.preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        let masks = if digging {
            let entry = directory
                .get(r"data\img\masks.img")
                .ok_or("The sprite archive is missing Masks.IMG.")?;
            Some(super::engine::terrain_tools::PreparedToolMasks::prepare(
                entry.data,
                holder_ring,
            )?)
        } else {
            None
        };
        let mut palette = self.terrain_palette.clone();
        let bank = if girder {
            let mut bank = super::engine::terrain_tools::PreparedGirderBank::prepare(&directory)?;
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
    pub(super) fn tool_mask(
        &self,
        kind: w2_sim::terrain_tools::DigMask,
    ) -> Result<&MatchFootprint, String> {
        self.tool_masks
            .as_ref()
            .map(|masks| masks.primary(kind))
            .ok_or_else(|| "The selected digging footprint is unavailable.".to_owned())
    }
    pub(super) fn tool_ring(
        &self,
        kind: w2_sim::terrain_tools::DigMask,
    ) -> Result<&MatchFootprint, String> {
        self.tool_masks
            .as_ref()
            .map(|masks| masks.ring(kind))
            .ok_or_else(|| "The selected digging ring is unavailable.".to_owned())
    }
    pub(super) fn girder_image(
        &self,
        variant: w2_sim::terrain_tools::GirderVariant,
    ) -> Result<&super::engine::terrain_tools::PreparedGirderImage, String> {
        self.girder_bank
            .as_ref()
            .ok_or("The Girder resource bank is unavailable.")?
            .image(variant)
    }
    pub(super) fn projectile_footprint(&self, selector: u32) -> Result<&MatchFootprint, String> {
        match selector {
            3 => Ok(&self.projectile),
            4 | 6 => self
                .world_footprints
                .as_ref()
                .map(|holders| {
                    holders.get(if selector == 4 {
                        super::engine::world_objects::WorldFootprint::Crate
                    } else {
                        super::engine::world_objects::WorldFootprint::OilDrum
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

    pub(super) fn prepare_fire_masks(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        if self.fire_masks.is_some() && self.fire_rings.is_some() {
            return Ok(());
        }
        use w2_sim::fire_hazards::FireMaskTier;
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let checked = self.preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        let masks = directory
            .get(r"data\img\masks.img")
            .ok_or("The sprite archive is missing Masks.IMG.")?;
        let [a, b, c, d] = [
            FireMaskTier::Strong,
            FireMaskTier::Medium,
            FireMaskTier::Weak,
            FireMaskTier::Faint,
        ];
        let prepared = [
            footprint(masks.data, a.atlas_crop(), a.atlas_origin())?,
            footprint(masks.data, b.atlas_crop(), b.atlas_origin())?,
            footprint(masks.data, c.atlas_crop(), c.atlas_origin())?,
            footprint(masks.data, d.atlas_crop(), d.atlas_origin())?,
        ];
        self.fire_rings = Some([
            holder_ring(&prepared[0])?,
            holder_ring(&prepared[1])?,
            holder_ring(&prepared[2])?,
            holder_ring(&prepared[3])?,
        ]);
        self.fire_masks = Some(prepared);
        Ok(())
    }
    pub(super) fn fire_mask(
        &self,
        tier: w2_sim::fire_hazards::FireMaskTier,
    ) -> Result<&MatchFootprint, String> {
        use w2_sim::fire_hazards::FireMaskTier;
        let index = match tier {
            FireMaskTier::Strong => 0,
            FireMaskTier::Medium => 1,
            FireMaskTier::Weak => 2,
            FireMaskTier::Faint => 3,
        };
        self.fire_masks
            .as_ref()
            .map(|masks| &masks[index])
            .ok_or_else(|| "The selected fire terrain mask is unavailable.".to_owned())
    }

    pub(super) fn fire_ring(
        &self,
        tier: w2_sim::fire_hazards::FireMaskTier,
    ) -> Result<&MatchFootprint, String> {
        use w2_sim::fire_hazards::FireMaskTier;
        let index = match tier {
            FireMaskTier::Strong => 0,
            FireMaskTier::Medium => 1,
            FireMaskTier::Weak => 2,
            FireMaskTier::Faint => 3,
        };
        self.fire_rings
            .as_ref()
            .map(|masks| &masks[index])
            .ok_or_else(|| "The selected fire terrain ring is unavailable.".to_owned())
    }
    pub(super) fn melee_ring(
        &self,
        kind: super::engine::melee::MeleeMask,
    ) -> Result<&MatchFootprint, String> {
        use super::engine::melee::MeleeMask;
        let index = match kind {
            MeleeMask::PunchUp => 0,
            MeleeMask::KamikazeCardinal => 1,
            MeleeMask::KamikazeDiagonal => 2,
        };
        self.melee_rings
            .as_ref()
            .map(|masks| &masks[index])
            .ok_or_else(|| "The selected melee terrain ring is unavailable.".to_owned())
    }

    pub(super) fn prepare_melee_masks(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        use super::engine::melee::MeleeMask;
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let checked = self.preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        let masks = directory
            .get(r"data\img\masks.img")
            .ok_or("The sprite archive is missing Masks.IMG.")?;
        let [punch, cardinal, diagonal] = MeleeMask::ALL;
        let prepared = [
            footprint(masks.data, punch.atlas_crop(), punch.atlas_origin())?,
            footprint(masks.data, cardinal.atlas_crop(), cardinal.atlas_origin())?,
            footprint(masks.data, diagonal.atlas_crop(), diagonal.atlas_origin())?,
        ];
        self.melee_rings = Some([
            holder_ring(&prepared[0])?,
            holder_ring(&prepared[1])?,
            holder_ring(&prepared[2])?,
        ]);
        self.melee_masks = Some(prepared);
        Ok(())
    }

    pub(super) fn melee_mask(
        &self,
        kind: super::engine::melee::MeleeMask,
    ) -> Result<&MatchFootprint, String> {
        use super::engine::melee::MeleeMask;
        let index = match kind {
            MeleeMask::PunchUp => 0,
            MeleeMask::KamikazeCardinal => 1,
            MeleeMask::KamikazeDiagonal => 2,
        };
        self.melee_masks
            .as_ref()
            .map(|masks| &masks[index])
            .ok_or_else(|| "The selected melee terrain masks are unavailable.".to_owned())
    }

    pub(super) fn prepare_cluster_terrain(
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
