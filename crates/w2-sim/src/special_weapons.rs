//! Special-weapon rules consumed by the ordinary match transaction.
//!
//! Physical IDs remain independent from labels, WEP rows and copied templates.
//! This module owns neither inventory, a registry, a tick nor random streams.

mod donkey;
mod eligibility;
mod ids;
mod nuclear;

pub use donkey::{DonkeyContactBlast, DonkeyContactProfile};
pub use eligibility::{SpecialPoolEntry, is_special_category, special_pool_entry};
pub use ids::SpecialId;
pub use nuclear::{
    Nuclear73Host, NuclearAdmission, NuclearDispatch, NuclearEntryHost, NuclearHost,
    advance_nuclear73, dispatch_nuclear, enter_nuclear73,
};

#[cfg(test)]
mod tests;
