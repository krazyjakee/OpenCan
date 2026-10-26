//! Bounded, transport-independent session and lockstep protocol.
//!
//! The embedding transport supplies authenticated connection identities. This
//! crate opens no socket, reads no clock/assets and never advances simulation.
#![no_std]
extern crate alloc;

pub mod chat;
mod codec;
mod config;
mod coordinator;
mod integrity;
pub mod lobby;
pub use codec::Message;
pub use config::*;
pub use coordinator::*;
pub use integrity::*;
pub use w2_sim::{TickCommand, TickIndex};

/// Version 2 adds hash reports, desynchronization control and recovery;
/// version 3 adds the PlayerUnavailable end reason; version 4 adds chat;
/// version 5 changes the lobby's admission messages (#144) and adds players'
/// own teams (#142) and the custom-terrain Setup recipe (#146); version 6
/// adds players' Nation and the waiting-for-players list (#182); version 8
/// lets players send frames ahead of the first open tick; version 9 adds the
/// Victories Required series target to the lobby policy and the session
/// offer, and the lobby's series-continues flag (#33); version 10 sends
/// lockstep frames compactly and tick batches without the frames they
/// deliver, which every peer already holds (#80); version 11 places a
/// player's input in the earliest tick the host has not ordered and adds the
/// host's pacing report (#85).
pub const PROTOCOL_VERSION: u16 = 11;
/// The most ticks of input delay a session may configure.
pub const MAX_INPUT_DELAY: u8 = 8;
pub const MAX_PEERS: usize = 8;
pub const MAX_TEAMS: usize = 6;
pub const MAX_ASSETS: usize = 32;
pub const MAX_ACTION_BYTES: usize = 17;
pub const MAX_ACTIONS: usize = 8;
pub const FUTURE_TICKS: u64 = 32;
pub const MAX_FRAME_BYTES: usize = 16 * 1024;
/// Victories Required: the original Setup slider admits 1 to 9 round wins
/// (frontend149 slider 1034); 2 is the original default.
pub const MIN_VICTORIES: u8 = 1;
pub const MAX_VICTORIES: u8 = 9;
pub const DEFAULT_VICTORIES: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Version,
    Truncated,
    TrailingData,
    Bounds,
    InvalidConfig,
    RulesMismatch,
    AssetsMismatch,
    InitialStateMismatch,
    SessionMismatch,
    RevisionMismatch,
    UnauthenticatedPeer,
    HostOnly,
    NotReady,
    AlreadyStarted,
    NotRunning,
    Paused,
    Ended,
    Duplicate,
    OutOfWindow,
    OutOfTurn,
    Sequence,
    WaitingFor(PeerId),
    Disconnected,
    Exhausted,
    Desynchronized,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let text = match self {
            Self::RulesMismatch | Self::Version => {
                "protocol, rules, AI policy or snapshot version mismatch"
            }
            Self::AssetsMismatch => {
                "required local asset identity mismatch; original assets are never transferred"
            }
            Self::InitialStateMismatch => {
                "prepared match configuration, seed or initial state mismatch"
            }
            Self::NotReady => "every peer must reconfirm the current frozen configuration",
            Self::HostOnly => "only the authenticated hosting player controls this session",
            Self::Ended => {
                "the session has ended; no host replacement or further advancement is allowed"
            }
            Self::Disconnected => {
                "a player is disconnected; explicit reconnection is required before resuming"
            }
            Self::Desynchronized => {
                "this participant's state diverged from the host; recovery is required"
            }
            _ => "invalid or unavailable session operation",
        };
        write!(f, "{text}: {self:?}")
    }
}
impl core::error::Error for Error {}

#[cfg(test)]
mod integrity_tests;
#[cfg(test)]
mod observer_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
