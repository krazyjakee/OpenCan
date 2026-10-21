//! Borrowed fixed-size legacy statistics producer output.
//!
//! Gameplay cleanup writes 0x11dc bytes. The supplied sample's STAT signature
//! does not establish a reader validation/version policy: arbitrary header and
//! unknown bytes are retained here; scoring and final result identities remain
//! unknown. Thirteen physical predicate dwords at 0x11a4 precede the raw signed
//! count at 0x11d8. Neither count bounds nor 0/1 predicate validation are
//! imposed on retained records.

use crate::{ReadError, Reader};
use std::fmt;

pub const RECORD_BYTES: usize = 0x11dc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyStatsError {
    Truncated(ReadError),
    TrailingBytes(usize),
}

impl From<ReadError> for LegacyStatsError {
    fn from(value: ReadError) -> Self {
        Self::Truncated(value)
    }
}

impl fmt::Display for LegacyStatsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid legacy statistics boundary: {self:?}")
    }
}

impl std::error::Error for LegacyStatsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Truncated(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyStats<'a> {
    bytes: &'a [u8],
}

impl<'a> LegacyStats<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, LegacyStatsError> {
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(LegacyStatsError::TrailingBytes(suffix.len()));
        }
        Ok(record)
    }

    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), LegacyStatsError> {
        let mut reader = Reader::new(bytes);
        let record = reader.take(RECORD_BYTES)?;
        let suffix = reader.take(reader.remaining())?;
        Ok((Self { bytes: record }, suffix))
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_truncation_fails_and_exact_prefix_borrowing_preserves_suffix() {
        let bytes = [0xa5; RECORD_BYTES + 3];
        for end in 0..RECORD_BYTES {
            assert_eq!(
                LegacyStats::parse(&bytes[..end]),
                Err(LegacyStatsError::Truncated(ReadError::Truncated {
                    offset: 0,
                    requested: RECORD_BYTES,
                    remaining: end
                }))
            );
            assert!(matches!(
                LegacyStats::parse_prefix(&bytes[..end]),
                Err(LegacyStatsError::Truncated(_))
            ));
        }
        let exact = LegacyStats::parse(&bytes[..RECORD_BYTES]).unwrap();
        assert_eq!(exact.raw_bytes().as_ptr(), bytes.as_ptr());
        let (record, suffix) = LegacyStats::parse_prefix(&bytes).unwrap();
        assert_eq!(record.raw_bytes(), &[0xa5; RECORD_BYTES]);
        assert_eq!(record.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(suffix, &[0xa5; 3]);
        assert_eq!(suffix.as_ptr(), bytes[RECORD_BYTES..].as_ptr());
        assert_eq!(
            LegacyStats::parse(&bytes),
            Err(LegacyStatsError::TrailingBytes(3))
        );
        assert_eq!(bytes, [0xa5; RECORD_BYTES + 3]);
    }

    #[test]
    fn arbitrary_header_and_all_unknown_bytes_are_accepted_and_retained() {
        for header in [*b"STAT", *b"GAME", [0xff, 0, 0x80, 0xfe]] {
            let mut bytes = [0; RECORD_BYTES];
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = (index as u8).wrapping_mul(37);
            }
            bytes[..4].copy_from_slice(&header);
            let original = bytes;
            let record = LegacyStats::parse(&bytes).unwrap();
            assert_eq!(record.raw_bytes(), &original);
            assert_eq!(&record.raw_bytes()[..4], &header);
            assert_eq!(bytes, original);
        }
    }
}
