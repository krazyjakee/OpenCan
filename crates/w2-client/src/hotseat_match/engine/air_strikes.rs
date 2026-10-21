//! Strike58 family and borrowed normal-match consumers.
//!
//! The common engine owns the one task registry, actors, services, terrain,
//! inventory, input and replay. These children own carrier/control semantics.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::air_strikes::{CarrierProfile, StrikeId};
use w2_sim::cluster_weapons::{ClusterTrailProfile, RemoteSelector};
use w2_sim::homing_weapons::HomingProfile;
use w2_sim::hotseat_match::{BallisticProfile, ProjectileContactState};

use super::animals::{ConfusedSheepPayloadSettings, confused_sheep_payload};
use super::clusters::ClusterProjectileSettings;
use super::special_weapons::{SpecialStrikePayload, prepare_strike_payload};

mod actor;
mod carrier;
mod contact;
mod payload;
pub(in crate::hotseat_match) mod presentation;
pub(in crate::hotseat_match) mod resources;
mod settings;
mod visual;

pub(in crate::hotseat_match::engine) use actor::{NormalStrikeActor, StrikeAdmission};
pub(in crate::hotseat_match::engine) use carrier::{NormalStrikeCarrier, NormalStrikeWorld};
pub(in crate::hotseat_match::engine) use contact::{NormalStrikeContact, StrikeContactEvent};
pub(in crate::hotseat_match) use payload::StrikeVisual;
pub(in crate::hotseat_match) use settings::prepare;
pub(in crate::hotseat_match) use visual::StrikeRenderCache;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct StrikeSettings {
    pub id: StrikeId,
    pub descriptor_4c: u32,
    pub selection_word: u8,
    pub retreat_ms: i32,
    pub carrier: CarrierProfile,
    pub payload: StrikePayload,
}

/// Profiles36/39/44 remain their owners' exact types. In particular39 does
/// not become a walking Sheep and no special gets positive inventory here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum StrikePayload {
    Ordinary(OrdinaryStrikePayload),
    Sheep(ConfusedSheepPayloadSettings),
    Special(SpecialStrikePayload),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct OrdinaryStrikePayload {
    pub footprint_selector: u32,
    pub projectile: ClusterProjectileSettings,
    pub contact: Option<ProjectileContactState>,
    pub contact_power: i32,
    pub contact_variation: i32,
    pub contact_impulse: i32,
    pub contact_cue: u32,
    pub sprite: u32,
    pub sprite_kind: u32,
    pub extra_sprite: u32,
    pub trail_lifetime_percent: i32,
    pub trail: ClusterTrailProfile,
    pub fire: Option<w2_sim::fire_hazards::PetrolFire>,
}
