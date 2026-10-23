//! The two portable release layouts, read in memory: a gzipped ustar tar
//! (Linux) and a stored or deflated zip (Windows and macOS). Only what the
//! release tools write is accepted: regular files and folders, relative
//! paths, no links and no zip64.
use flate2::read::{DeflateDecoder, GzDecoder};
use std::io::Read;

const MAX_ENTRIES: usize = 64;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

/// One file from an archive. Folders are implied by paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Relative, `/`-separated.
    pub path: String,
    /// Unix permission bits; 0o644 when the archive records none.
    pub mode: u32,
    pub data: Vec<u8>,
}

fn malformed(what: &str) -> String {
    format!("The downloaded archive is malformed: {what}.")
}

fn check_path(path: &str) -> Result<(), String> {
    let valid = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    if valid {
        Ok(())
    } else {
        Err(malformed("an unsafe path"))
    }
}

fn bounded_read(reader: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| malformed("bad compression"))?;
    if bytes.len() as u64 > limit {
        return Err(malformed("too large"));
    }
    Ok(bytes)
}

fn octal(field: &[u8]) -> Result<u64, String> {
    let text = field
        .iter()
        .take_while(|byte| **byte != 0 && **byte != b' ')
        .map(|byte| *byte as char)
        .collect::<String>();
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(&text, 8).map_err(|_| malformed("a bad tar number"))
}

fn text(field: &[u8]) -> Result<&str, String> {
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).map_err(|_| malformed("a non-UTF-8 name"))
}

pub(crate) fn tar_gz(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let tar = bounded_read(GzDecoder::new(bytes), MAX_UNPACKED_BYTES)?;
    let mut entries = Vec::new();
    let mut offset = 0;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|byte| *byte == 0) {
            return Ok(entries);
        }
        if &header[257..262] != b"ustar" {
            return Err(malformed("not a ustar tar"));
        }
        let size = octal(&header[124..136])? as usize;
        let prefix = text(&header[345..500])?;
        let name = text(&header[0..100])?;
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let data_start = offset + 512;
        let data_end = data_start
            .checked_add(size)
            .filter(|end| *end <= tar.len())
            .ok_or_else(|| malformed("a truncated tar"))?;
        match header[156] {
            b'0' | 0 => {
                check_path(&path)?;
                if entries.len() == MAX_ENTRIES {
                    return Err(malformed("too many files"));
                }
                entries.push(Entry {
                    path,
                    mode: octal(&header[100..108])? as u32 & 0o777,
                    data: tar[data_start..data_end].to_vec(),
                });
            }
            b'5' => check_path(path.trim_end_matches('/'))?,
            _ => return Err(malformed("an unsupported tar entry")),
        }
        offset = data_start + size.div_ceil(512) * 512;
    }
    Err(malformed("a tar without its end"))
}

fn u16_at(bytes: &[u8], at: usize) -> Result<usize, String> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
        .ok_or_else(|| malformed("a truncated zip"))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| malformed("a truncated zip"))
}

pub(crate) fn zip(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    // The end record sits in the last 22 bytes plus at most a 64 KiB comment.
    let earliest = bytes.len().saturating_sub(22 + 0xffff);
    let end = (earliest..=bytes.len().saturating_sub(22))
        .rev()
        .find(|at| bytes[*at..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or_else(|| malformed("no zip directory"))?;
    let count = u16_at(bytes, end + 10)?;
    let mut at = u32_at(bytes, end + 16)? as usize;
    if count > MAX_ENTRIES {
        return Err(malformed("too many files"));
    }
    let mut entries = Vec::new();
    let mut unpacked = 0u64;
    for _ in 0..count {
        if u32_at(bytes, at)? != 0x0201_4b50 {
            return Err(malformed("a bad zip directory"));
        }
        let made_by_unix = u16_at(bytes, at + 4)? >> 8 == 3;
        let flags = u16_at(bytes, at + 8)?;
        let method = u16_at(bytes, at + 10)?;
        let packed = u32_at(bytes, at + 20)? as usize;
        let size = u32_at(bytes, at + 24)? as u64;
        let name_len = u16_at(bytes, at + 28)?;
        let skip = name_len + u16_at(bytes, at + 30)? + u16_at(bytes, at + 32)?;
        let external = u32_at(bytes, at + 38)?;
        let local = u32_at(bytes, at + 42)? as usize;
        let name = bytes
            .get(at + 46..at + 46 + name_len)
            .ok_or_else(|| malformed("a truncated zip"))?;
        let name = std::str::from_utf8(name).map_err(|_| malformed("a non-UTF-8 name"))?;
        at += 46 + skip;
        if flags & 1 != 0 {
            return Err(malformed("an encrypted file"));
        }
        if let Some(folder) = name.strip_suffix('/') {
            check_path(folder)?;
            continue;
        }
        check_path(name)?;
        if u32_at(bytes, local)? != 0x0403_4b50 {
            return Err(malformed("a bad zip entry"));
        }
        let start = local + 30 + u16_at(bytes, local + 26)? + u16_at(bytes, local + 28)?;
        let packed = bytes
            .get(
                start
                    ..start
                        .checked_add(packed)
                        .ok_or_else(|| malformed("a bad size"))?,
            )
            .ok_or_else(|| malformed("a truncated zip"))?;
        unpacked += size;
        if unpacked > MAX_UNPACKED_BYTES {
            return Err(malformed("too large"));
        }
        let data = match method {
            0 => packed.to_vec(),
            8 => bounded_read(DeflateDecoder::new(packed), size)?,
            _ => return Err(malformed("an unsupported compression")),
        };
        if data.len() as u64 != size {
            return Err(malformed("a file of the wrong size"));
        }
        let mode = if made_by_unix && external >> 16 != 0 {
            (external >> 16) & 0o777
        } else {
            0o644
        };
        entries.push(Entry {
            path: name.to_owned(),
            mode,
            data,
        });
    }
    Ok(entries)
}
