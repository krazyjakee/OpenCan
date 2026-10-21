//! Borrowed payload indexing for the observed plain DIR archive profile.
//!
//! Original archive lookup at worms2.exe 0x4519e0/0x451be0 establishes
//! index-relative hash chains. Payload interpretation and decompression are
//! separate readers; this module never expands or writes payload bytes.

use crate::{FileKind, ReadError, Reader, identify};

mod owned;
pub use owned::OwnedDirectory;

pub const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 65_536;
pub const MAX_NAME_BYTES: usize = 255;
pub const BUCKETS: usize = 1024;
const TABLE_BYTES: usize = 4 + BUCKETS * 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    Truncated(ReadError),
    WrongSignature,
    LimitExceeded(&'static str),
    LengthMismatch {
        declared: usize,
        actual: usize,
    },
    UnsupportedIndexMarker(u32),
    InvalidIndexOffset(usize),
    InvalidNodeOffset(usize),
    RepeatedNode(usize),
    InvalidName(usize),
    WrongBucket {
        node: usize,
        bucket: usize,
    },
    InvalidPayloadRange {
        offset: usize,
        length: usize,
    },
    NestedLengthMismatch {
        offset: usize,
        declared: usize,
        actual: usize,
    },
    IndexOverlapOrUnexplainedBytes(usize),
    PayloadOverlap(usize),
    DuplicateName,
    ArithmeticOverflow,
    AllocationFailed,
}

debug_error!(
    ArchiveError,
    "invalid or unsupported DIR archive",
    Truncated
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry<'a> {
    /// Original relative Windows-style name, with casing preserved.
    pub name: &'a str,
    pub bucket: usize,
    /// Absolute file position of the payload.
    pub offset: usize,
    /// Position of this node relative to the index base.
    pub node_offset: usize,
    /// Borrowed stored bytes; no decompression or pixel decoding is implied.
    pub data: &'a [u8],
    pub kind: FileKind,
    /// Present only for recognized DIR/SPR/IMG/LND outer record headers.
    pub nested_length: Option<u32>,
    /// Uninterpreted bytes between the name terminator and relative alignment.
    pub index_padding: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory<'a> {
    /// Observed as 10. Its full semantics are not established as flags/version.
    pub index_marker: u32,
    pub index_offset: usize,
    /// Borrowed original index, including unknown padding bytes.
    pub index_bytes: &'a [u8],
    /// Deterministic name order, with metadata allocation bounded by MAX_ENTRIES.
    entries: Vec<ArchiveEntry<'a>>,
    pub unindexed_payload_bytes: usize,
}

fn word(bytes: &[u8], offset: usize) -> Result<u32, ArchiveError> {
    let tail = bytes
        .get(offset..)
        .ok_or(ArchiveError::InvalidNodeOffset(offset))?;
    Ok(Reader::new(tail).u32_le()?)
}

/// The original ASCII case-folded, 10-bit rotate/add name hash.
pub fn name_bucket(name: &str) -> usize {
    let mut hash = 0_u32;
    for byte in name.bytes() {
        hash =
            (u32::from(byte.to_ascii_lowercase()) + ((hash >> 9) | ((hash << 1) & 0x3ff))) & 0x3ff;
    }
    hash as usize
}

fn supported_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name.iter().all(|byte| {
            (0x20..=0x7e).contains(byte)
                && !byte.is_ascii_uppercase()
                && !matches!(*byte, b':' | b'*' | b'?')
        })
        && name
            .split(|byte| matches!(*byte, b'/' | b'\\'))
            .all(|part| !part.is_empty() && part != b"." && part != b"..")
}

/// Validate the stored-name grammar of the supported DIR profile. Names are
/// lowercase printable ASCII; slash and backslash retain distinct identities.
/// This is archive metadata validation, not a filesystem path policy.
pub fn is_supported_entry_name(name: &str) -> bool {
    supported_name(name.as_bytes())
}

