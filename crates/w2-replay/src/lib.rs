//! Bounded portable replay storage. Simulation and complete authoritative
//! projection belong to the production match owner, never this codec.
#![no_std]
extern crate alloc;
mod codec;
mod command;
mod snapshot;
pub use command::{AcceptedCommand, Action, Control, LogWriter, ReplayLog};
pub use snapshot::{Difference, Snapshot, first_difference, snapshot_digest};
pub const FORMAT_VERSION: u16 = 1;
pub const TICK_RATE: u16 = 50;
/// Shared finite ceiling for retained allocations and encoded bytes. Ordinary
/// full-terrain checkpoints can exceed the former 32 MiB aggregate within one
/// CPU turn. Keep writer, capture, encoder and decoder on this same budget;
/// increasing only an export budget cannot repair a failed recording prefix.
/// Counts and the 2 MiB per-checkpoint bound still apply independently.
pub const MAX_LOG_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub profile: u64,
    pub seed: u32,
    pub configuration: [u8; 32],
    pub resources: [u8; 32],
    pub snapshot_version: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub log_bytes: usize,
    pub commands: usize,
    pub snapshots: usize,
    pub snapshot_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            log_bytes: MAX_LOG_BYTES,
            commands: 262_144,
            snapshots: 4096,
            snapshot_bytes: 2 * 1024 * 1024,
        }
    }
}
impl Limits {
    fn validate(self) -> Result<(), ReplayError> {
        let hard = Self::default();
        for (actual, maximum) in [
            (self.log_bytes, hard.log_bytes),
            (self.commands, hard.commands),
            (self.snapshots, hard.snapshots),
            (self.snapshot_bytes, hard.snapshot_bytes),
        ] {
            limit(actual, maximum)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Magic,
    Version(u16),
    TickRate(u16),
    IncompatibleHeader,
    Truncated { offset: usize, requested: usize },
    Limit { actual: usize, maximum: usize },
    Overflow,
    Allocation,
    TrailingData,
    CountLength,
    InvalidTag(u8),
    InvalidBoolean(u8),
    ReceiptOrder { previous: u64, actual: u64 },
    TickOrder { previous: u64, actual: u64 },
}
impl core::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "invalid or incompatible Rust replay: {self:?}")
    }
}
impl core::error::Error for ReplayError {}
fn limit(actual: usize, maximum: usize) -> Result<(), ReplayError> {
    if actual > maximum {
        Err(ReplayError::Limit { actual, maximum })
    } else {
        Ok(())
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod sha_backend_tests {
    use alloc::{format, vec::Vec};
    use sha2::{Digest, Sha256};
    #[test]
    fn runtime_selected_sha_backend_matches_standard_and_multiblock_vectors() {
        for (input, expected) in [
            (
                b"".as_slice(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc".as_slice(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
        ] {
            assert_eq!(format!("{:x}", Sha256::digest(input)), expected);
        }
        let input: Vec<_> = (0..65536).map(|i| i as u8).collect();
        assert_eq!(
            format!("{:x}", Sha256::digest(&input)),
            "7daca2095d0438260fa849183dfc67faa459fdf4936e1bc91eec6b281b27e4c2"
        );
    }
}
