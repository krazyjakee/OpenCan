//! Named placed-explosive rules for the existing physical/event owner.
//!
//! This module owns no clock, registry, terrain, actor, inventory or random
//! generator. Callers stage these rules with their existing match transaction.

mod airborne;
mod deployment;
mod mine;
mod mine_body;
mod proximity;
mod shared;

pub use airborne::{
    Class2DropHost, Class2DropWords, CurrentClass2DropHost, deploy_class2, deploy_current_class2,
    drop_class2,
};
pub use deployment::{DeploymentInput, deployment_charge, deployment_packet};
pub use mine::{MineDudDeck, MineEnvironment, MineEvent, MineHost, MineProfile, MineState};
pub use mine_body::{MineBodyInit, mine_body};
pub use proximity::{MineCandidate, mine_proximity};
pub use shared::{FuseAdvance, SharedFusePolicy, advance_shared_fuses};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacedFamily {
    Dynamite,
    DeployableMine,
    HolyGrenade,
    ///Primary class2 deployment only; fragmentation and special eligibility
    ///remain owned by the special-family consumer (#59).
    MingVase,
}

impl PlacedFamily {
    /// Physical GAME selectors, distinct from WEP row and class labels.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            17 => Some(Self::Dynamite),
            18 => Some(Self::DeployableMine),
            34 => Some(Self::HolyGrenade),
            38 => Some(Self::MingVase),
            _ => None,
        }
    }

    pub const fn physical_id(self) -> u32 {
        match self {
            Self::Dynamite => 17,
            Self::DeployableMine => 18,
            Self::HolyGrenade => 34,
            Self::MingVase => 38,
        }
    }

    pub const fn discriminators(self) -> [u32; 3] {
        match self {
            Self::Dynamite | Self::MingVase => [2, 0, 2],
            Self::DeployableMine => [2, 0, 1],
            Self::HolyGrenade => [1, 2, 2],
        }
    }
}

#[cfg(test)]
mod tests;