impl<'a> Directory<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ArchiveError> {
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(ArchiveError::LimitExceeded("archive bytes"));
        }
        let mut reader = Reader::new(bytes);
        if reader.take(4)? != b"DIR\x1a" {
            return Err(ArchiveError::WrongSignature);
        }
        let declared = reader.u32_le()? as usize;
        let index_offset = reader.u32_le()? as usize;
        if declared != bytes.len() {
            return Err(ArchiveError::LengthMismatch {
                declared,
                actual: bytes.len(),
            });
        }
        if index_offset < 12 || index_offset > bytes.len() {
            return Err(ArchiveError::InvalidIndexOffset(index_offset));
        }
        let index = &bytes[index_offset..];
        if index.len() > MAX_INDEX_BYTES {
            return Err(ArchiveError::LimitExceeded("index bytes"));
        }
        let mut header = Reader::new(index);
        let marker = header.u32_le()?;
        if marker != 10 {
            return Err(ArchiveError::UnsupportedIndexMarker(marker));
        }
        header.take(BUCKETS * 4)?;
        if !index.len().is_multiple_of(4) {
            return Err(ArchiveError::IndexOverlapOrUnexplainedBytes(index.len()));
        }
        // Each distinct aligned node consumes at least 16 bytes. Both storage
        // and work bounds derive from checked physical input, never a count.
        let maximum_nodes = ((index.len() - TABLE_BYTES) / 16).min(MAX_ENTRIES);
        let mut seen = Vec::new();
        seen.try_reserve_exact(index.len() / 4)
            .map_err(|_| ArchiveError::AllocationFailed)?;
        seen.resize(index.len() / 4, false);
        let mut entries = Vec::new();
        for bucket in 0..BUCKETS {
            let mut node = word(index, 4 + bucket * 4)? as usize;
            while node != 0 {
                if node < TABLE_BYTES || !node.is_multiple_of(4) || node >= index.len() {
                    return Err(ArchiveError::InvalidNodeOffset(node));
                }
                if seen[node / 4] {
                    return Err(ArchiveError::RepeatedNode(node));
                }
                seen[node / 4] = true;
                if entries.len() >= maximum_nodes {
                    return Err(ArchiveError::LimitExceeded("entry count"));
                }
                let mut fields = Reader::new(&index[node..]);
                let next = fields.u32_le()? as usize;
                let offset = fields.u32_le()? as usize;
                let length = fields.u32_le()? as usize;
                let name_start = node
                    .checked_add(12)
                    .ok_or(ArchiveError::ArithmeticOverflow)?;
                let search_end = name_start
                    .checked_add(MAX_NAME_BYTES + 1)
                    .ok_or(ArchiveError::ArithmeticOverflow)?
                    .min(index.len());
                let tail = index
                    .get(name_start..search_end)
                    .ok_or(ArchiveError::InvalidName(node))?;
                let name_length = tail
                    .iter()
                    .position(|byte| *byte == 0)
                    .ok_or(ArchiveError::InvalidName(node))?;
                let raw_name = &tail[..name_length];
                if !supported_name(raw_name) {
                    return Err(ArchiveError::InvalidName(node));
                }
                let name =
                    std::str::from_utf8(raw_name).map_err(|_| ArchiveError::InvalidName(node))?;
                if name_bucket(name) != bucket {
                    return Err(ArchiveError::WrongBucket { node, bucket });
                }
                let name_end = name_start
                    .checked_add(name_length + 1)
                    .ok_or(ArchiveError::ArithmeticOverflow)?;
                let node_end = name_end
                    .checked_add(3)
                    .ok_or(ArchiveError::ArithmeticOverflow)?
                    & !3;
                let padding = index
                    .get(name_end..node_end)
                    .ok_or(ArchiveError::InvalidName(node))?;
                let end = offset
                    .checked_add(length)
                    .ok_or(ArchiveError::ArithmeticOverflow)?;
                if offset < 12 || end > index_offset {
                    return Err(ArchiveError::InvalidPayloadRange { offset, length });
                }
                let data = &bytes[offset..end];
                let kind = identify(data);
                let nested_length = if matches!(
                    kind,
                    FileKind::Directory | FileKind::Sprite | FileKind::Image | FileKind::Landscape
                ) {
                    let declared = word(data, 4)?;
                    if declared as usize != length {
                        return Err(ArchiveError::NestedLengthMismatch {
                            offset,
                            declared: declared as usize,
                            actual: length,
                        });
                    }
                    Some(declared)
                } else {
                    None
                };
                entries
                    .try_reserve(1)
                    .map_err(|_| ArchiveError::AllocationFailed)?;
                entries.push(ArchiveEntry {
                    name,
                    bucket,
                    offset,
                    node_offset: node,
                    data,
                    kind,
                    nested_length,
                    index_padding: padding,
                });
                node = next;
            }
        }
        entries.sort_unstable_by_key(|entry| entry.node_offset);
        let mut expected = TABLE_BYTES;
        for entry in &entries {
            if entry.node_offset != expected {
                return Err(ArchiveError::IndexOverlapOrUnexplainedBytes(
                    entry.node_offset,
                ));
            }
            expected = entry.node_offset + 12 + entry.name.len() + 1 + entry.index_padding.len();
        }
        if expected != index.len() {
            return Err(ArchiveError::IndexOverlapOrUnexplainedBytes(expected));
        }
        entries.sort_unstable_by_key(|entry| entry.offset);
        let mut end = 12;
        let mut unindexed = 0;
        for entry in &entries {
            if entry.data.is_empty() {
                continue;
            }
            if entry.offset < end {
                return Err(ArchiveError::PayloadOverlap(entry.offset));
            }
            unindexed += entry.offset - end;
            end = entry.offset + entry.data.len();
        }
        unindexed += index_offset - end;
        entries.sort_unstable_by_key(|entry| entry.name);
        if entries.windows(2).any(|pair| pair[0].name == pair[1].name) {
            return Err(ArchiveError::DuplicateName);
        }
        Ok(Self {
            index_marker: marker,
            index_offset,
            index_bytes: index,
            entries,
            unindexed_payload_bytes: unindexed,
        })
    }

    pub fn entries(&self) -> &[ArchiveEntry<'a>] {
        &self.entries
    }

    pub fn get(&self, name: &str) -> Option<&ArchiveEntry<'a>> {
        let bucket = name_bucket(name);
        self.entries
            .iter()
            .find(|entry| entry.bucket == bucket && entry.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn fixture(resources: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
        let mut offsets = Vec::new();
        for (_, data) in resources {
            offsets.push(bytes.len());
            bytes.extend_from_slice(data);
        }
        let base = bytes.len();
        bytes.resize(base + TABLE_BYTES, 0);
        put(&mut bytes, base, 10);
        for (position, (name, data)) in resources.iter().enumerate() {
            let node = bytes.len() - base;
            let bucket = name_bucket(name);
            let previous = word(&bytes[base..], 4 + bucket * 4).unwrap();
            put(&mut bytes, base + 4 + bucket * 4, node as u32);
            bytes.extend_from_slice(&previous.to_le_bytes());
            bytes.extend_from_slice(&(offsets[position] as u32).to_le_bytes());
            bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            while !(bytes.len() - base).is_multiple_of(4) {
                bytes.push(0xa5);
            }
        }
        let length = bytes.len() as u32;
        put(&mut bytes, 4, length);
        put(&mut bytes, 8, base as u32);
        bytes
    }

    #[test]
    fn owned_directory_rebinds_exact_checked_ranges_after_source_is_dropped() {
        use std::sync::Arc;
        let source = fixture(&[("data\\one.txt", b"payload"), ("two.txt", b"xyz")]);
        let owned = OwnedDirectory::parse(Arc::from(source.as_slice())).unwrap();
        assert_eq!(owned.view(), Directory::parse(&source).unwrap());
        assert!(owned.retained_bytes() >= source.len());
        let clone = owned.clone();
        drop(owned);
        drop(source);
        assert_eq!(clone.view().get("DATA\\ONE.TXT").unwrap().data, b"payload");
        for end in 0..clone.bytes().len() {
            assert_eq!(
                OwnedDirectory::parse(Arc::from(&clone.bytes()[..end])).unwrap_err(),
                Directory::parse(&clone.bytes()[..end]).unwrap_err()
            );
        }
    }

    #[test]
    fn indexes_borrowed_payloads_with_relative_alignment_and_case_folded_lookup() {
        let bytes = fixture(&[("data\\one.txt", b"a"), ("two.txt", b"xyz")]);
        let archive = Directory::parse(&bytes).unwrap();
        let entry = archive.get("DATA\\ONE.TXT").unwrap();
        assert_eq!(entry.data, b"a");
        assert_eq!(entry.data.as_ptr(), bytes[12..].as_ptr());
        assert_eq!(archive.entries().len(), 2);
        assert_eq!(archive.unindexed_payload_bytes, 0);
        assert_eq!(archive.index_marker, 10);
        assert!(entry.index_padding.iter().all(|byte| *byte == 0xa5));
    }

    #[test]
    fn rejects_every_truncated_archive() {
        let bytes = fixture(&[("one.txt", b"payload")]);
        for end in 0..bytes.len() {
            assert!(Directory::parse(&bytes[..end]).is_err(), "prefix {end}");
        }
    }

    #[test]
    fn rejects_cycles_and_shared_bucket_nodes() {
        let mut bytes = fixture(&[("one.txt", b"a")]);
        let base = word(&bytes, 8).unwrap() as usize;
        put(&mut bytes, base + TABLE_BYTES, TABLE_BYTES as u32);
        assert_eq!(
            Directory::parse(&bytes),
            Err(ArchiveError::RepeatedNode(TABLE_BYTES))
        );
        let mut bytes = fixture(&[("one.txt", b"a")]);
        let bucket = name_bucket("one.txt");
        let other = (bucket + 1) % BUCKETS;
        put(&mut bytes, base + 4 + other * 4, TABLE_BYTES as u32);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::RepeatedNode(_)) | Err(ArchiveError::WrongBucket { .. })
        ));
    }

    #[test]
    fn rejects_invalid_index_marker_and_excessive_count_profile() {
        let mut bytes = fixture(&[]);
        let base = word(&bytes, 8).unwrap() as usize;
        put(&mut bytes, base, u32::MAX);
        assert_eq!(
            Directory::parse(&bytes),
            Err(ArchiveError::UnsupportedIndexMarker(u32::MAX))
        );
        put(&mut bytes, base, 10);
        put(&mut bytes, base + 4, TABLE_BYTES as u32);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::InvalidNodeOffset(_))
        ));
    }

    #[test]
    fn rejects_payload_overlaps_and_impossible_sizes() {
        let mut bytes = fixture(&[("one.txt", b"ab"), ("two.txt", b"cd")]);
        let archive = Directory::parse(&bytes).unwrap();
        let second = archive.get("two.txt").unwrap().node_offset;
        let base = archive.index_offset;
        put(&mut bytes, base + second + 4, 13);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::PayloadOverlap(_))
        ));
        put(&mut bytes, base + second + 8, u32::MAX);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::InvalidPayloadRange { .. }) | Err(ArchiveError::ArithmeticOverflow)
        ));
    }

    #[test]
    fn rejects_unsafe_paths_duplicates_and_wrong_buckets() {
        for name in [
            "../one",
            "c:\\one",
            "\\one",
            "a\\..\\b",
            "a//b",
            "Upper.txt",
        ] {
            assert!(matches!(
                Directory::parse(&fixture(&[(name, b"a")])),
                Err(ArchiveError::InvalidName(_))
            ));
        }
        assert_eq!(
            Directory::parse(&fixture(&[("one", b"a"), ("one", b"b")])),
            Err(ArchiveError::DuplicateName)
        );
        let mut bytes = fixture(&[("one", b"a")]);
        let base = word(&bytes, 8).unwrap() as usize;
        let bucket = name_bucket("one");
        let other = (bucket + 1) % BUCKETS;
        put(&mut bytes, base + 4 + bucket * 4, 0);
        put(&mut bytes, base + 4 + other * 4, TABLE_BYTES as u32);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::WrongBucket { .. })
        ));
    }

    #[test]
    fn rejects_nested_length_claims_without_expanding_payloads() {
        let mut payload = b"SPR\x1a".to_vec();
        payload.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            Directory::parse(&fixture(&[("one.spr", &payload)])),
            Err(ArchiveError::NestedLengthMismatch { .. })
        ));
        payload[4..8].copy_from_slice(&8_u32.to_le_bytes());
        let bytes = fixture(&[("one.spr", &payload)]);
        let archive = Directory::parse(&bytes).unwrap();
        assert_eq!(archive.entries()[0].nested_length, Some(8));
        assert_eq!(archive.entries()[0].data.len(), 8);
    }

    #[test]
    fn rejects_unreachable_index_bytes_and_out_of_range_links() {
        let mut bytes = fixture(&[("one", b"a")]);
        bytes.extend_from_slice(&[0; 16]);
        let length = bytes.len() as u32;
        put(&mut bytes, 4, length);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::IndexOverlapOrUnexplainedBytes(_))
        ));
        let base = word(&bytes, 8).unwrap() as usize;
        put(&mut bytes, base + TABLE_BYTES, u32::MAX);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::InvalidNodeOffset(_))
        ));
    }

    #[test]
    fn rejects_node_misalignment_but_accepts_unaligned_file_index() {
        let mut bytes = fixture(&[("one.txt", b"a")]);
        let base = word(&bytes, 8).unwrap() as usize;
        assert_ne!(base % 4, 0);
        assert!(Directory::parse(&bytes).is_ok());
        put(
            &mut bytes,
            base + 4 + name_bucket("one.txt") * 4,
            (TABLE_BYTES + 1) as u32,
        );
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::InvalidNodeOffset(_))
        ));
    }

    #[test]
    fn rejects_short_nested_headers_and_truncated_bucket_tables() {
        assert!(matches!(
            Directory::parse(&fixture(&[("one.img", b"IMG\x1a")])),
            Err(ArchiveError::Truncated(_))
        ));
        let mut bytes = fixture(&[]);
        bytes.truncate(bytes.len() - 4);
        let length = bytes.len() as u32;
        put(&mut bytes, 4, length);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::Truncated(_))
        ));
    }
}
