//! Ordered class14 strike carriers from433150/4334a0/4335a0.
//!
//! The match owns registration, time, inventory and both random streams. This
//! family only visits an existing carrier and calls the borrowed payload host
//! synchronously; there is deliberately no local projectile queue or RNG.

use crate::ground_step::GroundPosition;

mod carrier;
mod launch;
mod sprite;

pub use carrier::{CarrierHost, CarrierProfile, CarrierState, CarrierVisit};
pub use launch::{StrikeLaunchInput, strike_launch_packet};
pub use sprite::StrikeSpriteState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeId {
    Air,
    Homing,
    Napalm,
    Mail,
    Mb,
    ConfusedSheep,
    Carpet,
    Donkey,
}

impl StrikeId {
    pub const ALL: [Self; 8] = [
        Self::Air,
        Self::Homing,
        Self::Napalm,
        Self::Mail,
        Self::Mb,
        Self::ConfusedSheep,
        Self::Carpet,
        Self::Donkey,
    ];

    pub const fn from_physical(raw: u32) -> Option<Self> {
        match raw {
            21 => Some(Self::Air),
            22 => Some(Self::Homing),
            23 => Some(Self::Napalm),
            24 => Some(Self::Mail),
            36 => Some(Self::Mb),
            39 => Some(Self::ConfusedSheep),
            40 => Some(Self::Carpet),
            44 => Some(Self::Donkey),
            _ => None,
        }
    }

    pub const fn physical(self) -> u32 {
        match self {
            Self::Air => 21,
            Self::Homing => 22,
            Self::Napalm => 23,
            Self::Mail => 24,
            Self::Mb => 36,
            Self::ConfusedSheep => 39,
            Self::Carpet => 40,
            Self::Donkey => 44,
        }
    }

    /// Complete descriptor64/68/6c words, never byte discriminators.
    pub const fn dispatch(self) -> [u32; 3] {
        [
            3,
            match self {
                Self::Napalm => 70,
                Self::Mail => 200,
                Self::Mb => 260,
                _ => 0,
            },
            match self {
                Self::Air => 500,
                Self::Homing => 499,
                Self::Napalm => 501,
                Self::Mail => 502,
                Self::ConfusedSheep => 508,
                Self::Carpet => 510,
                Self::Mb | Self::Donkey => 0,
            },
        ]
    }
}

/// The42cde0 final inventory pass clears every descriptor with full4c==0
/// when the retained raw LND scalar9dbc is nonzero. This is eligibility only:
/// it cannot supply stock, unlock a special or authorize a target by itself.
pub const fn environment_allows(raw_lnd_scalar: u32, descriptor_4c: u32) -> bool {
    raw_lnd_scalar == 0 || descriptor_4c != 0
}

///4334a0's packet for ordinary and special payload adapters. Physical39 uses
/// animal_weapons::confused_sheep_packet through its owning client adapter.
pub const fn payload_packet(
    mut parent: [u32; 11],
    position: GroundPosition,
    horizontal_percent: i32,
) -> [u32; 11] {
    parent[2] = position.x as u32;
    parent[3] = position.y as u32;
    parent[4] = horizontal_percent
        .wrapping_mul(parent[4] as i32)
        .wrapping_div(25) as u32;
    parent[5] = 0;
    parent[8] = 0;
    parent
}

#[cfg(test)]
mod tests;
