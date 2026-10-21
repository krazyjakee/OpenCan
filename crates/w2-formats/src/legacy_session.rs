//! Borrowed supported GAME prefix and opaque legacy session block framing.
//!
//! The original configured-path helper transfers 0xcd4 bytes and restores the
//! landscape/path regions from caller configuration. It does not establish a
//! resumable state or validate the existing GAME signature/layout policy reused
//! here. Paths are retained narrow bytes and never opened by this module.
//! Event blocks have u32 little-endian lengths. Complete payload checks and the
//! caller's maximum_block are Rust safety policies; no native 0x3c0 cap is implied.

use crate::game_config::{GameConfigError, GameConfigRecord};
use crate::{ReadError, Reader};
use std::fmt;

const LANDSCAPE_START: usize = 0xc6e;
const MODE_OFFSET: usize = 0xc9e;
const PATH_START: usize = 0xc9f;
const PATH_END: usize = 0xccf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyPathField {
    Landscape,
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacySessionError {
    Configuration(GameConfigError),
    Truncated(ReadError),
    BlockBudgetExceeded {
        offset: usize,
        length: u32,
        maximum: u32,
    },
    BlockLengthNotRepresentable {
        offset: usize,
        length: u32,
    },
    BlockEndOverflow {
        offset: usize,
        length: u32,
    },
    MissingTerminator(LegacyPathField),
}

impl From<GameConfigError> for LegacySessionError {
    fn from(value: GameConfigError) -> Self {
        Self::Configuration(value)
    }
}

impl From<ReadError> for LegacySessionError {
    fn from(value: ReadError) -> Self {
        Self::Truncated(value)
    }
}

impl fmt::Display for LegacySessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid or unsupported legacy session: {self:?}")
    }
}

impl std::error::Error for LegacySessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Configuration(error) => Some(error),
            Self::Truncated(error) => Some(error),
            _ => None,
        }
    }
}

/// Header-checked configuration plus the complete unchanged opaque tail.
/// Parsing neither validates packed events nor follows an embedded path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacySession<'a> {
    bytes: &'a [u8],
    configuration: GameConfigRecord<'a>,
    events: &'a [u8],
}

impl<'a> LegacySession<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, LegacySessionError> {
        let (configuration, events) = GameConfigRecord::parse_prefix(bytes)?;
        Ok(Self {
            bytes,
            configuration,
            events,
        })
    }

    pub fn configuration(&self) -> GameConfigRecord<'a> {
        self.configuration.clone()
    }
    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
    pub fn event_bytes(&self) -> &'a [u8] {
        self.events
    }
    pub fn mode_raw(&self) -> i8 {
        self.configuration.raw_bytes()[MODE_OFFSET] as i8
    }
    pub fn path_window(&self) -> &'a [u8] {
        &self.configuration.raw_bytes()[PATH_START..PATH_END]
    }
    pub fn landscape_window(&self) -> &'a [u8] {
        &self.configuration.raw_bytes()[LANDSCAPE_START..MODE_OFFSET]
    }

    /// Optional defensive C-string view: exclude the first NUL, preserve byte
    /// encoding, and diagnose nontermination only when this view is requested.
    pub fn path_bytes(&self) -> Result<&'a [u8], LegacySessionError> {
        terminated_bytes(self.path_window(), LegacyPathField::Session)
    }

    pub fn landscape_bytes(&self) -> Result<&'a [u8], LegacySessionError> {
        terminated_bytes(self.landscape_window(), LegacyPathField::Landscape)
    }
}

fn terminated_bytes(bytes: &[u8], field: LegacyPathField) -> Result<&[u8], LegacySessionError> {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(LegacySessionError::MissingTerminator(field))?;
    Ok(&bytes[..length])
}

/// Framing reader for opaque blocks, not an event codec or replay validator.
/// An error retains the cursor at the preceding complete block boundary.
#[derive(Debug, Clone)]
pub struct LegacyEventBlocks<'a> {
    reader: Reader<'a>,
    maximum_block: u32,
}

impl<'a> LegacyEventBlocks<'a> {
    pub fn new(bytes: &'a [u8], maximum_block: u32) -> Self {
        Self {
            reader: Reader::new(bytes),
            maximum_block,
        }
    }

    pub fn position(&self) -> usize {
        self.reader.position()
    }
    pub fn remaining(&self) -> usize {
        self.reader.remaining()
    }

