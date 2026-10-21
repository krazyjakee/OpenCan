//! Digging tools and construction at the existing match actor visit.
//!
//! Physical weapon IDs are separate from task classes. The caller retains the
//! actor, inventory, terrain planes, random streams and transaction boundary.

mod action;
mod aim;
mod dig;
mod exit;
mod girder;
mod profile;
mod target;
mod world;

pub use action::{TerrainToolAction, TerrainToolControl, TerrainToolPhase};
pub use dig::{DigMask, DigState, drill_cuts, drill_sample};
pub use exit::{TorchExitWorld, exit_torch};
pub use girder::{
    GirderAdmissionWorld, GirderPlacement, GirderVariant, GirderWorld, admit_girder,
    clamp_girder_cursor, place_girder,
};
pub use profile::{DigProfile, TerrainToolProfile, TerrainToolProfileError};
pub use target::TerrainToolTarget;
pub use world::{DigActorView, DigVisit, TerrainToolWorld, enter_digging, visit_digging};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum TerrainToolId {
    BlowTorch = 25,
    PneumaticDrill = 26,
    Girder = 27,
}

impl TerrainToolId {
    pub const ALL: [Self; 3] = [Self::BlowTorch, Self::PneumaticDrill, Self::Girder];

    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            25 => Some(Self::BlowTorch),
            26 => Some(Self::PneumaticDrill),
            27 => Some(Self::Girder),
            _ => None,
        }
    }

    pub const fn raw(self) -> u32 {
        self as u32
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::BlowTorch => "Blow Torch",
            Self::PneumaticDrill => "Pneumatic Drill",
            Self::Girder => "Girder",
        }
    }

    pub const fn factory_kind(self) -> [u32; 2] {
        [
            4,
            match self {
                Self::BlowTorch => 11,
                Self::PneumaticDrill => 7,
                Self::Girder => 16,
            },
        ]
    }

    pub const fn actor_mode(self) -> Option<u32> {
        match self {
            Self::BlowTorch => Some(0x71),
            Self::PneumaticDrill => Some(0x6e),
            Self::Girder => None,
        }
    }

    ///42cde0 descriptor50 initializers; none has a GAME/WEP override.
    pub const fn initial_actions(self) -> i32 {
        1
    }

    ///4238f0 selected aiming resources. Entry/dig resources are distinct.
    pub const fn aim_resource(self) -> u32 {
        match self {
            Self::BlowTorch => 0x70,
            Self::PneumaticDrill => 0x90,
            Self::Girder => 0x5e,
        }
    }
}

#[cfg(test)]
mod tests;
