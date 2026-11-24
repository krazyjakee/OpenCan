//! Normal match's checked world-object options and crate payload producer.
//! This child borrows MatchCore authority; there is no private inventory, RNG,
//! physical sweep, turn controller or filesystem access during collection.

mod normal_drop;
mod normal_points;
mod normal_registration;
mod presentation;
mod resources;
mod settings;
mod state;
pub use normal_registration::WorldDropNotice;
pub(in crate::hotseat_match::engine) use normal_registration::{
    controller_drop, controller_forced,
};
mod anonymous;
mod normal_crate;
mod normal_events;
pub(in crate::hotseat_match::engine) use anonymous::{
    settings as breakup_settings, visit as visit_breakup_sheep,
};
pub(in crate::hotseat_match::engine) use normal_crate::{contact_sound, normal_crate_physics};
pub(in crate::hotseat_match::engine) use normal_events::{receive_crate_contact, visit_crate};
mod normal_pickup;
pub use normal_pickup::WorldPickupNotice;
pub(in crate::hotseat_match::engine) use normal_pickup::{actor_pickup, animal_pickup};
mod contacts;
mod initial;
mod oil;
pub(in crate::hotseat_match::engine) use contacts::{WorldContactView, worm_obstacles};
pub(in crate::hotseat_match::engine) use initial::geometry_body as query_body;
pub(in crate::hotseat_match) use initial::{PreparedWorld, WorldMatchState};
pub use oil::WorldWaterEffect;
pub(in crate::hotseat_match::engine) use oil::{receive_oil_contact, visit_oil};
pub(in crate::hotseat_match) use presentation::world_render_words_at_rank;
pub(in crate::hotseat_match) use resources::{
    DRY_SPRITES, WATER_SPRITES, WorldFootprint, WorldFootprints,
};
pub(in crate::hotseat_match) use settings::{CrateCatalog, WorldObjectOptions};
pub(in crate::hotseat_match) use state::{WorldObjectState, WorldRegistryState};

fn physically_active_f0(body: &w2_sim::hotseat_match::BallisticBody) -> bool {
    body.velocity.x != 0 || body.velocity.y != 0 || body.active_force != 0 || body.wet_word != 0
}

fn refresh_rank_and_activity(
    fire: &mut super::fire_host::NormalFireContext<'_, '_>,
    active: &mut super::MatchProjectile,
    activity: &mut super::placed_host::RegistryActivity,
    slot: usize,
    position: w2_sim::ground_step::GroundPosition,
) -> Result<(), String> {
    fire.journal
        .promote_entity(super::common_registry::RegistryEntity::Projectile {
            slot: slot as u16,
            order: active.order,
        })?;
    let old = active.physical_rank;
    if old != 0 {
        for entry in fire.projectiles.iter_mut().flatten() {
            if entry.order != active.order && entry.physical_rank < old {
                entry.physical_rank = entry.physical_rank.wrapping_add(1);
            }
        }
        active.physical_rank = 0;
    }
    let region = &mut activity.focus[12];
    if region[0] == 0 {
        *region = [
            1,
            position.x as u32,
            position.y as u32,
            position.x as u32,
            position.y as u32,
        ];
    } else {
        region[1] = (region[1] as i32).min(position.x) as u32;
        region[2] = (region[2] as i32).min(position.y) as u32;
        region[3] = (region[3] as i32).max(position.x) as u32;
        region[4] = (region[4] as i32).max(position.y) as u32;
    }
    activity.pending_278 = 12;
    Ok(())
}

fn draw_113c(
    services: &mut w2_sim::worm_movement::MovementMatchServices<
        '_,
        { w2_sim::hotseat_match::MATCH_WORMS },
    >,
) -> u32 {
    services
        .with_random(|random| {
            Ok::<_, String>(random.next_u32(w2_sim::random::GameRandomStream::State113c))
        })
        .expect("infallible selected world-effect draw")
}

fn record_water_effect(
    water: &mut Vec<WorldWaterEffect>,
    slot: usize,
    appearance: u64,
    position: w2_sim::ground_step::GroundPosition,
    count: u32,
) {
    if water.len() < super::request_journal::MAX_PRESENTATION_RECEIPTS {
        water.push(WorldWaterEffect {
            slot: super::projectile_key(slot),
            appearance,
            position,
            count,
        });
    }
}

fn remove_world_object(
    projectiles: &mut super::ProjectilePool,
    active: &mut super::MatchProjectile,
) {
    active.body.removed = true;
    let rank = active.physical_rank;
    for entry in projectiles.iter_mut().flatten() {
        if entry.order != active.order && entry.physical_rank > rank {
            entry.physical_rank = entry.physical_rank.wrapping_sub(1);
        }
    }
}
