//! Immutable frontend WEP-to-GAME stores from original 0x428a9f.
//!
//! Every exposed offset is a GAME file offset (original object offset minus
//! 0x1c). Only the 363 observed stores are represented: no gap is initialized.
//! Raw low bits and explicit constants are packed without slider clamping,
//! guessed units or gameplay dispatch. The checked input stays unchanged.
//!
//! One deliberate departure: an unset Override fuse word is no override. The
//! original keeps its low byte, a 224 s fuse the number keys cannot change.

mod stores;

use stores::STORES;

use crate::weapon_scheme::WeaponSchemeWords;

pub const WEAPON_PROJECTION_STORES: usize = 363;

/// What schemes hold in every word their weapon does not use.
pub const UNSET_WEAPON_WORD: u32 = 0xe0e0_e0e0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponPacking {
    Low8,
    Low16,
    /// Compare the full source word to10 before narrowing to a byte.
    ExactTenToFf,
    /// Compare the full source word to [`UNSET_WEAPON_WORD`], then keep the
    /// low byte of anything else. Only the Override fuse stores use this.
    UnsetFuseToZero,
    Constant(u8),
}

#[derive(Clone, Copy, Debug)]
struct Store {
    row: u8,
    word: Option<u8>,
    offset: u16,
    packing: WeaponPacking,
}

impl Store {
    const fn width(self) -> usize {
        match self.packing {
            WeaponPacking::Low16 => 2,
            _ => 1,
        }
    }
}

/// A borrowed output store with its exact source-row/word identity.
#[derive(Clone, Copy, Debug)]
pub struct WeaponPatch<'a> {
    store: &'static Store,
    bytes: &'a [u8; 2],
}

impl<'a> WeaponPatch<'a> {
    pub fn game_offset(&self) -> usize {
        usize::from(self.store.offset)
    }
    pub fn source_row(&self) -> usize {
        usize::from(self.store.row)
    }
    /// Constants have no source word; their row identifies the packing block.
    pub fn source_word(&self) -> Option<usize> {
        self.store.word.map(usize::from)
    }
    pub fn packing(&self) -> WeaponPacking {
        self.store.packing
    }
    pub fn bytes(&self) -> &'a [u8] {
        &self.bytes[..self.store.width()]
    }
}

/// Fixed owned output storage, retaining no borrowed source or GAME buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeaponProjection {
    values: [[u8; 2]; WEAPON_PROJECTION_STORES],
}

impl WeaponProjection {
    pub fn from_scheme(scheme: WeaponSchemeWords<'_>) -> Self {
        let mut values = [[0; 2]; WEAPON_PROJECTION_STORES];
        for (store, output) in STORES.iter().zip(&mut values) {
            let value = match store.packing {
                WeaponPacking::Constant(value) => u32::from(value),
                _ => scheme
                    .word_at(
                        usize::from(store.row),
                        usize::from(store.word.expect("source word")),
                    )
                    .expect("proved checked row and word"),
            };
            let packed = match store.packing {
                WeaponPacking::ExactTenToFf if value == 10 => 0xff,
                WeaponPacking::UnsetFuseToZero if value == UNSET_WEAPON_WORD => 0,
                _ => value,
            };
            let bytes = packed.to_le_bytes();
            output.copy_from_slice(&bytes[..2]);
        }
        Self { values }
    }

    /// Original store order, including constants and non-ordinal row permutation.
    pub fn patches(
        &self,
    ) -> impl ExactSizeIterator<Item = WeaponPatch<'_>> + DoubleEndedIterator + '_ {
        STORES
            .iter()
            .zip(&self.values)
            .map(|(store, bytes)| WeaponPatch { store, bytes })
    }

    /// Only observed spans. Applying them must preserve every unlisted GAME byte.
    pub fn game_spans(
        &self,
    ) -> impl ExactSizeIterator<Item = (usize, &[u8])> + DoubleEndedIterator + '_ {
        self.patches()
            .map(|patch| (patch.game_offset(), patch.bytes()))
    }
}

#[cfg(test)]
mod tests;
