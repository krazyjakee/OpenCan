//! Cluster-family rules surrounding the shared projectile and blast consumers.
//!
//! These rules own neither a projectile registry nor a simulation clock. The
//! enclosing match supplies its transaction, terrain, constructors and random
//! streams. In particular a failed constructor is completed synchronously
//! before the next fragment's packet is drawn.

mod crater;
mod fragmentation;
mod remote;
mod trails;

pub use crater::{ClusterCraterPlan, ClusterCraterSurface, CraterBank, CraterSurfaceError};
pub use fragmentation::{ChildConstruction, FragmentHost, Fragmentation, FragmentationOutcome};
pub use remote::{RemoteEffect, RemoteSelector, accept_remote_event};
pub use trails::{
    ClusterTrailEmission, ClusterTrailProfile, ClusterTrailState, ProjectileMotionTrail,
    common_primary_trail, common_trail,
};

/// Physical dispatch identities, independent of the WEP row and body class9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterFamily {
    ClusterBomb,
    Banana,
    HomingCluster,
    SuperBanana,
}

impl ClusterFamily {
    pub const fn from_physical_id(id: u8) -> Option<Self> {
        match id {
            6 => Some(Self::ClusterBomb),
            7 => Some(Self::Banana),
            8 => Some(Self::HomingCluster),
            33 => Some(Self::SuperBanana),
            _ => None,
        }
    }

    pub const fn physical_id(self) -> u8 {
        match self {
            Self::ClusterBomb => 6,
            Self::Banana => 7,
            Self::HomingCluster => 8,
            Self::SuperBanana => 33,
        }
    }

    pub const fn scheme_row(self) -> u8 {
        match self {
            Self::ClusterBomb => 3,
            Self::Banana => 4,
            Self::HomingCluster => 6,
            Self::SuperBanana => 37,
        }
    }

    /// The parent remains mode3 even when the children use mode2 steering.
    pub const fn child_body_mode(self) -> u32 {
        if matches!(self, Self::HomingCluster) {
            2
        } else {
            3
        }
    }

    /// Both Super Banana descriptors carry selector1; no cluster fuse jitter
    /// is introduced by a remote press. Selector2 belongs to a distinct
    /// descriptor behavior and is handled explicitly by the remote leaf.
    pub const fn remote_selector(self) -> RemoteSelector {
        if matches!(self, Self::SuperBanana) {
            RemoteSelector::Detonate
        } else {
            RemoteSelector::None
        }
    }

    pub const fn needs_world_target(self) -> bool {
        matches!(self, Self::HomingCluster)
    }

    /// Fixed symbolic a0/a8 (parent) and154/15c (child), not WEP row numbers.
    pub const fn trail_profile(self, secondary: bool) -> ClusterTrailProfile {
        ClusterTrailProfile {
            dry_rate: if secondary && matches!(self, Self::ClusterBomb | Self::HomingCluster) {
                20
            } else {
                0
            },
            wet_rate: 50,
        }
    }
}

#[cfg(test)]
mod tests;
