//! Original palette range initialization, exact color registration and enumeration.
//!
//! Constructor 0x45a070 fills an inclusive ascending free list. Registration
//! at 0x45a0e0 searches used order, then pops that list. Original RGB memory is
//! untouched by initialization, so unregistered slots have no assigned color
//! here. Slot identity alone establishes neither RGB8 output nor transparency.

use std::fmt;

pub const PALETTE_SLOTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteRangeError {
    pub first: u8,
    pub last: u8,
}

impl fmt::Display for PaletteRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Palette range {} through {} is reversed; the first slot must not exceed the last slot.",
            self.first, self.last
        )
    }
}

impl std::error::Error for PaletteRangeError {}

/// Fixed-capacity state for the recovered original palette methods.
///
/// Callers choose their inclusive slot range explicitly. Original game call
/// sites use ranges 1..=254 and 1..=255; neither supplies RGB values for excluded
/// slots. Registration preserves every channel's 16 bits and never quantizes.
/// All methods use bounded fixed storage with no heap allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRegistry {
    first: u8,
    last: u8,
    colors: [Option<[u16; 3]>; PALETTE_SLOTS],
    free_slots: [u8; PALETTE_SLOTS],
    free_count: usize,
    used_slots: [u8; PALETTE_SLOTS],
    used_count: usize,
    dirty: bool,
    enumeration_cursor: usize,
}

impl PaletteRegistry {
    /// Initialize an explicit ascending free list, with no known RGB entries.
    ///
    /// The checked byte endpoints bound the inclusive list at 256 slots.
    /// Reversed ranges reject rather than reproducing unsafe original counts.
    pub fn new(first: u8, last: u8) -> Result<Self, PaletteRangeError> {
        if first > last {
            return Err(PaletteRangeError { first, last });
        }
        let mut registry = Self {
            first,
            last,
            colors: [None; PALETTE_SLOTS],
            free_slots: [0; PALETTE_SLOTS],
            free_count: 0,
            used_slots: [0; PALETTE_SLOTS],
            used_count: 0,
            dirty: false,
            enumeration_cursor: 0,
        };
        for slot in first..=last {
            registry.free_slots[registry.free_count] = slot;
            registry.free_count += 1;
        }
        Ok(registry)
    }

    /// Return an existing exact match or register it in the last free slot.
    ///
    /// Exhaustion on a miss returns `None` without changing state. An existing
    /// match succeeds even when exhausted and preserves the dirty flag/cursor.
    pub fn register(&mut self, channels: [u16; 3]) -> Option<u8> {
        for &slot in self.used_slots() {
            if self.colors[usize::from(slot)] == Some(channels) {
                return Some(slot);
            }
        }
        if self.free_count == 0 {
            return None;
        }
        self.free_count -= 1;
        let slot = self.free_slots[self.free_count];
        self.used_slots[self.used_count] = slot;
        self.used_count += 1;
        self.colors[usize::from(slot)] = Some(channels);
        self.dirty = true;
        Some(slot)
    }

    /// Stored inclusive range, corresponding to original getter 0x45a1a0.
    pub fn range(&self) -> (u8, u8) {
        (self.first, self.last)
    }

    /// RGB channels are known only after this registry registered the slot.
    pub fn slot_rgb(&self, slot: u8) -> Option<[u16; 3]> {
        self.colors[usize::from(slot)]
    }

    /// Remaining slots in stack order; the last element is allocated next.
    pub fn free_slots(&self) -> &[u8] {
        &self.free_slots[..self.free_count]
    }

