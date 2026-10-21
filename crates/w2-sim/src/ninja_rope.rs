//! Recovered Ninja Rope actor operations, using the existing movement owner.
//!
//! This child owns no clock, collision raster, physical registry or random
//! stream. Attachment and swing are separate from the proved421f70 entry.

mod aim;
mod attached;
mod attached_throw;
mod control;
mod detach;
mod entry;
mod flight;
mod physics;
mod steering;

pub use aim::{RopeAimPlan, prepare_aim};
pub use attached::{AttachedFireHost, AttachedFireOutcome, AttachedFireWords, attached_fire};
pub use attached_throw::{Class1ThrowField, Class1ThrowHost, throw_attached_class1};
pub use control::{RopeControlHost, RopeControlWords, begin_rope_use, repeat_swing_shot};
pub use detach::{RopeDetachHost, RopeDetachOutcome, detach_rope};
pub use entry::{
    RopeAirborneHost, RopeEntryHost, RopeEntryInput, RopeField, RopeWords, enter_rope,
    refire_airborne,
};
pub use flight::{
    RopeActorView, RopeFlightOutcome, RopeFlightWorld, RopeUseWords, advance_flying_head,
};
pub use physics::{
    RopeAttachedContactHost, RopeSweepWorld, attached_base_velocity, attached_contact,
    attached_sweep, finish_attached_motion,
};
pub use steering::{HangInputs, HangSteeringWorld, control_hang, steer_hang};

pub const PHYSICAL_ID: u32 = 29;
pub const DISCRIMINATORS: [u32; 3] = [4, 5, 0];
pub const ACTOR_MODE: u32 = 0x70;
pub const ENTRY_RESOURCE: u32 = 0x171;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod class2_drop_tests;