    /// Empty remainder is boundary EOF; a zero-length block consumes four bytes.
    /// No state is committed until length, budget and complete payload pass.
    pub fn next_block(&mut self) -> Result<Option<&'a [u8]>, LegacySessionError> {
        if self.reader.remaining() == 0 {
            return Ok(None);
        }
        let offset = self.reader.position();
        let mut candidate = self.reader.clone();
        let length = candidate.u32_le()?;
        if length > self.maximum_block {
            return Err(LegacySessionError::BlockBudgetExceeded {
                offset,
                length,
                maximum: self.maximum_block,
            });
        }
        let count = usize::try_from(length)
            .map_err(|_| LegacySessionError::BlockLengthNotRepresentable { offset, length })?;
        candidate
            .position()
            .checked_add(count)
            .ok_or(LegacySessionError::BlockEndOverflow { offset, length })?;
        let payload = candidate.take(count)?;
        self.reader = candidate;
        Ok(Some(payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_config::RECORD_BYTES;

    fn configuration() -> [u8; RECORD_BYTES] {
        crate::test_fixtures::game_record(0xa5).try_into().unwrap()
    }

    #[test]
    fn every_prefix_truncation_and_unsupported_game_profile_is_rejected() {
        let mut bytes = configuration();
        for end in 0..RECORD_BYTES {
            assert!(matches!(
                LegacySession::parse(&bytes[..end]),
                Err(LegacySessionError::Configuration(
                    GameConfigError::Truncated(_)
                ))
            ));
        }
        bytes[..4].copy_from_slice(b"STAT");
        assert_eq!(
            LegacySession::parse(&bytes),
            Err(LegacySessionError::Configuration(
                GameConfigError::WrongSignature
            ))
        );
        bytes[..4].copy_from_slice(b"GAME");
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            LegacySession::parse(&bytes),
            Err(LegacySessionError::Configuration(
                GameConfigError::UnsupportedLength(u32::MAX)
            ))
        );
        bytes[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_le_bytes());
        bytes[8..12].copy_from_slice(&0x501_u32.to_le_bytes());
        assert_eq!(
            LegacySession::parse(&bytes),
            Err(LegacySessionError::Configuration(
                GameConfigError::UnsupportedLayout(0x501)
            ))
        );
    }

    #[test]
    fn prefix_and_full_opaque_tail_borrow_original_bytes_without_event_validation() {
        let prefix = configuration();
        let no_tail = LegacySession::parse(&prefix).unwrap();
        assert!(no_tail.event_bytes().is_empty());
        let mut bytes = [0xff; RECORD_BYTES + 7];
        bytes[..RECORD_BYTES].copy_from_slice(&prefix);
        bytes[RECORD_BYTES..].copy_from_slice(&[0xff, 0, 0x80, 0x7f, 1, 2, 3]);
        let original = bytes;
        let session = LegacySession::parse(&bytes).unwrap();
        assert_eq!(session.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(session.raw_bytes(), &original);
        assert_eq!(session.configuration().raw_bytes(), &prefix);
        assert_eq!(session.configuration().raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(session.event_bytes(), &[0xff, 0, 0x80, 0x7f, 1, 2, 3]);
        assert_eq!(
            session.event_bytes().as_ptr(),
            bytes[RECORD_BYTES..].as_ptr()
        );
        assert_eq!(bytes, original);
    }

    #[test]
    fn signed_mode_and_exact_restore_window_endpoints_are_retained() {
        for mode in [i8::MIN, -1, 0, 1, i8::MAX] {
            let mut bytes = configuration();
            bytes[0xc6d] = 0x11;
            bytes[0xc6e..0xc9e].fill(0x81);
            bytes[0xc9e] = mode as u8;
            bytes[0xc9f..0xccf].fill(0xfe);
            bytes[0xccf] = 0x22;
            let original = bytes;
            let session = LegacySession::parse(&bytes).unwrap();
            assert_eq!(session.mode_raw(), mode);
            assert_eq!(session.landscape_window(), &[0x81; 48]);
            assert_eq!(session.path_window(), &[0xfe; 48]);
            assert_eq!(session.landscape_window().as_ptr(), bytes[0xc6e..].as_ptr());
            assert_eq!(session.path_window().as_ptr(), bytes[0xc9f..].as_ptr());
            assert_eq!(session.raw_bytes()[0xc6d], 0x11);
            assert_eq!(session.raw_bytes()[0xccf], 0x22);
            assert_eq!(bytes, original);
        }
    }

    #[test]
    fn optional_nul_views_preserve_high_bytes_and_do_not_restrict_raw_parse() {
        for terminator in [0, 47] {
            let mut bytes = configuration();
            bytes[0xc6e..0xc9e].fill(0xff);
            bytes[0xc9f..0xccf].fill(0x80);
            bytes[0xc6e + terminator] = 0;
            bytes[0xc9f + terminator] = 0;
            let original = bytes;
            let session = LegacySession::parse(&bytes).unwrap();
            assert_eq!(
                session.landscape_bytes().unwrap(),
                &[0xff; 47][..terminator]
            );
            assert_eq!(session.path_bytes().unwrap(), &[0x80; 47][..terminator]);
            assert_eq!(bytes, original);
        }
        let bytes = configuration();
        let session = LegacySession::parse(&bytes).unwrap();
        assert_eq!(
            session.path_bytes(),
            Err(LegacySessionError::MissingTerminator(
                LegacyPathField::Session
            ))
        );
        assert_eq!(
            session.landscape_bytes(),
            Err(LegacySessionError::MissingTerminator(
                LegacyPathField::Landscape
            ))
        );
        assert_eq!(session.raw_bytes(), &bytes);
    }

    #[test]
    fn ordered_blocks_zero_length_and_boundary_eof_make_bounded_progress() {
        let bytes = [2, 0, 0, 0, 0xff, 0x80, 0, 0, 0, 0, 1, 0, 0, 0, 0x42];
        let original = bytes;
        let mut blocks = LegacyEventBlocks::new(&bytes, 2);
        let first = blocks.next_block().unwrap().unwrap();
        assert_eq!(first, &[0xff, 0x80]);
        assert_eq!(first.as_ptr(), bytes[4..].as_ptr());
        assert_eq!(blocks.position(), 6);
        assert_eq!(blocks.next_block(), Ok(Some(b"".as_slice())));
        assert_eq!(blocks.position(), 10);
        assert_eq!(blocks.next_block(), Ok(Some([0x42].as_slice())));
        assert_eq!(blocks.position(), 15);
        assert_eq!(blocks.remaining(), 0);
        assert_eq!(blocks.next_block(), Ok(None));
        assert_eq!(blocks.next_block(), Ok(None));
        assert_eq!(blocks.position(), 15);
        let mut empty = LegacyEventBlocks::new(&[], 0);
        assert_eq!(empty.next_block(), Ok(None));
        let mut zero = LegacyEventBlocks::new(&[0; 4], 0);
        assert_eq!(zero.next_block(), Ok(Some(b"".as_slice())));
        assert_eq!(zero.position(), 4);
        assert_eq!(zero.next_block(), Ok(None));
        assert_eq!(bytes, original);
    }

    #[test]
    fn length_and_payload_errors_retain_the_last_complete_boundary() {
        for tail in 1..4 {
            let bytes = [0, 0, 0, 0, 1, 0, 0];
            let mut blocks = LegacyEventBlocks::new(&bytes[..4 + tail], 8);
            assert_eq!(blocks.next_block(), Ok(Some(b"".as_slice())));
            let expected = Err(LegacySessionError::Truncated(ReadError::Truncated {
                offset: 4,
                requested: 4,
                remaining: tail,
            }));
            assert_eq!(blocks.next_block(), expected);
            assert_eq!(blocks.position(), 4);
            assert_eq!(blocks.remaining(), tail);
            assert_eq!(blocks.next_block(), expected);
        }
        for available in 0..3 {
            let bytes = [0, 0, 0, 0, 3, 0, 0, 0, 0xaa, 0xbb];
            let mut blocks = LegacyEventBlocks::new(&bytes[..8 + available], 3);
            assert_eq!(blocks.next_block(), Ok(Some(b"".as_slice())));
            let expected = Err(LegacySessionError::Truncated(ReadError::Truncated {
                offset: 8,
                requested: 3,
                remaining: available,
            }));
            assert_eq!(blocks.next_block(), expected);
            assert_eq!(blocks.position(), 4);
            assert_eq!(blocks.remaining(), 4 + available);
            assert_eq!(blocks.next_block(), expected);
        }
    }

    #[test]
    fn caller_budget_and_high_bit_lengths_are_checked_without_consuming_the_prefix() {
        let bytes = [3, 0, 0, 0, 0x81, 0x82, 0x83];
        let mut accepted = LegacyEventBlocks::new(&bytes, 3);
        assert_eq!(
            accepted.next_block(),
            Ok(Some([0x81, 0x82, 0x83].as_slice()))
        );
        let mut rejected = LegacyEventBlocks::new(&bytes, 2);
        let expected = Err(LegacySessionError::BlockBudgetExceeded {
            offset: 0,
            length: 3,
            maximum: 2,
        });
        assert_eq!(rejected.next_block(), expected);
        assert_eq!(rejected.next_block(), expected);
        assert_eq!(rejected.position(), 0);
        assert_eq!(rejected.remaining(), 7);
        for length in [0x8000_0000_u32, u32::MAX] {
            let raw = length.to_le_bytes();
            let mut limited = LegacyEventBlocks::new(&raw, 0);
            assert_eq!(
                limited.next_block(),
                Err(LegacySessionError::BlockBudgetExceeded {
                    offset: 0,
                    length,
                    maximum: 0
                })
            );
            assert_eq!(limited.position(), 0);
            let mut unbudgeted = LegacyEventBlocks::new(&raw, u32::MAX);
            assert!(matches!(
                unbudgeted.next_block(),
                Err(LegacySessionError::Truncated(_))
                    | Err(LegacySessionError::BlockEndOverflow { .. })
                    | Err(LegacySessionError::BlockLengthNotRepresentable { .. })
            ));
            assert_eq!(unbudgeted.position(), 0);
            assert_eq!(unbudgeted.remaining(), 4);
        }
        // A larger supplied block is allowed: 0x3c0 is not a framing maximum.
        let mut larger = [0x81; 0x3c5];
        larger[..4].copy_from_slice(&0x3c1_u32.to_le_bytes());
        let mut blocks = LegacyEventBlocks::new(&larger, 0x3c1);
        assert_eq!(blocks.next_block().unwrap().unwrap(), &[0x81; 0x3c1]);
        assert_eq!(blocks.position(), larger.len());
        assert_eq!(blocks.next_block(), Ok(None));
    }
}
