//! Bungee, Parachute and Teleport operations for the existing actor owner.
//!
//! The enclosing fixed physical actor visit supplies movement, collision,
//! provider state, inventory and RNG. This module creates none of those owners.

mod attached_teleport;
mod bungee;
pub mod constraint;
mod control;
mod detach;
mod teleport;
mod world;

pub use attached_teleport::{
    AttachedTeleportCell, AttachedTeleportHost, AttachedTeleportOutcome, AttachedToolCell,
    AttachedToolHost, AttachedToolOutcome, use_attached_teleport, use_attached_tool,
};
pub use bungee::{
    BungeeActivation, BungeeState, HangPrincipal, activate_bungee_retained, hang_principal,
    visit_bungee_retained,
};
pub use control::{
    MobilityModeCoefficients, ParachuteGate, TeleportBefore, mode_coefficients,
    parachute_control_impulse, parachute_opening_requested, parachute_should_close,
};
pub use detach::{MobilityDetachOutcome, MobilityDetachWorld, detach_mobility};
pub use teleport::{TeleportState, TeleportVisit, teleport_draw_phase, visit_teleport_retained};
pub use world::{BungeeStateWorld, MobilityView, MobilityWorld, TeleportStateWorld};

/// Physical GAME selectors. These are independent of WEP row ordinals and of
/// the shared factory's common-finalization branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MobilityId {
    Bungee = 30,
    Parachute = 31,
    Teleport = 32,
}

impl MobilityId {
    pub const ALL: [Self; 3] = [Self::Bungee, Self::Parachute, Self::Teleport];

    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            30 => Some(Self::Bungee),
            31 => Some(Self::Parachute),
            32 => Some(Self::Teleport),
            _ => None,
        }
    }

    pub const fn raw(self) -> u32 {
        self as u32
    }

    pub const fn wep_row(self) -> usize {
        match self {
            Self::Bungee => 28,
            Self::Parachute => 29,
            Self::Teleport => 26,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bungee => "Bungee",
            Self::Parachute => "Parachute",
            Self::Teleport => "Teleport",
        }
    }

    pub const fn factory_kind(self) -> [u32; 2] {
        match self {
            Self::Bungee => [4, 6],
            Self::Parachute => [4, 12],
            Self::Teleport => [4, 10],
        }
    }

    /// Descriptor50 is initialized to1 for these three entries by42cde0.
    /// There is no recovered GAME/WEP override of that word.
    pub const fn initial_actions(self) -> i32 {
        1
    }
}
