//! Synthetic byte builders shared by unit tests. They encode no original
//! assets and deliberately permit malformed declarations.

use crate::game_config::{LAYOUT_TAG, RECORD_BYTES};
use crate::schemes::{WEAPON_RECORD_BYTES, WEAPON_SCHEME_BYTES};
use crate::sprite::OBSERVED_SPRITE_MARKER;
use crate::sprite_layout::SpriteFrameRecord;

/// Complete GAME record of `fill` bytes behind the supported 12-byte header.
pub(crate) fn game_record(fill: u8) -> Vec<u8> {
    let mut bytes = vec![fill; RECORD_BYTES];
    bytes[..4].copy_from_slice(b"GAME");
    bytes[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&LAYOUT_TAG.to_le_bytes());
    bytes
}

/// Complete weapon scheme of `fill` bytes with the observed marker at 16..24.
pub(crate) fn wep(fill: u8) -> Vec<u8> {
    let mut bytes = vec![fill; WEAPON_SCHEME_BYTES];
    bytes[16..24].copy_from_slice(b"WEPFILE\0");
    bytes
}

/// Store one row word at its file offset `24 + row * 140 + word * 4`.
pub(crate) fn set_wep_word(bytes: &mut [u8], row: usize, word: usize, value: u32) {
    let start = 24 + row * WEAPON_RECORD_BYTES + word * 4;
    bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
}

pub(crate) fn frame(word: u32, left: i16, top: i16, right: i16, bottom: i16) -> SpriteFrameRecord {
    SpriteFrameRecord {
        word,
        left,
        top,
        right,
        bottom,
    }
}

/// Synthetic SPR record; `finish` stores the declared length at bytes 4..8.
pub(crate) struct Spr(Vec<u8>);

impl Spr {
    /// Signature, NUL-terminated name, marker, `palette.len() / 3` and palette.
    pub(crate) fn new(name: &[u8], marker: u16, palette: &[u8]) -> Self {
        let mut bytes = b"SPR\x1a\0\0\0\0".to_vec();
        bytes.extend_from_slice(name);
        bytes.push(0);
        bytes.extend_from_slice(&marker.to_le_bytes());
        bytes.extend_from_slice(&((palette.len() / 3) as u16).to_le_bytes());
        bytes.extend_from_slice(palette);
        Self(bytes)
    }

    /// Observed `0xc008` profile with 80 synthetic `0x42` triplets.
    pub(crate) fn observed(name: &[u8]) -> Self {
        Self::new(name, OBSERVED_SPRITE_MARKER, &[0x42; 240])
    }

    /// Auxiliary record count followed by its three-word records.
    pub(crate) fn auxiliary(mut self, records: &[[u32; 3]]) -> Self {
        self.0
            .extend_from_slice(&(records.len() as u16).to_le_bytes());
        for word in records.as_flattened() {
            self.0.extend_from_slice(&word.to_le_bytes());
        }
        self
    }

    /// Aggregate word, three fields and frame count, then the frame records.
    pub(crate) fn frames(
        mut self,
        word: u32,
        fields: [u16; 3],
        frames: &[SpriteFrameRecord],
    ) -> Self {
        self.0.extend_from_slice(&word.to_le_bytes());
        for field in fields.into_iter().chain([frames.len() as u16]) {
            self.0.extend_from_slice(&field.to_le_bytes());
        }
        for frame in frames {
            self.0.extend_from_slice(&frame.word.to_le_bytes());
            for coordinate in [frame.left, frame.top, frame.right, frame.bottom] {
                self.0.extend_from_slice(&coordinate.to_le_bytes());
            }
        }
        self
    }

    pub(crate) fn finish(mut self, blob: &[u8]) -> Vec<u8> {
        self.0.extend_from_slice(blob);
        let declared = self.0.len() as u32;
        self.0[4..8].copy_from_slice(&declared.to_le_bytes());
        self.0
    }
}
