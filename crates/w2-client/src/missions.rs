//! Retained mission inputs for the normal client. Loading never grants progress.
//!
//! The frontend selects exactly five members beneath Data/Mission/N. The same
//! checked readers used for ordinary imports validate them before a mission can
//! replace Setup. Difficulty, overrides and terminal credit belong to the
//! mission session, rather than being inferred from filenames or load success.

use sha2::{Digest, Sha256};
use w2_assets::AssetSource;
use w2_formats::mission_descriptor::{MAX_DESCRIPTOR_BYTES, MissionDescriptor};
use w2_formats::mission_lev::{CrcPolicy, MAX_COMPRESSED_LEV_BYTES, MissionLev};
use w2_formats::option_rules::{ImportedOptions, MAX_OPTION_IMPORT_BYTES};
use w2_formats::team::{MAX_TEAM_RECORDS, TEAM_RECORD_BYTES};
use w2_formats::weapon_scheme::OwnedWeaponScheme;

use crate::team_import::TeamImport;

mod tracks;
pub use tracks::MissionTrack;
mod passwords;
pub use passwords::{MissionPasswords, unbroken_wins};
mod overrides;
pub use overrides::MissionOverrides;
mod progress;
pub use progress::{
    MissionAttempt, MissionCredit, MissionProgress, MissionProgressStore, MissionResolution,
};
mod setup;
use crate::StringErr;
pub use setup::MissionSetup;

pub const MISSION_COUNT: u8 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MissionId(u8);

impl MissionId {
    pub fn new(one_based: u8) -> Result<Self, String> {
        if (1..=MISSION_COUNT).contains(&one_based) {
            Ok(Self(one_based))
        } else {
            Err("Select an original mission from 1 through 45.".to_owned())
        }
    }

    pub fn value(self) -> u8 {
        self.0
    }

    ///476ed8 with the ordinary nonempty 55-character mission progress value.
    ///The empty legacy profile selects a separate time seed and is not silently
    ///mapped here. Modern progress retains its fixed nonempty logical profile.
    pub fn seed(self) -> u32 {
        u32::from(self.0 - 1)
            .wrapping_mul(0x00df_31a6)
            .wrapping_sub(0x075b_cd15)
    }

    pub fn path(self, member: MissionMember) -> String {
        format!("Data/Mission/{}/{}", self.0, member.filename())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionMember {
    Descriptor,
    Options,
    Weapons,
    Teams,
    Landscape,
}

impl MissionMember {
    pub const ALL: [Self; 5] = [
        Self::Descriptor,
        Self::Options,
        Self::Weapons,
        Self::Teams,
        Self::Landscape,
    ];

    fn index(self) -> usize {
        match self {
            Self::Descriptor => 0,
            Self::Options => 1,
            Self::Weapons => 2,
            Self::Teams => 3,
            Self::Landscape => 4,
        }
    }

    fn filename(self) -> &'static str {
        match self {
            Self::Descriptor => "MISSION.DAT",
            Self::Options => "MISSION.OPT",
            Self::Weapons => "MISSION.WEP",
            Self::Teams => "MISSION.ST1",
            Self::Landscape => "MISSION.LEV",
        }
    }

    fn limit(self) -> usize {
        match self {
            Self::Descriptor => MAX_DESCRIPTOR_BYTES,
            Self::Options => MAX_OPTION_IMPORT_BYTES,
            Self::Weapons => 5344,
            Self::Teams => TEAM_RECORD_BYTES * MAX_TEAM_RECORDS,
            Self::Landscape => MAX_COMPRESSED_LEV_BYTES,
        }
    }
}

#[derive(Debug)]
pub struct MissionBundle {
    id: MissionId,
    descriptor: [i32; 16],
    options: ImportedOptions,
    weapons: OwnedWeaponScheme,
    teams: TeamImport,
    landscape: MissionLev,
    identity: [u8; 32],
}

impl MissionBundle {
    /// Prepare all members off to the side. No selected setup, progress file,
    /// installation data, simulation or RNG is mutated by this operation.
    #[cfg(test)]
    pub fn load(source: &dyn AssetSource, id: MissionId) -> Result<Self, String> {
        Self::load_checked(source, id, &mut || Ok(()))
    }

    pub fn load_checked(
        source: &dyn AssetSource,
        id: MissionId,
        checkpoint: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<Self, String> {
        let mut raw: [Vec<u8>; 5] = std::array::from_fn(|_| Vec::new());
        let mut identity = Sha256::new();
        identity.update(b"w2-mission-bundle-v1\0");
        identity.update([id.value()]);
        for member in MissionMember::ALL {
            checkpoint()?;
            let path = id.path(member);
            let data = source.read(&path).string_err()?;
            if data.bytes.len() > member.limit() || data.info.bytes != data.bytes.len() as u64 {
                return Err(format!(
                    "Mission member {path} exceeds its checked size profile."
                ));
            }
            let sha256: [u8; 32] = Sha256::digest(&data.bytes).into();
            identity.update((data.bytes.len() as u64).to_le_bytes());
            identity.update(sha256);
            raw[member.index()] = data.bytes;
        }
        checkpoint()?;
        let descriptor = *MissionDescriptor::parse(&raw[0])
            .map_err(|error| format!("Mission {} descriptor: {error}", id.value()))?
            .values();
        let options = ImportedOptions::parse(&raw[1])
            .map_err(|error| format!("Mission {} options: {error}", id.value()))?;
        let weapons = OwnedWeaponScheme::parse(&raw[2])
            .map_err(|error| format!("Mission {} weapons: {error}", id.value()))?;
        let teams = TeamImport::from_bytes(&raw[3])
            .map_err(|error| format!("Mission {} teams: {error}", id.value()))?;
        // The existing reader grants the recovered writer CRC only to pinned
        // original byte identities. Neither mission number nor path grants it.
        let landscape = MissionLev::parse_with_policy(&raw[4], CrcPolicy::KnownOriginalMissions)
            .map_err(|error| format!("Mission {} landscape: {error}", id.value()))?;
        checkpoint()?;
        Ok(Self {
            id,
            descriptor,
            options,
            weapons,
            teams,
            landscape,
            identity: identity.finalize().into(),
        })
    }

    pub fn id(&self) -> MissionId {
        self.id
    }
    pub fn identity(&self) -> [u8; 32] {
        self.identity
    }
    pub fn descriptor_values(&self) -> &[i32; 16] {
        &self.descriptor
    }
    pub fn options(&self) -> &ImportedOptions {
        &self.options
    }
    pub fn weapons(&self) -> &OwnedWeaponScheme {
        &self.weapons
    }
    pub fn teams(&self) -> &TeamImport {
        &self.teams
    }
    pub fn landscape(&self) -> &MissionLev {
        &self.landscape
    }

    pub fn overrides(&self) -> Result<MissionOverrides, String> {
        MissionOverrides::checked(self.descriptor)
    }
}
