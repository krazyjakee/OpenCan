//! Borrowed team records and the observed headerless ordinary ST1 pool.
//!
//! Stored records are 0x19c bytes. Names remain narrow bytes, with no encoding
//! assigned. Name/bank windows stop at the next proved anchor; they do not prove
//! native strlen bounds or that all bytes in each window have string semantics.
//! NUL-in-window is a defensive requested-view policy, never a raw-parse rule.
//!
//! Ordinary reader 0x41d530 reads a length-multiple pool without a header.
//! A complete caller-supplied slice does not emulate ignored read returns or
//! native overflow. The 100-record bound is an explicit portable safety guard.
//! Selected-constructor max-six/duplicate-name checks do not constrain this pool.
//! Serialized +0x18c is preserved raw; it is not a stable identity/physical index.
//! Selected constructor 0x4274aa copies len+1 at name lengths <=16 and bank
//! lengths <=32; above those thresholds it copies 16/32 bytes without adding NUL.
//! Copy plans retain exactly that borrowed prefix; full string views do not truncate.

use std::fmt;

pub const TEAM_RECORD_BYTES: usize = 0x19c;
pub const MAX_TEAM_RECORDS: usize = 100;
pub const WORM_NAME_COUNT: usize = 8;
const TEAM_NAME_OFFSET: usize = 2;
const BANK_OFFSET: usize = 0x44;
const WORM_NAMES_OFFSET: usize = 0x68;
const WORM_NAME_STRIDE: usize = 0x14;
const CPU_OFFSET: usize = 0x180;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamStringField {
    TeamName,
    SpeechBank,
    WormName(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamError {
    TruncatedRecord { expected: usize, actual: usize },
    TrailingBytes { bytes: usize },
    PartialPoolRecord { bytes: usize },
    TooManyRecords { records: usize, maximum: usize },
    RecordIndexOutOfBounds { index: usize, records: usize },
    WormIndexOutOfBounds { index: usize },
    MissingTerminator { field: TeamStringField },
}

impl fmt::Display for TeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedRecord { expected, actual } => write!(
                f,
                "Team record requires {expected} bytes; received {actual}."
            ),
            Self::TrailingBytes { bytes } => {
                write!(f, "Team record has {bytes} unexplained trailing bytes.")
            }
            Self::PartialPoolRecord { bytes } => {
                write!(f, "Team pool has a partial {bytes}-byte final record.")
            }
            Self::TooManyRecords { records, maximum } => write!(
                f,
                "Team pool has {records} records; supported maximum is {maximum}."
            ),
            Self::RecordIndexOutOfBounds { index, records } => write!(
                f,
                "Team record index {index} is outside {records} stored records."
            ),
            Self::WormIndexOutOfBounds { index } => write!(
                f,
                "Worm name index {index} is outside the eight proved slots."
            ),
            Self::MissingTerminator { field } => {
                write!(f, "Team {field:?} has no NUL in its bounded byte window.")
            }
        }
    }
}
impl std::error::Error for TeamError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamRecord<'a> {
    bytes: &'a [u8],
}

impl<'a> TeamRecord<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TeamError> {
        let (record, suffix) = Self::parse_prefix(bytes)?;
        if !suffix.is_empty() {
            return Err(TeamError::TrailingBytes {
                bytes: suffix.len(),
            });
        }
        Ok(record)
    }

    pub fn parse_prefix(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), TeamError> {
        let Some(raw) = bytes.get(..TEAM_RECORD_BYTES) else {
            return Err(TeamError::TruncatedRecord {
                expected: TEAM_RECORD_BYTES,
                actual: bytes.len(),
            });
        };
        Ok((Self { bytes: raw }, &bytes[TEAM_RECORD_BYTES..]))
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Safe window from name anchor +2 up to bank anchor +0x44 (66 bytes).
    pub fn team_name_window(&self) -> &'a [u8] {
        &self.bytes[TEAM_NAME_OFFSET..BANK_OFFSET]
    }

    /// Safe window from bank anchor +0x44 up to worm anchor +0x68 (36 bytes).
    pub fn speech_bank_window(&self) -> &'a [u8] {
        &self.bytes[BANK_OFFSET..WORM_NAMES_OFFSET]
    }

    /// Complete raw 20-byte stride, without requiring or manufacturing NUL.
    pub fn worm_name_window(&self, index: usize) -> Result<&'a [u8], TeamError> {
        if index >= WORM_NAME_COUNT {
            return Err(TeamError::WormIndexOutOfBounds { index });
        }
        let start = WORM_NAMES_OFFSET + index * WORM_NAME_STRIDE;
        Ok(&self.bytes[start..start + WORM_NAME_STRIDE])
    }

    /// Return bytes before the first NUL in the defensive source window.
    pub fn team_name(&self) -> Result<&'a [u8], TeamError> {
        string_bytes(self.team_name_window(), TeamStringField::TeamName)
    }
    pub fn speech_bank(&self) -> Result<&'a [u8], TeamError> {
        string_bytes(self.speech_bank_window(), TeamStringField::SpeechBank)
    }
    pub fn worm_name(&self, index: usize) -> Result<&'a [u8], TeamError> {
        string_bytes(
            self.worm_name_window(index)?,
            TeamStringField::WormName(index),
        )
    }

    /// Full signed stored CPU word at +0x180; no universal value range/default.
    pub fn cpu_raw(&self) -> i32 {
        crate::le_u32(self.bytes, CPU_OFFSET) as i32
    }

    /// Normal/mission caller transformation: native wrapping signed negate,
    /// then only the low byte supplied to the selected constructor. Another
    /// consumer's literal zero does not change this stored-word interpretation.
    pub fn negated_cpu_low_byte(&self) -> u8 {
        self.cpu_raw().wrapping_neg() as u8
    }
}

