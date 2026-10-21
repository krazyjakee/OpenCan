//! Fixed-step timing for the supported ordinary reload-one profile.
//!
//! This does not reproduce the original outer clock's base-event paths, menu
//! work or speed/reload-four profile.

use std::time::Duration;

/// Recovered ordinary accepted-drain interval: 20 ms at reload one.
pub const STEP_INTERVAL: Duration = Duration::from_millis(20);
/// Recovered wrapper bounds work to twelve base intervals per invocation.
pub const MAX_STEPS_PER_PUMP: u8 = 12;