    /// Slots in first-registration order, which also controls exact-match search.
    pub fn used_slots(&self) -> &[u8] {
        &self.used_slots[..self.used_count]
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn enumeration_cursor(&self) -> usize {
        self.enumeration_cursor
    }

    /// Reset enumeration, then return the first used slot if present.
    ///
    /// Original 0x45a1c0 resets its cursor even when the used list is empty.
    pub fn first_used(&mut self) -> Option<(u8, [u16; 3])> {
        self.enumeration_cursor = 0;
        self.next_used()
    }

    /// Return the next used slot and advance the cursor only on success.
    ///
    /// Exhaustion preserves the cursor, matching original 0x45a220. New
    /// registrations append to the live list and can extend an enumeration.
    pub fn next_used(&mut self) -> Option<(u8, [u16; 3])> {
        let &slot = self.used_slots().get(self.enumeration_cursor)?;
        let channels = self.colors[usize::from(slot)]?;
        self.enumeration_cursor += 1;
        Some((slot, channels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_explicit_game_ranges_without_assigning_reserved_colors() {
        for last in [254, 255] {
            let mut registry = PaletteRegistry::new(1, last).unwrap();
            assert_eq!(registry.range(), (1, last));
            assert_eq!(registry.free_slots().len(), usize::from(last));
            assert_eq!(registry.free_slots().first(), Some(&1));
            assert_eq!(registry.free_slots().last(), Some(&last));
            assert!(
                registry
                    .free_slots()
                    .windows(2)
                    .all(|pair| pair[1] == pair[0] + 1)
            );
            assert!(registry.used_slots().is_empty());
            assert!(!registry.dirty());
            assert_eq!(registry.enumeration_cursor(), 0);
            assert!((0..=255).all(|slot| registry.slot_rgb(slot).is_none()));
            assert_eq!(registry.register([10, 20, 30]), Some(last));
            assert_eq!(registry.slot_rgb(0), None);
            if last == 254 {
                assert_eq!(registry.slot_rgb(255), None);
            }
        }
    }

    #[test]
    fn pops_highest_remaining_slot_and_preserves_registration_order() {
        let mut registry = PaletteRegistry::new(8, 10).unwrap();
        assert_eq!(registry.register([1, 2, 3]), Some(10));
        assert_eq!(registry.register([4, 5, 6]), Some(9));
        assert_eq!(registry.register([7, 8, 9]), Some(8));
        assert_eq!(registry.used_slots(), [10, 9, 8]);
        assert!(registry.free_slots().is_empty());
        assert!(registry.dirty());
    }

    #[test]
    fn exact_match_preserves_all_state_including_dirty_and_live_cursor() {
        let mut registry = PaletteRegistry::new(1, 3).unwrap();
        registry.register([10, 20, 30]).unwrap();
        registry.register([40, 50, 60]).unwrap();
        assert_eq!(registry.first_used(), Some((3, [10, 20, 30])));
        let prior = registry.clone();
        assert_eq!(registry.register([10, 20, 30]), Some(3));
        assert_eq!(registry, prior);
    }

    #[test]
    fn exhausted_miss_preserves_state_but_existing_matches_still_succeed() {
        let mut registry = PaletteRegistry::new(7, 7).unwrap();
        registry.register([100, 200, 300]).unwrap();
        registry.first_used();
        let prior = registry.clone();
        assert_eq!(registry.register([100, 200, 301]), None);
        assert_eq!(registry, prior);
        assert_eq!(registry.register([100, 200, 300]), Some(7));
        assert_eq!(registry, prior);
    }

    #[test]
    fn preserves_full_channel_bits_and_requires_all_three_to_match() {
        let mut registry = PaletteRegistry::new(0, 4).unwrap();
        let colors = [
            [0x1234, 0x8000, 0xffff],
            [0x0034, 0x8000, 0xffff],
            [0x1234, 0x0000, 0xffff],
            [0x1234, 0x8000, 0x00ff],
        ];
        for (ordinal, color) in colors.into_iter().enumerate() {
            let slot = 4 - ordinal as u8;
            assert_eq!(registry.register(color), Some(slot));
            assert_eq!(registry.slot_rgb(slot), Some(color));
        }
        assert_eq!(registry.register(colors[0]), Some(4));
        assert_eq!(registry.used_slots(), [4, 3, 2, 1]);
        assert_eq!(registry.free_slots(), [0]);
        // An explicitly supplied range can allocate zero; no alpha is inferred.
        assert_eq!(registry.register([0, 0, 0]), Some(0));
        assert_eq!(registry.slot_rgb(0), Some([0, 0, 0]));
    }

    #[test]
    fn restarts_enumeration_and_preserves_cursor_on_exhaustion() {
        let mut registry = PaletteRegistry::new(4, 6).unwrap();
        assert_eq!(registry.next_used(), None);
        assert_eq!(registry.first_used(), None);
        assert_eq!(registry.enumeration_cursor(), 0);
        registry.register([1, 2, 3]);
        registry.register([4, 5, 6]);
        assert_eq!(registry.first_used(), Some((6, [1, 2, 3])));
        assert_eq!(registry.enumeration_cursor(), 1);
        assert_eq!(registry.next_used(), Some((5, [4, 5, 6])));
        assert_eq!(registry.enumeration_cursor(), 2);
        let exhausted = registry.clone();
        assert_eq!(registry.next_used(), None);
        assert_eq!(registry.next_used(), None);
        assert_eq!(registry, exhausted);
        assert_eq!(registry.first_used(), Some((6, [1, 2, 3])));
        assert_eq!(registry.enumeration_cursor(), 1);
        assert_eq!(registry.next_used(), Some((5, [4, 5, 6])));
    }

    #[test]
    fn live_enumeration_sees_new_registrations_without_resetting() {
        let mut registry = PaletteRegistry::new(1, 3).unwrap();
        registry.register([10, 20, 30]);
        assert_eq!(registry.next_used(), Some((3, [10, 20, 30])));
        assert_eq!(registry.next_used(), None);
        assert_eq!(registry.enumeration_cursor(), 1);
        registry.register([40, 50, 60]);
        assert_eq!(registry.enumeration_cursor(), 1);
        assert_eq!(registry.next_used(), Some((2, [40, 50, 60])));
    }

    #[test]
    fn supports_all_256_slots_and_rejects_reversed_ranges() {
        let mut registry = PaletteRegistry::new(0, 255).unwrap();
        assert_eq!(registry.free_slots().len(), PALETTE_SLOTS);
        for ordinal in 0..PALETTE_SLOTS {
            assert_eq!(
                registry.register([ordinal as u16, 0, 0]),
                Some(255 - ordinal as u8)
            );
        }
        assert_eq!(registry.used_slots().len(), PALETTE_SLOTS);
        assert_eq!(registry.register([256, 0, 0]), None);
        assert_eq!(registry.register([0, 0, 0]), Some(255));
        assert_eq!(
            PaletteRegistry::new(255, 0),
            Err(PaletteRangeError {
                first: 255,
                last: 0
            })
        );
        assert_eq!(
            PaletteRegistry::new(9, 8),
            Err(PaletteRangeError { first: 9, last: 8 })
        );
    }
}
