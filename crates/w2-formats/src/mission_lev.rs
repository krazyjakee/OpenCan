//! Bounded gzip mission LEVs. Strict integrity is the default. Compatibility
//! applies only to exact fingerprinted supplied files with the recovered CRC bug.

use crate::legacy_terrain::{
    LegacyTerrainRecord, MAX_TERRAIN_RECORD_BYTES, TerrainGraphic, TerrainImportError,
};
use flate2::{Decompress, FlushDecompress, Status};
use sha2::{Digest, Sha256};

mod known_crc;

pub const MAX_COMPRESSED_LEV_BYTES: usize = 256 * 1024;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CrcPolicy {
    #[default]
    Strict,
    KnownOriginalMissions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integrity {
    StandardCrc,
    KnownOriginalWriterCrc { declared: u32, standard: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionLevError {
    Size,
    Header,
    UnsupportedHeader,
    Deflate,
    IncompleteOrTrailingDeflate,
    UncompressedSize,
    CrcMismatch { declared: u32, computed: u32 },
    Payload(TerrainImportError),
}
debug_error!(MissionLevError, "invalid or unsupported mission LEV");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionLev {
    payload: Vec<u8>,
    integrity: Integrity,
}

impl MissionLev {
    pub fn parse(bytes: &[u8]) -> Result<Self, MissionLevError> {
        Self::parse_with_policy(bytes, CrcPolicy::Strict)
    }

    pub fn parse_with_policy(bytes: &[u8], policy: CrcPolicy) -> Result<Self, MissionLevError> {
        decode(bytes, policy, &known_crc::SHA256)
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
    pub fn integrity(&self) -> Integrity {
        self.integrity
    }
    pub fn record(&self) -> LegacyTerrainRecord<'_> {
        LegacyTerrainRecord::parse(&self.payload).expect("validated immutable mission payload")
    }
}

fn decode(
    bytes: &[u8],
    policy: CrcPolicy,
    known: &[[u8; 32]],
) -> Result<MissionLev, MissionLevError> {
    if bytes.len() > MAX_COMPRESSED_LEV_BYTES {
        return Err(MissionLevError::Size);
    }
    if bytes.len() < 18 || bytes[..3] != [0x1f, 0x8b, 8] {
        return Err(MissionLevError::Header);
    }
    if bytes[3] != 0 {
        return Err(MissionLevError::UnsupportedHeader);
    }
    let footer = bytes.len() - 8;
    let declared_crc = crate::le_u32(bytes, footer);
    let size = crate::le_u32(bytes, footer + 4) as usize;
    if size > MAX_TERRAIN_RECORD_BYTES {
        return Err(MissionLevError::Size);
    }
    // One spare byte detects expansion beyond ISIZE. No unbounded Read-to-end,
    // concatenated member handling or allocation from dimensions is involved.
    let mut payload = vec![0; size + 1];
    let deflate = &bytes[10..footer];
    let mut decoder = Decompress::new(false);
    let status = decoder
        .decompress(deflate, &mut payload, FlushDecompress::Finish)
        .map_err(|_| MissionLevError::Deflate)?;
    if status != Status::StreamEnd || decoder.total_in() != deflate.len() as u64 {
        return Err(MissionLevError::IncompleteOrTrailingDeflate);
    }
    if decoder.total_out() != size as u64 {
        return Err(MissionLevError::UncompressedSize);
    }
    payload.truncate(size);
    let computed = crc32(0, &payload);
    let integrity = if computed == declared_crc {
        Integrity::StandardCrc
    } else {
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        if policy != CrcPolicy::KnownOriginalMissions
            || !known.contains(&digest)
            || legacy_archive_crc(&payload) != declared_crc
        {
            return Err(MissionLevError::CrcMismatch {
                declared: declared_crc,
                computed,
            });
        }
        Integrity::KnownOriginalWriterCrc {
            declared: declared_crc,
            standard: computed,
        }
    };
    let record = LegacyTerrainRecord::parse(&payload).map_err(MissionLevError::Payload)?;
    if matches!(integrity, Integrity::KnownOriginalWriterCrc { .. })
        && !matches!(record.graphic, TerrainGraphic::EmbeddedMask { .. })
    {
        return Err(MissionLevError::CrcMismatch {
            declared: declared_crc,
            computed,
        });
    }
    Ok(MissionLev { payload, integrity })
}

pub(crate) fn crc32(previous: u32, bytes: &[u8]) -> u32 {
    let mut crc = !previous;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

/// Selected original 4 KiB archive chronology. The full aligned body passes a
/// truncated 16-bit count to CRC; the small final buffer is checked separately.
fn legacy_archive_crc(payload: &[u8]) -> u32 {
    let aligned = payload.len() / 4096 * 4096;
    crc32(crc32(0, &payload[..aligned & 0xffff]), &payload[aligned..])
}

#[cfg(test)]
mod tests;
