//!Selected4403e0/413c40 holders and44d990 Water registrations. The actual
//!Start loader uses the common checked IMG/SPR readers and selected archives.
use crate::StringErr;
use crate::hotseat_match::resources::archives::Archives;
use crate::hotseat_match::{
    MatchResourceSelection,
    resources::{MatchFootprint, footprint},
};
use crate::source::SHELL_READ_BYTES;
use w2_assets::AssetSource;

///Start-owned checked holders. The common physical query selects these same
///immutable footprints for the actual registered crate/oil body; no rectangular
///fallback or reconstruction from a presentation sprite is allowed.
#[derive(Clone)]
pub(in crate::hotseat_match) struct WorldFootprints {
    holders: [MatchFootprint; 2],
}
impl WorldFootprints {
    pub(in crate::hotseat_match) fn prepare_cached(
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        archives: &mut Archives,
    ) -> Result<Self, String> {
        let archive = source.read(&selection.sprite_archive_path).string_err()?;
        if archive.bytes.len() > SHELL_READ_BYTES {
            return Err("World-object resources exceed the supported byte limit.".into());
        }
        let checked = archives.parse(&archive)?;
        let directory = checked.view();
        let masks = directory
            .get(r"data\img\masks.img")
            .ok_or("The world-object archive is missing Masks.IMG.")?;
        Self::from_masks(masks.data)
    }
    pub fn from_masks(bytes: &[u8]) -> Result<Self, String> {
        let [a, b] = [WorldFootprint::Crate, WorldFootprint::OilDrum];
        Ok(Self {
            holders: [
                footprint(bytes, a.crop(), a.origin())?,
                footprint(bytes, b.crop(), b.origin())?,
            ],
        })
    }
    pub fn get(&self, kind: WorldFootprint) -> &MatchFootprint {
        &self.holders[match kind {
            WorldFootprint::Crate => 0,
            WorldFootprint::OilDrum => 1,
        }]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum WorldFootprint {
    Crate,
    OilDrum,
}
impl WorldFootprint {
    pub const fn selector(self) -> u32 {
        match self {
            Self::Crate => 4,
            Self::OilDrum => 6,
        }
    }
    pub const fn category(self) -> u8 {
        match self {
            Self::Crate => 14,
            Self::OilDrum => 23,
        }
    }
    pub const fn crop(self) -> [u16; 4] {
        match self {
            Self::Crate => [0, 32, 24, 61],
            Self::OilDrum => [485, 7, 505, 38],
        }
    }
    pub const fn origin(self) -> [i32; 2] {
        match self {
            Self::Crate => [12, 51],
            Self::OilDrum => [495, 22],
        }
    }
}

///These are theme-specific packed32 records, distinct from Gfx's dry poses.
///Exact44d990 group2 names/flags0; arbitrary filename guesses are not bindings.
pub(in crate::hotseat_match) const WATER_SPRITES: &[(u32, &str)] = &[
    (532, "wcrate1.spr"),
    (533, "mcrate1.spr"),
    (513, "oildrum.spr"),
];

///Actual4496e0->449120 selected registrations, all flags0. Their original
///registration order is retained; the two crate triples are interleaved.
pub(in crate::hotseat_match) const DRY_SPRITES: &[(u32, &str)] = &[
    (446, r"data\spr\wcrate1.spr"),
    (449, r"data\spr\mcrate1.spr"),
    (447, r"data\spr\wcrate2.spr"),
    (450, r"data\spr\mcrate2.spr"),
    (448, r"data\spr\wcrate0.spr"),
    (451, r"data\spr\mcrate0.spr"),
    (452, r"data\spr\oildrum1.spr"),
    (453, r"data\spr\oildrum2.spr"),
    (454, r"data\spr\oildrum3.spr"),
    (455, r"data\spr\oildrum4.spr"),
];
