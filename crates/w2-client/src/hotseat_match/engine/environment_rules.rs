//! Environmental family consumers borrowing the normal staged match owner.
//!
//! MatchCore stages the retained rules alongside its existing movement owner.
//! Requests430/431 and progression borrow that transaction's terrain, health,
//! roster and random streams. No rendering time or second water plane exists.

pub(in crate::hotseat_match) use super::common_registry as registry;
mod configuration;
mod health;
mod health_bars;
mod round;
pub(in crate::hotseat_match::engine) use health_bars::advance_health_bars;
mod normal_host;
mod progression;
mod scene_tasks;
mod terrain;
mod wind;
pub(in crate::hotseat_match) use scene_tasks::{SceneTaskKind, SceneTasks};
mod nuclear_host;
pub(in crate::hotseat_match) use normal_host::EnvironmentController;
pub use normal_host::EnvironmentNotice;
pub(in crate::hotseat_match::engine) use normal_host::NormalEnvironmentHost;
pub(in crate::hotseat_match::engine) use nuclear_host::NormalNuclearContext;

pub(in crate::hotseat_match) use configuration::EnvironmentOptions;
pub(in crate::hotseat_match::engine) use health::reduce_registered_energy_419;
pub(in crate::hotseat_match::engine) use progression::NormalEnvironmentProgress;
pub(in crate::hotseat_match::engine) use round::NormalRoundEnvironment;
pub(in crate::hotseat_match::engine) use wind::NormalWindEnvironment;

///Exact decimal100 registration from the accepted4496e0 collector. A positive
///47 inventory must prepare this actual pose before Start, never at Fire.
pub(in crate::hotseat_match) const NUCLEAR_SPRITES: &[(u32, &str)] =
    &[(100, r"data\spr\wnukelk.spr")];
