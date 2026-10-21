//! Synthetic GAME/WEP builders shared by integration tests; no original assets.
// Each integration test crate uses a different subset of these builders.
#![allow(dead_code)]

use w2_formats::game_config::{LAYOUT_TAG, RECORD_BYTES};
use w2_formats::schemes::{WEAPON_RECORD_BYTES, WEAPON_SCHEME_BYTES};

/// Write the supported GAME signature, record length and layout tag.
pub fn game_header(bytes: &mut [u8]) {
    bytes[..4].copy_from_slice(b"GAME");
    bytes[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&LAYOUT_TAG.to_le_bytes());
}

/// Complete GAME record of `fill` bytes behind the supported header.
pub fn game_record(fill: u8) -> Vec<u8> {
    let mut bytes = vec![fill; RECORD_BYTES];
    game_header(&mut bytes);
    bytes
}

/// Complete weapon scheme of `fill` bytes with the observed marker at 16..24.
pub fn wep(fill: u8) -> Vec<u8> {
    let mut bytes = vec![fill; WEAPON_SCHEME_BYTES];
    bytes[16..24].copy_from_slice(b"WEPFILE\0");
    bytes
}

/// Store one row word at its file offset `24 + row * 140 + word * 4`.
pub fn set_wep_word(bytes: &mut [u8], row: usize, word: usize, value: u32) {
    let start = 24 + row * WEAPON_RECORD_BYTES + word * 4;
    bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
}
