//! Borrowed records from the original frontend's headerless internet directory.
//!
//! Reader 0x4541da accepts multiples of 0x15c bytes. The portable reader rejects
//! more than 200 records before accessing records; it does not reproduce the
//! original full-size read into its fixed storage. Physical order, inactive
//! records and unknown bytes remain unchanged. No connection behavior is implied.
//! Narrow fields remain bytes with no encoding assigned. NUL-in-window is a
//! checked requested-view policy, not a raw parsing requirement.

use std::fmt;

pub const INTERNET_RECORD_BYTES: usize = 0x15c;
pub const MAX_INTERNET_RECORDS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetStringField {
    Label,
    Host,
    Description,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetDirectoryError {
    PartialRecord { bytes: usize },
    TooManyRecords { records: usize, maximum: usize },
    RecordIndexOutOfBounds { index: usize, records: usize },
    MissingTerminator { field: InternetStringField },
}

impl fmt::Display for InternetDirectoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PartialRecord { bytes } => write!(
                f,
                "Internet directory has a partial {bytes}-byte final record."
            ),
            Self::TooManyRecords { records, maximum } => write!(
                f,
                "Internet directory has {records} records; supported maximum is {maximum}."
            ),
            Self::RecordIndexOutOfBounds { index, records } => write!(
                f,
                "Internet directory record {index} is outside {records} stored records."
            ),
            Self::MissingTerminator { field } => write!(
                f,
                "Internet directory {field:?} has no NUL in its bounded byte window."
            ),
        }
    }
}

impl std::error::Error for InternetDirectoryError {}

/// One complete physical record. Raw words have no inferred port/protocol meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InternetRecord<'a> {
    bytes: &'a [u8],
}

impl<'a> InternetRecord<'a> {
    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub fn label_window(&self) -> &'a [u8] {
        &self.bytes[..0x21]
    }

    pub fn host_window(&self) -> &'a [u8] {
        &self.bytes[0x21..0x52]
    }

    pub fn description_window(&self) -> &'a [u8] {
        &self.bytes[0x53..0x154]
    }

    pub fn label_bytes(&self) -> Result<&'a [u8], InternetDirectoryError> {
        terminated(self.label_window(), InternetStringField::Label)
    }

    pub fn host_bytes(&self) -> Result<&'a [u8], InternetDirectoryError> {
        terminated(self.host_window(), InternetStringField::Host)
    }

    pub fn description_bytes(&self) -> Result<&'a [u8], InternetDirectoryError> {
        terminated(self.description_window(), InternetStringField::Description)
    }
}

fn terminated(bytes: &[u8], field: InternetStringField) -> Result<&[u8], InternetDirectoryError> {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(InternetDirectoryError::MissingTerminator { field })?;
    Ok(&bytes[..length])
}

/// Complete headerless records in physical file order, including inactive slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InternetDirectory<'a> {
    bytes: &'a [u8],
}

