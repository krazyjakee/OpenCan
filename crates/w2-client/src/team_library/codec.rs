use super::*;
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 8] = b"W2TEAMS\0";
/// Native header and the newest version this build writes; a stored record
/// with a newer version is kept rather than replaced (REL-05).
pub(super) const NATIVE_HEADER: ([u8; 8], u32) = (*MAGIC, 2);
const HEADER: usize = 64;
const LEGACY_HEADER: usize = 24;
const ENTRY: usize = 8 + TEAM_RECORD_BYTES;
pub(super) const MAX_BYTES: usize = HEADER + MAX_TEAM_RECORDS * ENTRY + 32;

impl TeamLibrary {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER + self.teams.len() * ENTRY + 32);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&(self.teams.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.next_id.to_le_bytes());
        bytes.extend_from_slice(&self.next_competition_id.to_le_bytes());
        bytes.extend_from_slice(&self.last_competition_digest);
        for team in &self.teams {
            bytes.extend_from_slice(&team.id.to_le_bytes());
            bytes.extend_from_slice(&team.bytes);
        }
        let digest = Sha256::digest(&bytes);
        bytes.extend_from_slice(&digest);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < LEGACY_HEADER + 32 || bytes.len() > MAX_BYTES || &bytes[..8] != MAGIC {
            return Err(
                "Invalid or oversized native team library. Existing teams retained.".to_owned(),
            );
        }
        let header = match u32::from_le_bytes(bytes[8..12].try_into().expect("header")) {
            1 => LEGACY_HEADER,
            2 => HEADER,
            _ => {
                return Err("Unsupported team library version. Existing teams retained.".to_owned());
            }
        };
        let count = u32::from_le_bytes(bytes[12..16].try_into().expect("header")) as usize;
        if count > MAX_TEAM_RECORDS || bytes.len() != header + count * ENTRY + 32 {
            return Err("Truncated or extended team library.".to_owned());
        }
        let body = &bytes[..bytes.len() - 32];
        if Sha256::digest(body).as_slice() != &bytes[bytes.len() - 32..] {
            return Err("Team library checksum failed. Existing teams retained.".to_owned());
        }
        let next_id = u64::from_le_bytes(bytes[16..24].try_into().expect("header"));
        if next_id == 0 {
            return Err("Invalid next team identity.".to_owned());
        }
        let (next_competition_id, last_competition_digest) = if header == HEADER {
            (
                u64::from_le_bytes(bytes[24..32].try_into().expect("header")),
                bytes[32..64].try_into().expect("header"),
            )
        } else {
            (1, [0; 32])
        };
        if next_competition_id == 0 {
            return Err("Invalid competition identity sequence.".to_owned());
        }
        let mut teams = Vec::<LibraryTeam>::with_capacity(count);
        for entry in body[header..].as_chunks::<ENTRY>().0 {
            let id = u64::from_le_bytes(entry[..8].try_into().expect("entry"));
            if id == 0 || id >= next_id || teams.iter().any(|team| team.id == id) {
                return Err("Invalid or repeated native team identity.".to_owned());
            }
            teams.push(LibraryTeam {
                id,
                bytes: entry[8..].try_into().expect("entry size"),
            });
        }
        Ok(Self {
            next_id,
            next_competition_id,
            last_competition_digest,
            teams,
        })
    }
}
