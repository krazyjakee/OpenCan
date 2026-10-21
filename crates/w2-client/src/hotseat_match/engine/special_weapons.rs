//! Checked special profiles and their borrowed normal-owner consumers.
//!
//! Shared registration, stock, input, physical/task storage and canonical fields
//! stay in the existing match. Family adapters live in this module's children.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::GameWeaponSettings;
use w2_sim::cluster_weapons::Fragmentation;

use super::clusters::ClusterProjectileSettings;

mod contact;
mod fragments;
mod installed;
mod magic_bullet;
mod ming_vase;
mod normal_contact;
mod nuclear;
pub(in crate::hotseat_match) mod resources;
mod settings;
mod strike_payload;
mod visual;

pub(in crate::hotseat_match) use installed::prepare_match_weapon;
pub(in crate::hotseat_match::engine) use normal_contact::ming_contact;
use settings::Settings;
pub(in crate::hotseat_match) use visual::projectile_visual;
pub(in crate::hotseat_match) use visual::render_words;

pub(in crate::hotseat_match::engine) use contact::{DonkeyContactEvent, NormalDonkeyContact};
pub(in crate::hotseat_match::engine) use fragments::emit_ming_fragments;
pub(in crate::hotseat_match::engine) use nuclear::NormalNuclearActor;
pub(in crate::hotseat_match) use nuclear::{NuclearSettings, prepare_nuclear};
pub(in crate::hotseat_match) use strike_payload::{SpecialStrikePayload, prepare_strike_payload};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SpecialProjectileSettings {
    pub primary: ClusterProjectileSettings,
    pub secondary: Option<ClusterProjectileSettings>,
    pub fragmentation: Option<Fragmentation>,
    pub fixed_power_percent: i32,
    pub actions: i32,
    pub retreat_ms: i32,
}

pub(in crate::hotseat_match) fn prepare_projectile(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<SpecialProjectileSettings, String> {
    match id.value() {
        38 => ming_vase::prepare(settings, id),
        48 => magic_bullet::prepare(settings, id),
        _ => Err("The selected descriptor is not a Ming Vase or Magic Bullet.".to_owned()),
    }
}
