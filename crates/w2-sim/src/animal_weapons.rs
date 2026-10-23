//! Animal-family state surrounding the shared body/registry transaction.
//!
//! Physical identities remain distinct even when the original copied their
//! descriptor template. This module owns no physics loop, clock or allocator.

mod contact;
mod control;
mod fuse;
mod launch;
mod movement;

pub use movement::{
    AnimalGait, AnimalMovementHost, AnimalWalkEnvironment, animal_flight_particle,
    animal_flight_velocity, animal_jump_velocity, animal_walk_delta,
};

pub use contact::{AnimalContactAction, animal_contact_action, animal_contact_motion};
pub use fuse::{AnimalFuseAction, AnimalFuseOutcome, advance_animal_fuse};
pub use launch::{
    AnimalHerdEffect, AnimalHerdStep, AnimalHerdWords, AnimalLaunchAdmission, AnimalLaunchInput,
    advance_animal_herd, animal_launch_admission, animal_launch_packet, confused_sheep_packet,
    herd_member_debits_stock,
};

pub use control::{
    AnimalPhase, AnimalRemoteIntent, AnimalState, FlightRetirement, Steering, animal_phase_marker,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimalId {
    Sheep,
    SuperSheep,
    SalvationArmy,
    ConfusedSheepStrike,
    MadCow,
    OldWoman,
    ClonedSheep,
}

impl AnimalId {
    pub const fn from_physical_id(value: u32) -> Option<Self> {
        match value {
            19 => Some(Self::Sheep),
            20 => Some(Self::SuperSheep),
            35 => Some(Self::SalvationArmy),
            39 => Some(Self::ConfusedSheepStrike),
            41 => Some(Self::MadCow),
            42 => Some(Self::OldWoman),
            43 => Some(Self::ClonedSheep),
            _ => None,
        }
    }

    pub const fn physical_id(self) -> u32 {
        match self {
            Self::Sheep => 19,
            Self::SuperSheep => 20,
            Self::SalvationArmy => 35,
            Self::ConfusedSheepStrike => 39,
            Self::MadCow => 41,
            Self::OldWoman => 42,
            Self::ClonedSheep => 43,
        }
    }

    pub const fn wep_row(self) -> Option<u8> {
        match self {
            Self::Sheep => Some(30),
            Self::SuperSheep => Some(36),
            Self::MadCow => Some(31),
            Self::OldWoman => Some(32),
            Self::SalvationArmy | Self::ConfusedSheepStrike | Self::ClonedSheep => None,
        }
    }

    /// Factory discriminators are identity facts, not eligibility or aliases.
    pub const fn dispatch(self) -> [u32; 3] {
        match self {
            Self::ConfusedSheepStrike => [3, 0, 508],
            Self::MadCow | Self::ClonedSheep => [2, 1, 2],
            _ => [2, 0, 2],
        }
    }
}

#[cfg(test)]
mod tests;
