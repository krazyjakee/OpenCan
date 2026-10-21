//! Recovered kind-1/mode-1 firearms, consumed by the normal hotseat owner.
//!
//! Physical descriptor identity remains separate from labels and configured
//! shot counts. The caller owns the existing actor, terrain, health, inventory,
//! turn and random streams; this module never creates another match owner.

mod action;
mod contact;
mod prelude;
mod profile;
mod shot;
mod spread;

pub use action::{FirearmAction, FirearmControl, FirearmPhase};
pub use contact::{FirearmCandidate, FirearmRay, contact_distance, terrain_distance};
pub use prelude::{FirearmPrelude, FirearmSound};
pub use profile::{FirearmProfile, FirearmProfileError};
pub use shot::{
    FirearmContact, FirearmImpact, FirearmMiss, FirearmShot, FirearmShotReceipt, FirearmWorld,
    area_damage, fire_shot,
};
pub use spread::spread_phase;

/// The four checked physical descriptors, rather than four label aliases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum FirearmId {
    Shotgun = 9,
    Handgun = 10,
    Uzi = 11,
    Minigun = 12,
}

impl FirearmId {
    pub const ALL: [Self; 4] = [Self::Shotgun, Self::Handgun, Self::Uzi, Self::Minigun];

    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            9 => Some(Self::Shotgun),
            10 => Some(Self::Handgun),
            11 => Some(Self::Uzi),
            12 => Some(Self::Minigun),
            _ => None,
        }
    }

    pub const fn raw(self) -> u32 {
        self as u32
    }

    pub const fn kind(self) -> u32 {
        match self {
            Self::Shotgun => 5,
            Self::Handgun => 6,
            Self::Uzi => 1,
            Self::Minigun => 4,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Shotgun => "Shotgun",
            Self::Handgun => "Handgun",
            Self::Uzi => "Uzi",
            Self::Minigun => "Minigun",
        }
    }

    pub const fn discriminators(self) -> [u32; 3] {
        [1, self.kind(), 1]
    }
}

#[cfg(test)]
mod tests;
