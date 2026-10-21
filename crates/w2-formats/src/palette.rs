//! Checked compact-index remapping from the original IMG reader's contract.
//!
//! Stored index zero maps to global slot zero. Compact triplet ordinal k uses
//! stored index k+1 and a caller-supplied global slot. Slot identity does not
//! determine RGB output, transparency, screen orientation or SPR semantics.

use std::fmt;

pub const MAX_COMPACT_MAPPINGS: usize = 255;
/// Conservative per-operation work bound, not an original allocator limit.
pub const MAX_REMAP_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteRemapError {
    TooManyMappings {
        entries: usize,
    },
    ByteLimitExceeded {
        bytes: usize,
    },
    UnmappedIndex {
        offset: usize,
        index: u8,
        entries: usize,
    },
}

impl fmt::Display for PaletteRemapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyMappings { entries } => write!(
                f,
                "Compact palette has {entries} mappings; at most {MAX_COMPACT_MAPPINGS} nonzero stored indices are supported."
            ),
            Self::ByteLimitExceeded { bytes } => write!(
                f,
                "Remapping {bytes} bytes exceeds the per-operation limit of {MAX_REMAP_BYTES}."
            ),
            Self::UnmappedIndex {
                offset,
                index,
                entries,
            } => write!(
                f,
                "Stored index {index} at byte {offset} has no mapping in a compact palette with {entries} entries."
            ),
        }
    }
}

impl std::error::Error for PaletteRemapError {}

/// Borrowed global slots for successive stored compact RGB triplet ordinals.
///
/// The original IMG reader calls its global palette allocator once per stored
/// triplet and places returned bytes into slots 1 through N of a remap table.
/// The caller supplies those resolved bytes explicitly here. Duplicate slots
/// and slot zero are preserved; no global palette initialization is invented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactIndexRemap<'a> {
    mapped_slots: &'a [u8],
}

impl<'a> CompactIndexRemap<'a> {
    pub fn new(mapped_slots: &'a [u8]) -> Result<Self, PaletteRemapError> {
        if mapped_slots.len() > MAX_COMPACT_MAPPINGS {
            return Err(PaletteRemapError::TooManyMappings {
                entries: mapped_slots.len(),
            });
        }
        Ok(Self { mapped_slots })
    }

    /// Resolve one stored index. Zero denotes slot identity, not an alpha rule.
    pub fn mapped_index(&self, index: u8) -> Option<u8> {
        if index == 0 {
            Some(0)
        } else {
            self.mapped_slots.get(usize::from(index) - 1).copied()
        }
    }

    /// Replace every supplied stored index with its global slot, in place.
    ///
    /// Validates the entire bounded slice before mutation, preserving the input
    /// on any error. No allocation occurs. Every byte is transformed once;
    /// output slot values are never interpreted again as source indices.
    ///
    /// The original indexed-image consumer also remaps aligned row padding.
    /// Callers choose the complete owned pixel/row extent here; this helper
    /// neither inserts alignment nor interprets a stride or image dimensions.
    pub fn remap_in_place(&self, indices: &mut [u8]) -> Result<(), PaletteRemapError> {
        if indices.len() > MAX_REMAP_BYTES {
            return Err(PaletteRemapError::ByteLimitExceeded {
                bytes: indices.len(),
            });
        }
        for (offset, &index) in indices.iter().enumerate() {
            if usize::from(index) > self.mapped_slots.len() {
                return Err(PaletteRemapError::UnmappedIndex {
                    offset,
                    index,
                    entries: self.mapped_slots.len(),
                });
            }
        }
        for index in indices {
            if *index != 0 {
                *index = self.mapped_slots[usize::from(*index) - 1];
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_compact_ordinals_one_based_and_keeps_zero_as_global_slot_zero() {
        let remap = CompactIndexRemap::new(&[13, 27, 91]).unwrap();
        let mut indices = [0, 1, 3, 2, 0];
        remap.remap_in_place(&mut indices).unwrap();
        assert_eq!(indices, [0, 13, 91, 27, 0]);
        assert_eq!(remap.mapped_index(0), Some(0));
        assert_eq!(remap.mapped_index(1), Some(13));
        assert_eq!(remap.mapped_index(3), Some(91));
        assert_eq!(remap.mapped_index(4), None);
    }

    #[test]
    fn accepts_duplicate_and_zero_global_slots_and_preserves_padded_rows() {
        let remap = CompactIndexRemap::new(&[9, 9, 0]).unwrap();
        let mut rows = [1, 2, 3, 0, 2, 1, 0, 0];
        remap.remap_in_place(&mut rows).unwrap();
        assert_eq!(rows, [9, 9, 0, 0, 9, 9, 0, 0]);
    }

    #[test]
    fn transforms_output_once_even_when_global_slots_are_source_indices() {
        let remap = CompactIndexRemap::new(&[2, 3, 1]).unwrap();
        let mut indices = [1, 2, 3];
        remap.remap_in_place(&mut indices).unwrap();
        assert_eq!(indices, [2, 3, 1]);
    }

    #[test]
    fn rejects_unmapped_indices_without_partially_changing_valid_prefix() {
        let remap = CompactIndexRemap::new(&[42, 43]).unwrap();
        let original = [1, 2, 0, 3, 255];
        let mut indices = original;
        assert_eq!(
            remap.remap_in_place(&mut indices),
            Err(PaletteRemapError::UnmappedIndex {
                offset: 3,
                index: 3,
                entries: 2,
            })
        );
        assert_eq!(indices, original);
    }

    #[test]
    fn permits_empty_palettes_only_for_reserved_zero_indices() {
        let remap = CompactIndexRemap::new(&[]).unwrap();
        assert_eq!(remap.remap_in_place(&mut []), Ok(()));
        assert_eq!(remap.remap_in_place(&mut [0, 0]), Ok(()));
        assert_eq!(remap.mapped_index(1), None);
        let mut indices = [0, 1];
        assert!(matches!(
            remap.remap_in_place(&mut indices),
            Err(PaletteRemapError::UnmappedIndex { offset: 1, .. })
        ));
        assert_eq!(indices, [0, 1]);
    }

    #[test]
    fn covers_all_256_source_byte_values_with_255_compact_mappings() {
        let mut slots = [17; MAX_COMPACT_MAPPINGS];
        slots[254] = 255;
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let mut indices: Vec<_> = (0..=255).collect();
        remap.remap_in_place(&mut indices).unwrap();
        assert_eq!(indices[0], 0);
        assert!(indices[1..255].iter().all(|index| *index == 17));
        assert_eq!(indices[255], 255);
        assert_eq!(remap.mapped_index(255), Some(255));
        assert!(matches!(
            CompactIndexRemap::new(&[0; MAX_COMPACT_MAPPINGS + 1]),
            Err(PaletteRemapError::TooManyMappings { entries: 256 })
        ));
    }

    #[test]
    fn enforces_work_limit_before_mutating_or_scanning_indices() {
        let remap = CompactIndexRemap::new(&[9]).unwrap();
        let mut indices = vec![1; MAX_REMAP_BYTES + 1];
        assert_eq!(
            remap.remap_in_place(&mut indices),
            Err(PaletteRemapError::ByteLimitExceeded {
                bytes: MAX_REMAP_BYTES + 1,
            })
        );
        assert!(indices.iter().all(|index| *index == 1));
    }
}
