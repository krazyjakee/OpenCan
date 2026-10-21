//! An immutable checked archive without self-referential borrows.
use super::{ArchiveEntry, ArchiveError, Directory};
use crate::FileKind;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct OwnedDirectory {
    bytes: Arc<[u8]>,
    marker: u32,
    index_offset: usize,
    entries: Vec<Entry>,
    unindexed: usize,
}

#[derive(Clone, Debug)]
struct Entry {
    name_start: usize,
    name_len: usize,
    bucket: usize,
    offset: usize,
    node_offset: usize,
    length: usize,
    kind: FileKind,
    nested_length: Option<u32>,
    padding_start: usize,
    padding_len: usize,
}

impl OwnedDirectory {
    pub fn parse(bytes: Arc<[u8]>) -> Result<Self, ArchiveError> {
        let checked = Directory::parse(&bytes)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(checked.entries().len())
            .map_err(|_| ArchiveError::AllocationFailed)?;
        for entry in checked.entries() {
            let name_start = checked.index_offset + entry.node_offset + 12;
            entries.push(Entry {
                name_start,
                name_len: entry.name.len(),
                bucket: entry.bucket,
                offset: entry.offset,
                node_offset: entry.node_offset,
                length: entry.data.len(),
                kind: entry.kind,
                nested_length: entry.nested_length,
                padding_start: name_start + entry.name.len() + 1,
                padding_len: entry.index_padding.len(),
            });
        }
        let marker = checked.index_marker;
        let index_offset = checked.index_offset;
        let unindexed = checked.unindexed_payload_bytes;
        Ok(Self {
            bytes,
            marker,
            index_offset,
            entries,
            unindexed,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Includes index storage; callers can bound a collection of checked archives.
    pub fn retained_bytes(&self) -> usize {
        self.bytes.len() + self.entries.capacity() * std::mem::size_of::<Entry>()
    }

    /// Bind only ranges proved by parse, to the same immutable bytes. No hash
    /// walk, sorting or payload/header validation is repeated by consumers.
    pub fn view(&self) -> Directory<'_> {
        Directory {
            index_marker: self.marker,
            index_offset: self.index_offset,
            index_bytes: &self.bytes[self.index_offset..],
            entries: self
                .entries
                .iter()
                .map(|entry| ArchiveEntry {
                    name: std::str::from_utf8(
                        &self.bytes[entry.name_start..entry.name_start + entry.name_len],
                    )
                    .expect("checked immutable archive name"),
                    bucket: entry.bucket,
                    offset: entry.offset,
                    node_offset: entry.node_offset,
                    data: &self.bytes[entry.offset..entry.offset + entry.length],
                    kind: entry.kind,
                    nested_length: entry.nested_length,
                    index_padding: &self.bytes
                        [entry.padding_start..entry.padding_start + entry.padding_len],
                })
                .collect(),
            unindexed_payload_bytes: self.unindexed,
        }
    }
}
