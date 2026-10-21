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
