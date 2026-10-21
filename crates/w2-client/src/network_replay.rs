//! Shared match replays (#93): versioned commands and metadata only.
//!
//! A shared replay carries the host's credential-free Setup payload, the
//! replay identity header, every accepted command and the digest of the final
//! canonical state. It never carries a canonical snapshot (which embeds the
//! decoded terrain), sprite or sound bytes, or cached pixels. A receiver
//! prepares the match from its own local game data, re-simulates the commands
//! through the ordinary normal runtime and checks the final digest, so a
//! missing, altered or incompatible input is reported rather than shown.
use crate::StringErr;
use crate::hotseat_match::NormalHotseatRuntime;
use crate::network_lobby::NetworkSetup;
use w2_assets::AssetSource;
use w2_replay::{Header, Limits, ReplayLog, Snapshot};

/// `W2SR` format version, independent of the session protocol.
pub const SHARED_REPLAY_VERSION: u16 = 1;
/// Encoded bound: commands only, so far below the full replay limit.
pub const MAX_SHARED_REPLAY_BYTES: usize = 8 * 1024 * 1024;
/// Re-simulation bound (about 5.5 hours at 50 Hz).
pub const MAX_SHARED_REPLAY_TICKS: u64 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SharedReplayError {
    /// Not a shared replay, truncated or otherwise malformed.
    Format(String),
    /// Written by an incompatible replay or protocol version.
    Version(u16),
    /// This installation lacks or differs in the original data it needs.
    MissingData(String),
    /// Same data, but the replay identity (rules, setup, seed) differs.
    Incompatible,
    /// The replay ran but did not reproduce the recorded final state.
    Diverged {
        tick: u64,
    },
    Limit,
}
impl std::fmt::Display for SharedReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format(detail) => write!(f, "this is not a valid shared replay ({detail})"),
            Self::Version(version) => {
                write!(
                    f,
                    "this replay was saved by an incompatible version ({version})"
                )
            }
            Self::MissingData(detail) => {
                write!(
                    f,
                    "this replay needs game data that differs or is missing here: {detail}"
                )
            }
            Self::Incompatible => {
                f.write_str("this replay was recorded with different rules or match settings")
            }
            Self::Diverged { tick } => write!(
                f,
                "this replay does not reproduce its recorded result (it differs at tick {tick})"
            ),
            Self::Limit => f.write_str("this replay is too large to load"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedReplay {
    setup: Vec<u8>,
    log: ReplayLog,
    final_tick: u64,
    final_digest: [u8; 32],
}
/// The verified outcome of a shared replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedReplay {
    pub ticks: u64,
    pub commands: usize,
    pub final_digest: [u8; 32],
}

fn format(detail: impl std::fmt::Display) -> SharedReplayError {
    SharedReplayError::Format(detail.to_string())
}
fn final_digest(
    header: Header,
    tick: u64,
    runtime: &NormalHotseatRuntime,
) -> Result<[u8; 32], String> {
    let snapshot = Snapshot {
        tick,
        payload: runtime.canonical_payload()?,
    };
    w2_replay::snapshot_digest(header, &snapshot, Limits::default()).string_err()
}

