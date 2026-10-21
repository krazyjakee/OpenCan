use super::*;
use sha2::{Digest, Sha256};
const MAGIC: &[u8; 8] = b"W2SCHMS\0";
/// Native header and the newest version this build writes; a stored record
/// with a newer version is kept rather than replaced (REL-05).
pub(super) const NATIVE_HEADER: ([u8; 8], u32) = (*MAGIC, 1);
impl SchemeLibrary {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        if self.copies.len() > MAX_SCHEMES {
            return Err("Too many scheme records".to_owned());
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&(self.copies.len() as u32).to_le_bytes());
        for copy in &self.copies {
            safe_name(&copy.name)?;
            copy.kind.validate(copy.bytes())?;
            bytes.push(match copy.kind {
                SchemeKind::Options => 1,
                SchemeKind::Weapons => 2,
            });
            bytes.push(copy.name.len() as u8);
            bytes.extend_from_slice(&[0, 0]);
            bytes.extend_from_slice(&(copy.bytes.len() as u32).to_le_bytes());
            bytes.extend_from_slice(copy.name.as_bytes());
            bytes.extend_from_slice(copy.bytes());
        }
        if bytes.len() + 32 > MAX_BYTES {
            return Err("Scheme library exceeds 1 MiB".to_owned());
        }
        bytes.extend_from_slice(&Sha256::digest(&bytes));
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 48 || bytes.len() > MAX_BYTES || &bytes[..8] != MAGIC {
            return Err(
                "Invalid or oversized native scheme library; previous schemes retained.".to_owned(),
            );
        }
        if u32::from_le_bytes(bytes[8..12].try_into().expect("header")) != 1 {
            return Err("Unsupported native scheme library version".to_owned());
        }
        let count = u32::from_le_bytes(bytes[12..16].try_into().expect("header")) as usize;
        if count > MAX_SCHEMES {
            return Err("Counted oversized scheme library".to_owned());
        }
        let end = bytes.len() - 32;
        if Sha256::digest(&bytes[..end]).as_slice() != &bytes[end..] {
            return Err("Scheme library checksum failed".to_owned());
        }
        let mut rest = &bytes[16..end];
        let mut copies: Vec<SchemeCopy> = Vec::with_capacity(count);
        for _ in 0..count {
            let header = rest.get(..8).ok_or("Truncated scheme record header")?;
            let kind = match header[0] {
                1 => SchemeKind::Options,
                2 => SchemeKind::Weapons,
                _ => return Err("Unknown native scheme kind".to_owned()),
            };
            if header[2..4] != [0, 0] {
                return Err("Unsupported scheme record flags".to_owned());
            }
            let name_len = usize::from(header[1]);
            let size = u32::from_le_bytes(header[4..8].try_into().expect("record")) as usize;
            if !(1..=MAX_NAME_UTF8_BYTES).contains(&name_len) || size > 5344 {
                return Err("Counted oversized scheme record".to_owned());
            }
            rest = &rest[8..];
            let name = std::str::from_utf8(rest.get(..name_len).ok_or("Truncated scheme name")?)
                .map_err(|_| "Invalid scheme name encoding")?;
            rest = &rest[name_len..];
            let payload = rest.get(..size).ok_or("Truncated scheme payload")?;
            let copy = SchemeCopy::new(name, kind, payload)?;
            let key = name_case_key(name)?;
            for previous in &copies {
                if previous.kind == kind && name_case_key(&previous.name)? == key {
                    return Err("Duplicate scheme name".to_owned());
                }
            }
            copies.push(copy);
            rest = &rest[size..];
        }
        if !rest.is_empty() {
            return Err("Trailing native scheme data".to_owned());
        }
        Ok(Self { copies })
    }
}
