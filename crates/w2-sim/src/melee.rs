//! Melee rules for the normal hotseat actor and task owners.
//!
//! These rules operate on the caller's live collision enumeration. Health,
//! movement, terrain, inventory, provider state and random streams remain owned
//! by the existing match transaction.

mod action;
mod contact;
mod dragon_ball;
mod fire_punch;
mod instant;
mod kamikaze;
mod profile;
mod trail;

pub use action::{MeleeAction, MeleeControl, MeleePhase};
pub use contact::{
    ContactCandidate, ContactError, ContactHit, ContactReceipt, ContactSpec, MeleeContacts,
    visit_contacts,
};
pub use dragon_ball::{DragonBallPresentation, DragonBallTask};
pub use fire_punch::fire_punch_erase_position;
pub use instant::{BatProfile, ProdProfile, directed_impulse};
pub use kamikaze::{
    KamikazeAction, kamikaze_direction, kamikaze_entry_position, kamikaze_next_position,
};
pub use profile::{
    DragonBallProfile, FirePunchProfile, KamikazeProfile, MeleeProfile, MeleeProfileError,
};
pub use trail::MeleeTrail;

/// Canonical physical weapon identity, separate from task-class labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MeleeId {
    FirePunch = 13,
    DragonBall = 14,
    Kamikaze = 15,
    Prod = 16,
    BaseballBat = 28,
}

impl MeleeId {
    pub const ALL: [Self; 5] = [
        Self::FirePunch,
        Self::DragonBall,
        Self::Kamikaze,
        Self::Prod,
        Self::BaseballBat,
    ];

    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            13 => Some(Self::FirePunch),
            14 => Some(Self::DragonBall),
            15 => Some(Self::Kamikaze),
            16 => Some(Self::Prod),
            28 => Some(Self::BaseballBat),
            _ => None,
        }
    }

    pub const fn raw(self) -> u32 {
        self as u32
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FirePunch => "Fire Punch",
            Self::DragonBall => "Dragon Ball",
            Self::Kamikaze => "Kamikaze",
            Self::Prod => "Prod",
            Self::BaseballBat => "Baseball Bat",
        }
    }

    /// Initialized descriptor64/68/6c. The third word is a configurable
    /// parameter, not an immutable identity discriminator.
    pub const fn discriminators(self) -> [u32; 3] {
        match self {
            Self::FirePunch => [4, 1, 30],
            Self::DragonBall => [4, 3, 66],
            Self::Kamikaze => [4, 4, 500],
            Self::Prod => [4, 8, 0],
            Self::BaseballBat => [4, 2, 30],
        }
    }

    pub const fn factory_kind(self) -> [u32; 2] {
        let words = self.discriminators();
        [words[0], words[1]]
    }

    ///42cde0 initializes descriptor50 to1 for each of these five physical
    ///descriptors. It has no GAME/WEP override in the recovered settings map.
    pub const fn initial_actions(self) -> i32 {
        1
    }
}

#[cfg(test)]
mod tests;