fn string_bytes(bytes: &[u8], field: TeamStringField) -> Result<&[u8], TeamError> {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(TeamError::MissingTerminator { field })?;
    Ok(&bytes[..length])
}

/// Physical-order borrowed ordinary team pool, with no header/count prefix.
/// Inactive records and duplicate names remain present. Every stored word is
/// retained, including +0x188/+0x18c; selection/constructor policy is separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamPool<'a> {
    bytes: &'a [u8],
}

impl<'a> TeamPool<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TeamError> {
        let tail = bytes.len() % TEAM_RECORD_BYTES;
        if tail != 0 {
            return Err(TeamError::PartialPoolRecord { bytes: tail });
        }
        let records = bytes.len() / TEAM_RECORD_BYTES;
        if records > MAX_TEAM_RECORDS {
            return Err(TeamError::TooManyRecords {
                records,
                maximum: MAX_TEAM_RECORDS,
            });
        }
        Ok(Self { bytes })
    }
    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
    pub fn len(&self) -> usize {
        self.bytes.len() / TEAM_RECORD_BYTES
    }
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
    pub fn record(&self, index: usize) -> Result<TeamRecord<'a>, TeamError> {
        if index >= self.len() {
            return Err(TeamError::RecordIndexOutOfBounds {
                index,
                records: self.len(),
            });
        }
        let start = index * TEAM_RECORD_BYTES;
        Ok(TeamRecord {
            bytes: &self.bytes[start..start + TEAM_RECORD_BYTES],
        })
    }
    pub fn records(
        &self,
    ) -> impl ExactSizeIterator<Item = TeamRecord<'a>> + DoubleEndedIterator + '_ {
        self.bytes
            .as_chunks::<TEAM_RECORD_BYTES>()
            .0
            .iter()
            .map(|bytes| TeamRecord { bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_prefix_records_preserve_unknown_bytes_and_reject_empty_or_truncated_input() {
        let bytes = [0xa5; TEAM_RECORD_BYTES + 3];
        let (record, suffix) = TeamRecord::parse_prefix(&bytes).unwrap();
        assert_eq!(record.raw_bytes(), &[0xa5; TEAM_RECORD_BYTES]);
        assert_eq!(record.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(suffix, &[0xa5; 3]);
        assert_eq!(suffix.as_ptr(), bytes[TEAM_RECORD_BYTES..].as_ptr());
        assert_eq!(
            TeamRecord::parse(&bytes),
            Err(TeamError::TrailingBytes { bytes: 3 })
        );
        for end in 0..TEAM_RECORD_BYTES {
            assert_eq!(
                TeamRecord::parse(&bytes[..end]),
                Err(TeamError::TruncatedRecord {
                    expected: TEAM_RECORD_BYTES,
                    actual: end
                })
            );
        }
        assert_eq!(
            TeamRecord::parse(&bytes[..TEAM_RECORD_BYTES])
                .unwrap()
                .raw_bytes(),
            &bytes[..TEAM_RECORD_BYTES]
        );
        assert_eq!(bytes, [0xa5; TEAM_RECORD_BYTES + 3]);
    }

    #[test]
    fn empty_headerless_pool_and_one_hundred_records_succeed_but_partial_or_excess_pools_fail() {
        let empty = TeamPool::parse(&[]).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(empty.records().len(), 0);
        assert_eq!(
            empty.record(0),
            Err(TeamError::RecordIndexOutOfBounds {
                index: 0,
                records: 0
            })
        );
        assert!(matches!(
            TeamRecord::parse(&[]),
            Err(TeamError::TruncatedRecord { actual: 0, .. })
        ));
        let one = [0x81; TEAM_RECORD_BYTES];
        assert_eq!(TeamPool::parse(&one).unwrap().len(), 1);
        let maximum = [0xff; TEAM_RECORD_BYTES * MAX_TEAM_RECORDS];
        let pool = TeamPool::parse(&maximum).unwrap();
        assert_eq!(pool.len(), 100);
        assert_eq!(pool.records().len(), 100);
        assert_eq!(
            pool.record(99).unwrap().raw_bytes().as_ptr(),
            maximum[99 * TEAM_RECORD_BYTES..].as_ptr()
        );
        assert_eq!(
            pool.record(100),
            Err(TeamError::RecordIndexOutOfBounds {
                index: 100,
                records: 100
            })
        );
        assert_eq!(
            pool.record(usize::MAX),
            Err(TeamError::RecordIndexOutOfBounds {
                index: usize::MAX,
                records: 100
            })
        );
        let excess = [0; TEAM_RECORD_BYTES * (MAX_TEAM_RECORDS + 1)];
        assert_eq!(
            TeamPool::parse(&excess),
            Err(TeamError::TooManyRecords {
                records: 101,
                maximum: 100
            })
        );
        for tail in 1..TEAM_RECORD_BYTES {
            assert_eq!(
                TeamPool::parse(&maximum[..TEAM_RECORD_BYTES + tail]),
                Err(TeamError::PartialPoolRecord { bytes: tail })
            );
        }
    }

    #[test]
    fn requested_strings_preserve_high_bytes_invalid_utf8_and_first_nul_semantics() {
        let mut bytes = [0xa5; TEAM_RECORD_BYTES];
        bytes[0] = 0xfe;
        bytes[1] = 0xff;
        bytes[2..6].copy_from_slice(&[0xff, 0x80, 0, b'z']);
        bytes[0x44..0x48].copy_from_slice(&[0xc3, 0x28, 0, 0xff]);
        for index in 0..8 {
            let start = 0x68 + index * 0x14;
            bytes[start..start + 4].copy_from_slice(&[0x80 + index as u8, 0xff, 0, 0xee]);
        }
        let original = bytes;
        let record = TeamRecord::parse(&bytes).unwrap();
        assert_eq!(record.team_name().unwrap(), &[0xff, 0x80]);
        assert_eq!(record.speech_bank().unwrap(), &[0xc3, 0x28]);
        assert!(std::str::from_utf8(record.team_name().unwrap()).is_err());
        assert!(std::str::from_utf8(record.speech_bank().unwrap()).is_err());
        for index in 0..8 {
            assert_eq!(
                record.worm_name(index).unwrap(),
                &[0x80 + index as u8, 0xff]
            );
        }
        assert_eq!(record.team_name_window()[3], b'z');
        assert_eq!(record.speech_bank_window()[3], 0xff);
        assert_eq!(record.raw_bytes(), &original);
        assert_eq!(bytes, original);
    }

    #[test]
    fn nontermination_is_only_a_requested_view_error_and_worm_indices_are_checked_first() {
        let bytes = [0xff; TEAM_RECORD_BYTES];
        let record = TeamRecord::parse(&bytes).unwrap();
        assert_eq!(record.team_name_window().len(), 66);
        assert_eq!(record.speech_bank_window().len(), 36);
        assert_eq!(
            record.team_name(),
            Err(TeamError::MissingTerminator {
                field: TeamStringField::TeamName
            })
        );
        assert_eq!(
            record.speech_bank(),
            Err(TeamError::MissingTerminator {
                field: TeamStringField::SpeechBank
            })
        );
        for index in 0..8 {
            assert_eq!(record.worm_name_window(index).unwrap().len(), 20);
            assert_eq!(
                record.worm_name(index),
                Err(TeamError::MissingTerminator {
                    field: TeamStringField::WormName(index)
                })
            );
        }
        for index in [8, usize::MAX] {
            assert_eq!(
                record.worm_name_window(index),
                Err(TeamError::WormIndexOutOfBounds { index })
            );
            assert_eq!(
                record.worm_name(index),
                Err(TeamError::WormIndexOutOfBounds { index })
            );
        }
        assert_eq!(record.raw_bytes(), bytes);
    }

    #[test]
    fn bounded_string_views_preserve_fifteen_sixteen_seventeen_and_bank_thirty_one_to_thirty_three()
    {
        for length in [15, 16, 17] {
            let mut bytes = [0xa5; TEAM_RECORD_BYTES];
            bytes[2..2 + length].fill(0x81);
            bytes[2 + length] = 0;
            bytes[0x68..0x68 + length].fill(0x82);
            bytes[0x68 + length] = 0;
            let record = TeamRecord::parse(&bytes).unwrap();
            assert_eq!(record.team_name().unwrap(), &[0x81; 17][..length]);
            assert_eq!(record.worm_name(0).unwrap(), &[0x82; 17][..length]);
            assert_eq!(record.team_name_window()[length], 0);
        }
        for length in [31, 32, 33] {
            let mut bytes = [0xa5; TEAM_RECORD_BYTES];
            bytes[0x44..0x44 + length].fill(0x83);
            bytes[0x44 + length] = 0;
            let record = TeamRecord::parse(&bytes).unwrap();
            assert_eq!(record.speech_bank().unwrap(), &[0x83; 33][..length]);
            assert_eq!(record.speech_bank_window()[length], 0);
        }
        let zeros = [0; TEAM_RECORD_BYTES];
        let record = TeamRecord::parse(&zeros).unwrap();
        assert_eq!(record.team_name().unwrap(), b"");
        assert_eq!(record.speech_bank().unwrap(), b"");
        assert_eq!(record.worm_name(7).unwrap(), b"");
    }

    #[test]
    fn cpu_preserves_signed_word_and_normal_mission_negation_low_byte_without_clamping() {
        for (raw, byte) in [
            (0_i32, 0_u8),
            (1, 255),
            (-1, 1),
            (i32::MIN, 0),
            (i32::MAX, 1),
        ] {
            let mut bytes = [0xa5; TEAM_RECORD_BYTES];
            bytes[0x180..0x184].copy_from_slice(&raw.to_le_bytes());
            let original = bytes;
            let record = TeamRecord::parse(&bytes).unwrap();
            assert_eq!(record.cpu_raw(), raw);
            assert_eq!(record.negated_cpu_low_byte(), byte);
            assert_eq!(record.raw_bytes(), &original);
            assert_eq!(bytes, original);
        }
    }

    #[test]
    fn physical_pool_order_activity_unknown_words_and_explicit_selection_are_independent() {
        let mut bytes = [0xa5; TEAM_RECORD_BYTES * 3];
        for (index, name) in [
            b"stored-a".as_slice(),
            b"stored-b".as_slice(),
            b"stored-c".as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let start = index * TEAM_RECORD_BYTES;
            bytes[start..start + 2].copy_from_slice(&[0xfe, 0xff]);
            bytes[start + 2..start + 2 + name.len()].copy_from_slice(name);
            bytes[start + 2 + name.len()] = 0;
            let activity = [0_u32, 1, u32::MAX][index];
            let stored_pool_word = [0_u32, 0, 0xdead_beef][index];
            bytes[start + 0x188..start + 0x18c].copy_from_slice(&activity.to_le_bytes());
            bytes[start + 0x18c..start + 0x190].copy_from_slice(&stored_pool_word.to_le_bytes());
        }
        let original = bytes;
        let pool = TeamPool::parse(&bytes).unwrap();
        assert_eq!(pool.len(), 3); // No activity filtering and no selected-count inference.
        for (index, record) in pool.records().enumerate() {
            assert_eq!(
                record.raw_bytes().as_ptr(),
                bytes[index * TEAM_RECORD_BYTES..].as_ptr()
            );
            assert_eq!(
                record.raw_bytes(),
                &original[index * TEAM_RECORD_BYTES..(index + 1) * TEAM_RECORD_BYTES]
            );
        }
        assert_eq!(&pool.record(0).unwrap().raw_bytes()[0x188..0x18c], &[0; 4]);
        assert_eq!(
            &pool.record(2).unwrap().raw_bytes()[0x18c..0x190],
            &0xdead_beef_u32.to_le_bytes()
        );
        let caller_selected_indices = [2_usize, 0];
        let selected = [
            pool.record(caller_selected_indices[0]).unwrap(),
            pool.record(caller_selected_indices[1]).unwrap(),
        ];
        assert_eq!(selected.len(), 2);
        assert_eq!(pool.len(), 3);
        assert_eq!(selected[0].team_name().unwrap(), b"stored-c");
        assert_eq!(selected[1].team_name().unwrap(), b"stored-a");
        assert_eq!(
            pool.records().next_back().unwrap().team_name().unwrap(),
            b"stored-c"
        );
        assert_eq!(bytes, original);
        // Stored pools may exceed the selected constructor's six-slot limit and
        // contain duplicate names. Pool parsing imposes neither selected rule.
        let duplicate_pool = [0; TEAM_RECORD_BYTES * 7];
        assert_eq!(TeamPool::parse(&duplicate_pool).unwrap().len(), 7);
    }
}
