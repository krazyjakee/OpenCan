use crate::{Header, Limits, ReplayError, limit};
use alloc::vec::Vec;
use sha2::{Digest, Sha256};
/// Framed caller projection. Coverage belongs to the versioned producer schema;
/// storing this value alone never establishes a complete gameplay snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub tick: u64,
    pub payload: Vec<u8>,
}
pub fn snapshot_digest(
    header: Header,
    snapshot: &Snapshot,
    limits: Limits,
) -> Result<[u8; 32], ReplayError> {
    limits.validate()?;
    limit(snapshot.payload.len(), limits.snapshot_bytes)?;
    let mut hash = Sha256::new();
    hash.update(b"worms2-rust-canonical-projection-v1\0");
    hash.update(header.profile.to_le_bytes());
    hash.update(header.seed.to_le_bytes());
    hash.update(header.configuration);
    hash.update(header.resources);
    hash.update(header.snapshot_version.to_le_bytes());
    hash.update(snapshot.tick.to_le_bytes());
    hash.update(
        u32::try_from(snapshot.payload.len())
            .map_err(|_| ReplayError::Overflow)?
            .to_le_bytes(),
    );
    hash.update(&snapshot.payload);
    Ok(hash.finalize().into())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    pub tick: u64,
    /// None means an entire snapshot is missing at this sampled tick.
    pub byte_offset: Option<usize>,
    pub expected: Option<u8>,
    pub actual: Option<u8>,
    pub expected_snapshot_present: bool,
    pub actual_snapshot_present: bool,
}
pub(crate) fn validate_snapshots(values: &[Snapshot], limits: Limits) -> Result<(), ReplayError> {
    limits.validate()?;
    limit(values.len(), limits.snapshots)?;
    let mut aggregate = 0usize;
    let mut previous = None;
    for value in values {
        limit(value.payload.len(), limits.snapshot_bytes)?;
        aggregate = aggregate
            .checked_add(value.payload.len())
            .and_then(|n| n.checked_add(12))
            .ok_or(ReplayError::Overflow)?;
        limit(aggregate, limits.log_bytes)?;
        if let Some(tick) = previous
            && value.tick <= tick
        {
            return Err(ReplayError::TickOrder {
                previous: tick,
                actual: value.tick,
            });
        }
        previous = Some(value.tick);
    }
    Ok(())
}
/// Validates both full tails before reporting a sampled tick/byte difference.
pub fn first_difference(
    expected: &[Snapshot],
    actual: &[Snapshot],
    limits: Limits,
) -> Result<Option<Difference>, ReplayError> {
    validate_snapshots(expected, limits)?;
    validate_snapshots(actual, limits)?;
    let mut a = 0;
    let mut b = 0;
    while a < expected.len() || b < actual.len() {
        let left = expected.get(a);
        let right = actual.get(b);
        if let (Some(left), Some(right)) = (left, right)
            && left.tick == right.tick
        {
            if left.payload != right.payload {
                let offset = left
                    .payload
                    .iter()
                    .zip(&right.payload)
                    .position(|(x, y)| x != y)
                    .unwrap_or(left.payload.len().min(right.payload.len()));
                return Ok(Some(Difference {
                    tick: left.tick,
                    byte_offset: Some(offset),
                    expected: left.payload.get(offset).copied(),
                    actual: right.payload.get(offset).copied(),
                    expected_snapshot_present: true,
                    actual_snapshot_present: true,
                }));
            }
            a += 1;
            b += 1;
        } else {
            let tick = match (left, right) {
                (Some(x), Some(y)) => x.tick.min(y.tick),
                (Some(x), None) => x.tick,
                (None, Some(y)) => y.tick,
                (None, None) => unreachable!(),
            };
            return Ok(Some(Difference {
                tick,
                byte_offset: None,
                expected: None,
                actual: None,
                expected_snapshot_present: left.is_some_and(|s| s.tick == tick),
                actual_snapshot_present: right.is_some_and(|s| s.tick == tick),
            }));
        }
    }
    Ok(None)
}