impl<'a> InternetDirectory<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, InternetDirectoryError> {
        let tail = bytes.len() % INTERNET_RECORD_BYTES;
        if tail != 0 {
            return Err(InternetDirectoryError::PartialRecord { bytes: tail });
        }
        let records = bytes.len() / INTERNET_RECORD_BYTES;
        if records > MAX_INTERNET_RECORDS {
            return Err(InternetDirectoryError::TooManyRecords {
                records,
                maximum: MAX_INTERNET_RECORDS,
            });
        }
        Ok(Self { bytes })
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.bytes.len() / INTERNET_RECORD_BYTES
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn record(&self, index: usize) -> Result<InternetRecord<'a>, InternetDirectoryError> {
        if index >= self.len() {
            return Err(InternetDirectoryError::RecordIndexOutOfBounds {
                index,
                records: self.len(),
            });
        }
        let start = index * INTERNET_RECORD_BYTES;
        Ok(InternetRecord {
            bytes: &self.bytes[start..start + INTERNET_RECORD_BYTES],
        })
    }

    pub fn records(
        &self,
    ) -> impl ExactSizeIterator<Item = InternetRecord<'a>> + DoubleEndedIterator + '_ {
        self.bytes
            .as_chunks::<INTERNET_RECORD_BYTES>()
            .0
            .iter()
            .map(|bytes| InternetRecord { bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn headerless_framing_accepts_empty_and_two_hundred_but_rejects_partial_and_excess() {
        let empty = InternetDirectory::parse(&[]).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.records().len(), 0);
        assert_eq!(
            empty.record(0),
            Err(InternetDirectoryError::RecordIndexOutOfBounds {
                index: 0,
                records: 0
            })
        );
        let full = vec![0xa5; INTERNET_RECORD_BYTES * MAX_INTERNET_RECORDS];
        let directory = InternetDirectory::parse(&full).unwrap();
        assert!(!directory.is_empty());
        assert_eq!(directory.len(), MAX_INTERNET_RECORDS);
        assert_eq!(directory.raw_bytes().as_ptr(), full.as_ptr());
        for tail in 1..INTERNET_RECORD_BYTES {
            assert_eq!(
                InternetDirectory::parse(&full[..INTERNET_RECORD_BYTES + tail]),
                Err(InternetDirectoryError::PartialRecord { bytes: tail })
            );
        }
        let excess = vec![0; INTERNET_RECORD_BYTES * (MAX_INTERNET_RECORDS + 1)];
        assert_eq!(
            InternetDirectory::parse(&excess),
            Err(InternetDirectoryError::TooManyRecords {
                records: 201,
                maximum: 200
            })
        );
    }

    #[test]
    fn requested_string_views_preserve_high_bytes_first_nul_and_nonterminated_raw_records() {
        let mut bytes = [0xff; INTERNET_RECORD_BYTES];
        bytes[..4].copy_from_slice(&[0x80, 0xff, 0, b'X']);
        bytes[0x21..0x25].copy_from_slice(&[0xc3, 0x28, 0, b'Y']);
        bytes[0x53..0x57].copy_from_slice(&[0xfe, 0x81, 0, b'Z']);
        let original = bytes;
        let directory = InternetDirectory::parse(&bytes).unwrap();
        let record = directory.record(0).unwrap();
        assert_eq!(record.label_bytes().unwrap(), &[0x80, 0xff]);
        assert_eq!(record.host_bytes().unwrap(), &[0xc3, 0x28]);
        assert_eq!(record.description_bytes().unwrap(), &[0xfe, 0x81]);
        assert!(std::str::from_utf8(record.label_bytes().unwrap()).is_err());
        assert_eq!(record.raw_bytes(), original);
        assert_eq!(bytes, original);
        let nonterminated = [0xff; INTERNET_RECORD_BYTES];
        let record = InternetDirectory::parse(&nonterminated)
            .unwrap()
            .record(0)
            .unwrap();
        for (view, field) in [
            (record.label_bytes(), InternetStringField::Label),
            (record.host_bytes(), InternetStringField::Host),
            (record.description_bytes(), InternetStringField::Description),
        ] {
            assert_eq!(
                view,
                Err(InternetDirectoryError::MissingTerminator { field })
            );
        }
        let zero = [0; INTERNET_RECORD_BYTES];
        let record = InternetDirectory::parse(&zero).unwrap().record(0).unwrap();
        assert_eq!(record.label_bytes().unwrap(), b"");
        assert_eq!(record.host_bytes().unwrap(), b"");
        assert_eq!(record.description_bytes().unwrap(), b"");
    }

    #[test]
    fn exact_windows_keep_neighbors_separate_and_all_record_indices_are_checked() {
        let mut bytes = [0; INTERNET_RECORD_BYTES];
        bytes[..0x21].fill(0x11);
        bytes[0x21..0x52].fill(0x22);
        bytes[0x52] = 0x80;
        bytes[0x53..0x154].fill(0x33);
        bytes[0x154..0x158].copy_from_slice(&0x89abcdef_u32.to_le_bytes());
        bytes[0x158..].copy_from_slice(&0xfedcba98_u32.to_le_bytes());
        let directory = InternetDirectory::parse(&bytes).unwrap();
        let record = directory.record(0).unwrap();
        assert_eq!(record.label_window(), &[0x11; 33]);
        assert_eq!(record.host_window(), &[0x22; 49]);
        assert_eq!(record.description_window(), &[0x33; 257]);
        assert_eq!(record.host_window().as_ptr(), bytes[0x21..].as_ptr());
        assert_eq!(record.description_window().as_ptr(), bytes[0x53..].as_ptr());
        let raw = record.raw_bytes();
        assert_eq!(
            (raw[0x52], word(raw, 0x154), word(raw, 0x158)),
            (0x80, 0x89abcdef, 0xfedcba98)
        );
        for index in [1, usize::MAX] {
            assert_eq!(
                directory.record(index),
                Err(InternetDirectoryError::RecordIndexOutOfBounds { index, records: 1 })
            );
        }
        let maximum = vec![0; INTERNET_RECORD_BYTES * MAX_INTERNET_RECORDS];
        let directory = InternetDirectory::parse(&maximum).unwrap();
        assert_eq!(
            directory.record(199).unwrap().raw_bytes().as_ptr(),
            maximum[199 * INTERNET_RECORD_BYTES..].as_ptr()
        );
        assert!(directory.record(200).is_err());
    }

    #[test]
    fn physical_order_inactive_entries_and_unknown_words_remain_lossless() {
        let mut bytes = [0xa5; INTERNET_RECORD_BYTES * 3];
        for (index, marker, raw_word, active) in [
            (0, 9, 0xffffffff_u32, 1_u32),
            (1, 3, 0x80000000, 0),
            (2, 7, 0, 0xffffffff),
        ] {
            let start = index * INTERNET_RECORD_BYTES;
            bytes[start] = marker;
            bytes[start + 0x154..start + 0x158].copy_from_slice(&raw_word.to_le_bytes());
            bytes[start + 0x158..start + INTERNET_RECORD_BYTES]
                .copy_from_slice(&active.to_le_bytes());
        }
        let original = bytes;
        let directory = InternetDirectory::parse(&bytes).unwrap();
        assert_eq!(directory.records().len(), 3);
        let observed: Vec<_> = directory
            .records()
            .map(|record| {
                let raw = record.raw_bytes();
                (raw[0], word(raw, 0x154), word(raw, 0x158))
            })
            .collect();
        assert_eq!(
            observed,
            [(9, u32::MAX, 1), (3, 0x80000000, 0), (7, 0, u32::MAX)]
        );
        assert_eq!(directory.records().next_back().unwrap().raw_bytes()[0], 7);
        assert_eq!(directory.raw_bytes(), original);
        assert_eq!(bytes, original);
    }
}
