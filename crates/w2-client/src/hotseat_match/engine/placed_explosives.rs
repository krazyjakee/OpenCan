//! Checked55 descriptors for the sole normal match entity/event owner.
//! The parent adopts these fields; this child creates no second match registry.
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::hotseat_match::BallisticProfile;
use w2_sim::placed_explosives::{MineProfile, PlacedFamily, SharedFusePolicy};

mod normal_actor;
mod normal_attached;
mod normal_drop;
mod normal_mine;
pub(in crate::hotseat_match::engine) use normal_attached::normal_attached_placed_fire;
mod presentation;
pub(in crate::hotseat_match::engine) use normal_actor::{
    PlacedControlOutcome, normal_actor_begin, normal_actor_control,
};
pub(in crate::hotseat_match::engine) use normal_drop::{
    NormalDropContext, normal_airborne_drop, normal_deploy_class2,
};
pub(in crate::hotseat_match::engine) use normal_mine::{
    NormalMineContext, normal_mine_event, normal_mine_physics,
};
pub(in crate::hotseat_match) use presentation::placed_render_words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SharedExplosiveProfile {
    pub ballistic: BallisticProfile,
    pub body_mode: u32,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub fuse_policy: SharedFusePolicy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum PlacedBodyProfile {
    Shared(SharedExplosiveProfile),
    Mine(MineProfile),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PlacedSettings {
    pub family: PlacedFamily,
    pub body: PlacedBodyProfile,
    pub manual_actions: i32,
    pub retire_ms: i32,
    /// Mine+74 is its arming timer, not a charging-power field.
    pub shared_fixed_power_percent: Option<i32>,
}

/// Apply only actual GAME overrides to constants established by42cde0.
/// Dynamite's WEP row15, Mine16, Holy5 and Ming17 do not identify physical IDs.
///Ming returns ONLY its primary deployment/body; #59 consumes its fragments.
pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<PlacedSettings, String> {
    let family = PlacedFamily::from_raw(id.value())
        .ok_or("The selected physical descriptor is not a placed explosive.")?;
    if settings.discriminators(id) != family.discriminators() {
        return Err("The placed explosive uses an unsupported descriptor dispatch.".to_owned());
    }
    let selector = id.value() as u8;
    let value = |offset, initialized| {
        settings
            .value(WeaponSettingTarget::Descriptor { selector, offset })
            .unwrap_or(initialized) as i32
    };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor { selector, offset })
            .map(|word| word as i32)
            .ok_or_else(|| format!("The placed explosive is missing GAME setting {offset:#x}."))
    };
    let body = if family == PlacedFamily::DeployableMine {
        PlacedBodyProfile::Mine(MineProfile {
            trigger_radius: value(0x70, 48),
            arming_ms: required(0x74)?,
            proximity_mask: value(0x78, 0x1e00) as u32,
            fuse_ms: value(0x7c, 3000),
            retained_y_bias: required(0x80)?,
            retained_impulse: required(0x84)?,
            blast_power: required(0x88)?,
            retained_variation: value(0x8c, 0),
        })
    } else {
        let holy = family == PlacedFamily::HolyGrenade;
        let impact = value(0x7c, if holy { 0 } else { 0x200000 }) as u32;
        PlacedBodyProfile::Shared(SharedExplosiveProfile {
            ballistic: BallisticProfile {
                force_velocity_percent: value(0xac, 100),
                force_wind_percent: if holy {
                    required(0xb0)?
                } else {
                    value(0xb0, 0)
                },
                force_random_percent: value(0xb4, 0),
                force_gravity_percent: value(0xb8, 100),
                bounce_percent: value(0xe0, 30),
                friction_percent: value(0xe4, if holy { 100 } else { 0 }),
                collision_mask: impact
                    | value(0xdc, if holy { 0x1e44e00 } else { 0xe44e00 }) as u32,
                impact_detonation_mask: impact,
                primary_fuse_ms: required(0xc0)?,
                secondary_fuse_ms: value(0xd0, if holy { 1800 } else { 0 }),
                late_fuse_notice: value(0x78, 1) != 0,
            },
            body_mode: value(0xd8, 3) as u32,
            blast_power: required(0x88)?,
            blast_variation_percent: value(0x8c, 0),
            impulse_percent: required(0x84)?,
            blast_y_offset_percent: required(0x80)?,
            fuse_policy: SharedFusePolicy {
                secondary_requires_stop: value(0xc8, u32::from(holy)) as u32,
            },
        })
    };
    Ok(PlacedSettings {
        family,
        body,
        manual_actions: value(0x50, 1),
        retire_ms: required(0x58)?,
        shared_fixed_power_percent: if family == PlacedFamily::DeployableMine {
            None
        } else {
            Some(value(
                0x74,
                if matches!(family, PlacedFamily::Dynamite | PlacedFamily::MingVase) {
                    5
                } else {
                    0
                },
            ))
        },
    })
}
