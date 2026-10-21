//! Registered palette channels as bytes, following original uploader `0x40c640`.
//!
//! Each registered RGB16 channel contributes its low byte. Unknown slots remain
//! unspecified; this snapshot assigns no alpha, reserved colors or game palette
//! initialization, and does not advance the registry's enumeration cursor.

use crate::palette_registry::{PALETTE_SLOTS, PaletteRegistry};

/// Fixed, owned RGB8 snapshot of the registry's registered slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgb8Palette {
    colors: [Option<[u8; 3]>; PALETTE_SLOTS],
}

impl Rgb8Palette {
    /// Copy registered channels' low bytes without changing any registry state.
    ///
    /// The original uploader stores the low byte of each full u16 channel;
    /// it neither clamps nor scales. Unregistered slots have no assigned RGB
    /// value here, including zero unless the supplied registry registered it.
    /// This operation uses fixed storage and allocates nothing.
    pub fn from_registry(registry: &PaletteRegistry) -> Self {
        let mut colors = [None; PALETTE_SLOTS];
        for slot in 0..=u8::MAX {
            colors[usize::from(slot)] = registry
                .slot_rgb(slot)
                .map(|[red, green, blue]| [red as u8, green as u8, blue as u8]);
        }
        Self { colors }
    }

    /// Registered RGB8 channels, without a transparency or fallback-color rule.
    pub fn color(&self, slot: u8) -> Option<[u8; 3]> {
        self.colors[usize::from(slot)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_all_empty_and_reserved_slots_unspecified() {
        for (first, last) in [(1, 254), (1, 255), (0, 255), (7, 9)] {
            let registry = PaletteRegistry::new(first, last).unwrap();
            let palette = Rgb8Palette::from_registry(&registry);
            assert!((0..=u8::MAX).all(|slot| palette.color(slot).is_none()));
            assert!(!registry.dirty());
        }

        let mut registry = PaletteRegistry::new(1, 254).unwrap();
        assert_eq!(registry.register([10, 20, 30]), Some(254));
        let palette = Rgb8Palette::from_registry(&registry);
        assert_eq!(palette.color(254), Some([10, 20, 30]));
        assert_eq!(palette.color(253), None);
        assert_eq!(palette.color(0), None);
        assert_eq!(palette.color(255), None);
    }

    #[test]
    fn takes_channel_low_bytes_instead_of_clamping_or_scaling() {
        let mut registry = PaletteRegistry::new(7, 9).unwrap();
        assert_eq!(registry.register([0x1234, 0xabcd, 0x00ff]), Some(9));
        assert_eq!(registry.register([0xffff, 0x0100, 0x8000]), Some(8));
        assert_eq!(registry.register([0x00ff, 0x8001, 0x0102]), Some(7));
        let palette = Rgb8Palette::from_registry(&registry);
        assert_eq!(palette.color(9), Some([0x34, 0xcd, 0xff]));
        assert_eq!(palette.color(8), Some([0xff, 0, 0]));
        assert_eq!(palette.color(7), Some([0xff, 1, 2]));
    }

    #[test]
    fn preserves_slots_with_distinct_full_channels_but_equal_low_bytes() {
        let mut registry = PaletteRegistry::new(1, 3).unwrap();
        let first = [0x1234, 0xabcd, 0x00ff];
        let alias = [0x0034, 0x00cd, 0xffff];
        assert_eq!(registry.register(first), Some(3));
        assert_eq!(registry.register(alias), Some(2));
        assert_eq!(registry.register(first), Some(3));
        let palette = Rgb8Palette::from_registry(&registry);
        assert_eq!(palette.color(3), Some([0x34, 0xcd, 0xff]));
        assert_eq!(palette.color(2), Some([0x34, 0xcd, 0xff]));
        assert_eq!(palette.color(1), None);
        assert_eq!(registry.used_slots(), [3, 2]);
    }

    #[test]
    fn leaves_entire_registry_state_and_pending_enumeration_unchanged() {
        let mut registry = PaletteRegistry::new(8, 10).unwrap();
        registry.register([0x101, 0x202, 0x303]).unwrap();
        registry.register([0x404, 0x505, 0x606]).unwrap();
        assert_eq!(registry.first_used(), Some((10, [0x101, 0x202, 0x303])));
        let before = registry.clone();
        let palette = Rgb8Palette::from_registry(&registry);
        assert_eq!(registry, before);
        assert_eq!(palette.color(10), Some([1, 2, 3]));
        assert_eq!(palette.color(9), Some([4, 5, 6]));
        assert_eq!(registry.next_used(), Some((9, [0x404, 0x505, 0x606])));
    }

    #[test]
    fn earlier_snapshot_does_not_change_with_later_registration() {
        let mut registry = PaletteRegistry::new(1, 2).unwrap();
        registry.register([10, 20, 30]).unwrap();
        let earlier = Rgb8Palette::from_registry(&registry);
        registry.register([0x140, 0x250, 0x360]).unwrap();
        let later = Rgb8Palette::from_registry(&registry);
        assert_eq!(earlier.color(2), Some([10, 20, 30]));
        assert_eq!(earlier.color(1), None);
        assert_eq!(later.color(2), Some([10, 20, 30]));
        assert_eq!(later.color(1), Some([0x40, 0x50, 0x60]));
    }

    #[test]
    fn exhaustion_and_exact_lookup_preserve_the_snapshot() {
        let mut registry = PaletteRegistry::new(7, 7).unwrap();
        assert_eq!(registry.register([0x100, 0x200, 0x300]), Some(7));
        let before = Rgb8Palette::from_registry(&registry);
        assert_eq!(registry.register([0x101, 0x202, 0x303]), None);
        assert_eq!(Rgb8Palette::from_registry(&registry), before);
        assert_eq!(registry.register([0x100, 0x200, 0x300]), Some(7));
        assert_eq!(Rgb8Palette::from_registry(&registry), before);
        assert_eq!(before.color(7), Some([0, 0, 0]));
        assert_eq!(before.color(0), None);
    }

    #[test]
    fn includes_explicitly_registered_zero_and_maximum_slots() {
        let mut registry = PaletteRegistry::new(0, 255).unwrap();
        for ordinal in 0..=u8::MAX {
            let value = u16::from(ordinal);
            assert_eq!(
                registry.register([value, 0x1200 | value, 0x3400 | value]),
                Some(255 - ordinal)
            );
        }
        let palette = Rgb8Palette::from_registry(&registry);
        for slot in 0..=u8::MAX {
            assert_eq!(palette.color(slot), Some([255 - slot; 3]));
        }
        assert_eq!(palette.color(0), Some([255; 3]));
        assert_eq!(palette.color(255), Some([0; 3]));
    }
}