impl SharedReplay {
    /// Capture a finished (or paused) match from its own runtime.
    pub fn capture(setup: &NetworkSetup, runtime: &NormalHotseatRuntime) -> Result<Self, String> {
        let log = runtime.replay_command_log()?;
        let header = log.header();
        let final_tick = runtime.core().movement().next_tick().0;
        Ok(Self {
            setup: setup.encode()?,
            log,
            final_tick,
            final_digest: final_digest(header, final_tick, runtime)?,
        })
    }
    pub fn encode(&self) -> Result<Vec<u8>, SharedReplayError> {
        let log = self.log.encode(Limits::default()).map_err(format)?;
        let header = self.log.header();
        let mut out = b"W2SR".to_vec();
        out.extend(SHARED_REPLAY_VERSION.to_le_bytes());
        out.extend(w2_net::PROTOCOL_VERSION.to_le_bytes());
        out.extend(header.profile.to_le_bytes());
        out.extend(header.seed.to_le_bytes());
        out.extend(header.configuration);
        out.extend(header.resources);
        out.extend(header.snapshot_version.to_le_bytes());
        for part in [&self.setup, &log] {
            out.extend(
                u32::try_from(part.len())
                    .map_err(|_| SharedReplayError::Limit)?
                    .to_le_bytes(),
            );
            out.extend_from_slice(part);
        }
        out.extend(self.final_tick.to_le_bytes());
        out.extend(self.final_digest);
        if out.len() > MAX_SHARED_REPLAY_BYTES {
            return Err(SharedReplayError::Limit);
        }
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, SharedReplayError> {
        if bytes.len() > MAX_SHARED_REPLAY_BYTES {
            return Err(SharedReplayError::Limit);
        }
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], SharedReplayError> {
            let end = at.checked_add(n).ok_or_else(|| format("length overflow"))?;
            let part = bytes.get(at..end).ok_or_else(|| format("truncated"))?;
            at = end;
            Ok(part)
        };
        if take(4)? != b"W2SR" {
            return Err(format("missing W2SR header"));
        }
        let version = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes"));
        if version != SHARED_REPLAY_VERSION {
            return Err(SharedReplayError::Version(version));
        }
        let protocol = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes"));
        if protocol != w2_net::PROTOCOL_VERSION {
            return Err(SharedReplayError::Version(protocol));
        }
        let header = Header {
            profile: u64::from_le_bytes(take(8)?.try_into().expect("8 bytes")),
            seed: u32::from_le_bytes(take(4)?.try_into().expect("4 bytes")),
            configuration: take(32)?.try_into().expect("32 bytes"),
            resources: take(32)?.try_into().expect("32 bytes"),
            snapshot_version: u32::from_le_bytes(take(4)?.try_into().expect("4 bytes")),
        };
        let mut part = || -> Result<Vec<u8>, SharedReplayError> {
            let n = u32::from_le_bytes(take(4)?.try_into().expect("4 bytes")) as usize;
            Ok(take(n)?.to_vec())
        };
        let setup = part()?;
        let log_bytes = part()?;
        let final_tick = u64::from_le_bytes(take(8)?.try_into().expect("8 bytes"));
        let final_digest: [u8; 32] = take(32)?.try_into().expect("32 bytes");
        if at != bytes.len() {
            return Err(format("trailing data"));
        }
        // The setup must decode before its identity can be checked.
        NetworkSetup::decode(&setup).map_err(format)?;
        let log = ReplayLog::decode(&log_bytes, header, Limits::default()).map_err(format)?;
        if !log.snapshots().is_empty() {
            return Err(format("a shared replay carries no state snapshots"));
        }
        if final_tick > MAX_SHARED_REPLAY_TICKS
            || log.commands().last().is_some_and(|c| c.tick > final_tick)
        {
            return Err(SharedReplayError::Limit);
        }
        Ok(Self {
            setup,
            log,
            final_tick,
            final_digest,
        })
    }
    /// Prepare from local data, re-simulate every command and check the end.
    pub fn verify(&self, source: &dyn AssetSource) -> Result<VerifiedReplay, SharedReplayError> {
        let setup = NetworkSetup::decode(&self.setup).map_err(format)?;
        let mut start = setup
            .prepare_start(source)
            .map_err(SharedReplayError::MissingData)?;
        // The same trusted network scope the recorded session ran under.
        start.configuration.match_menu_scope = crate::hotseat_match::MatchMenuScope::Network;
        let mut runtime =
            NormalHotseatRuntime::new(start).map_err(SharedReplayError::MissingData)?;
        runtime.network_bind_view();
        let header = runtime
            .core()
            .replay_header()
            .map_err(SharedReplayError::MissingData)?;
        if header != self.log.header() {
            return Err(SharedReplayError::Incompatible);
        }
        runtime.disable_replay_recording();
        let mut next = 0;
        let commands = self.log.commands();
        loop {
            let tick = runtime.core().movement().next_tick().0;
            while commands.get(next).is_some_and(|c| c.tick == tick) {
                runtime
                    .replay_admission(commands[next])
                    .map_err(|_| SharedReplayError::Diverged { tick })?;
                next += 1;
            }
            if tick >= self.final_tick {
                break;
            }
            if runtime
                .advance_action_replay_ticks(1)
                .map_err(|_| SharedReplayError::Diverged { tick })?
                != 1
            {
                return Err(SharedReplayError::Diverged { tick });
            }
        }
        if next != commands.len() {
            return Err(SharedReplayError::Diverged {
                tick: self.final_tick,
            });
        }
        let digest = final_digest(header, self.final_tick, &runtime).map_err(|_| {
            SharedReplayError::Diverged {
                tick: self.final_tick,
            }
        })?;
        if digest != self.final_digest {
            return Err(SharedReplayError::Diverged {
                tick: self.final_tick,
            });
        }
        Ok(VerifiedReplay {
            ticks: self.final_tick,
            commands: commands.len(),
            final_digest: digest,
        })
    }
}

impl std::error::Error for SharedReplayError {}
