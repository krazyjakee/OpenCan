//! Seeded world-object producers consumed by the normal match owner.
//!
//! World placement is distinct from weapon deployment. Shared mine behavior
//! remains in `placed_explosives`; this module owns its independent producer,
//! crate selection and retained world-object lifecycle.

mod bodies;
mod breakup;
mod crate_lifecycle;
mod drops;
mod forced;
mod initial;
mod oil_lifecycle;
mod pickup;
mod points;
mod position;
mod selection;
pub use breakup::{CrateBreakupHost, CrateDirectionBag, emit_crate_breakup};
pub use points::{CratePointHost, CrateTerrainPoints, TerrainPoint, crate_terrain_points};

pub use bodies::{
    WorldBodyError, WorldConstructionGeometry, WorldPhysicalInit, crate_body, initial_mine_body,
    oil_drum_body, slope_phase,
};
pub use crate_lifecycle::{CrateState, CrateUpdateHost, advance_crate};
pub use drops::{
    CrateContents, CrateDropContext, CrateDropError, CrateDropHost, CrateDropOutcome,
    CrateDropSettings, CrateDropState, CrateHealthBag, drop_turn_crate,
};
pub use forced::{ForcedCrateHost, ForcedCrateState, SpecialCrateBag, advance_forced_crates};
pub use initial::{
    InitialHazard, InitialHazardHost, InitialHazardKind, InitialHazardOptions,
    spawn_initial_hazards,
};
pub use oil_lifecycle::{OilDrumState, OilDrumUpdateHost, advance_oil_drum};
pub use pickup::{
    CrateBoobyBag, CratePickupCandidate, CratePickupError, CratePickupHost, CratePickupNotice,
    CratePickupOutcome, collect_crate,
};
pub use position::{CratePosition, position_crate, random_crate_position};
pub use selection::{
    CRATE_PRIORITY_FLAGS, CrateCandidateError, CrateCandidateInputs, CrateCandidates, CrateChoice,
};

#[cfg(test)]
mod tests;
