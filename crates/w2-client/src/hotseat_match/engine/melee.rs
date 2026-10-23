//! Melee stages called inside the normal match transaction.
//!
//! ROOT supplies the immediate authoritative contact adapter at the firing
//! actor's visit. This child owns weapon behavior; it has no tick loop, health,
//! movement controller, inventory or random generator of its own.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::melee::{ContactReceipt, MeleeContacts, MeleeId, MeleeProfile, visit_contacts};
use w2_sim::worm_movement::PreparedControl;

/// Prepare the actual checked physical descriptor after GAME/WEP overrides.
/// The common configuration owner retains descriptor50 action count and58
/// signed retirement policy alongside its existing inventory/turn fields.
pub(in crate::hotseat_match) fn profile(
    settings: &GameWeaponSettings,
    raw: u32,
) -> Result<MeleeProfile, String> {
    let melee = MeleeId::from_raw(raw).ok_or("The selected physical ID is not a melee weapon.")?;
    let id = GameWeaponId::new(raw).expect("checked canonical melee descriptor");
    let value = |offset, initialized: i32| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|word| word as i32)
            .unwrap_or(initialized)
    };
    let mut profile = MeleeProfile::initialized(melee);
    match &mut profile {
        MeleeProfile::FirePunch(p) => {
            p.damage = value(0x6c, p.damage);
            p.angle_degrees = value(0x70, p.angle_degrees);
            p.strength = value(0x74, p.strength);
            p.jump_percent = value(0x78, p.jump_percent);
        }
        MeleeProfile::DragonBall(p) => {
            p.damage = value(0x78, p.damage);
            //409e80 copies7c to task94 (angle),80 to task98 (strength).
            p.angle_degrees = value(0x7c, p.angle_degrees);
            p.strength = value(0x80, p.strength);
            p.active_ms = value(0x84, p.active_ms);
        }
        MeleeProfile::Kamikaze(p) => {
            p.dig_ms = value(0x6c, p.dig_ms);
            p.blast_power = value(0x70, p.blast_power);
            p.damage = value(0x78, p.damage);
            p.strength = value(0x7c, p.strength);
            p.angle_degrees = value(0x80, p.angle_degrees);
        }
        MeleeProfile::Prod(p) => {
            p.damage = value(0x6c, p.damage);
            p.strength = value(0x70, p.strength);
            p.angle_degrees = value(0x74, p.angle_degrees);
        }
        MeleeProfile::BaseballBat(p) => {
            p.damage = value(0x6c, p.damage);
            p.strength = value(0x70, p.strength);
        }
    }
    if settings
        .value(WeaponSettingTarget::Delay {
            selector: raw as u8,
        })
        .is_none()
    {
        return Err(format!(
            "{} is missing its initial inventory delay setting.",
            melee.label()
        ));
    }
    let discriminators = settings.discriminators(id);
    profile
        .checked([discriminators[0], discriminators[1]])
        .map_err(|error| {
            format!(
                "{} has an unsupported melee setting: {error:?}. Previous setup retained.",
                melee.label()
            )
        })
}

/// Execute the factory's immediate Prod/Bat branch against the same prepared
/// source actor used by ordinary input. The containing transaction commits
/// ammunition/action completion only after this synchronous operation succeeds.
pub(super) fn fire_instant<W: MeleeContacts>(
    world: &mut W,
    source: u32,
    actor: &PreparedControl,
    profile: MeleeProfile,
    packet: [i32; 11],
) -> Result<ContactReceipt, String>
where
    W::Error: core::fmt::Display,
{
    let words = actor.words();
    let facing = words.body.contact.word_1a0 as i32;
    //424e80 and425275 read the prepared packet, including its pre-424 origin.
    let position = [packet[2], packet[3]];
    let spec = match profile {
        MeleeProfile::Prod(profile) => profile.contact(position, facing),
        MeleeProfile::BaseballBat(profile) => {
            profile.contact(position, facing, [packet[4], packet[5]])
        }
        _ => return Err("This melee action requires its actor or task visit.".to_owned()),
    }
    .map_err(|error| format!("Melee contact geometry is unavailable: {error:?}"))?;
    visit_contacts(world, source, spec)
        .map_err(|error| format!("Melee contact transaction failed: {error}"))
}

mod world;
pub(in crate::hotseat_match) use world::{ActorVisit, MeleeActorView, MeleeEnvironment, MeleeMask};
pub(in crate::hotseat_match::engine) use world::{enter_actor, visit_actor, visit_dragon_ball};

mod normal_world;
pub(super) use normal_world::{normal_actor_control, normal_airborne_kamikaze, normal_task_visit};
