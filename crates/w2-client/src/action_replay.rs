//! Bounded presentation of immutable accepted actions through the normal runtime.
//! This owner supplies no replay codec, physics, random stream or live commands.
mod driver;
mod history;
mod owner;
mod policy;
pub mod storage;

pub(crate) use driver::Playback;
pub(crate) use history::{ActionHistory, CompletedAction};
pub(crate) use owner::ActionReplayRuntime;
pub(crate) use owner::{ReplayClip, capture_origin};
pub use owner::{ReplayCommand, ReplaySpeed, ReplayStatus};
pub(crate) use policy::{ActionMetrics, ReplaySettings};

/// Client resource limits, independent of original auto-replay settings.
pub const MAX_PREPARED_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_ACTION_TICKS: u64 = 3_000;
pub const MAX_PREPARATION_TICKS: u64 = 1_000_000;
pub const MAX_TICKS_PER_PUMP: u32 = 64;
