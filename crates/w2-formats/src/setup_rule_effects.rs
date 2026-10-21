//! Immutable setup effects for the checked frontend option profile.
//!
//! Original 0x427ab3(-1, option word28) stores the low16 bits in all six
//! physical team slots and all eight worm positions, without filtering holes.
//! The inventory prefix of 0x428a9f resets or merges all six 49-byte arrays.
//! Replenishment is supplied by the caller after its actual mapping; this module
//! assigns no WEP mapping, provider identity or gameplay meaning to byte0xff.
//! No original GAME bytes or caller-owned inputs are written.

use crate::option_rules::RuleConfiguration;

pub const SETUP_TEAM_SLOTS: usize = 6;
pub const SETUP_WORMS_PER_TEAM: usize = 8;
pub const SETUP_INVENTORY_BYTES: usize = 49;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportedSetupEffects {
    health_words: [[u16; SETUP_WORMS_PER_TEAM]; SETUP_TEAM_SLOTS],
    inventories: [[u8; SETUP_INVENTORY_BYTES]; SETUP_TEAM_SLOTS],
}

impl SupportedSetupEffects {
    /// Apply only the proved physical-slot setup effects of checked words22/28.
    /// Inputs remain immutable, and the result owns every output byte.
    pub fn from_rules(
        rules: &RuleConfiguration<'_>,
        existing: &[[u8; SETUP_INVENTORY_BYTES]; SETUP_TEAM_SLOTS],
        replenishment: &[u8; SETUP_INVENTORY_BYTES],
    ) -> Self {
        let health = rules.value(28).expect("checked common health word") as u16;
        let stockpile = rules.value(22).expect("checked common stockpile word");
        let inventories = if stockpile == 0 {
            [*replenishment; SETUP_TEAM_SLOTS]
        } else {
            let mut inventories = *existing;
            for inventory in &mut inventories {
                for (current, added) in inventory.iter_mut().zip(replenishment) {
                    *current = if *current == 0xff || *added == 0xff {
                        0xff
                    } else {
                        (*current).wrapping_add(*added)
                    };
                }
            }
            inventories
        };
        Self {
            health_words: [[health; SETUP_WORMS_PER_TEAM]; SETUP_TEAM_SLOTS],
            inventories,
        }
    }

    pub fn health_words(&self) -> &[[u16; SETUP_WORMS_PER_TEAM]; SETUP_TEAM_SLOTS] {
        &self.health_words
    }

    pub fn inventories(&self) -> &[[u8; SETUP_INVENTORY_BYTES]; SETUP_TEAM_SLOTS] {
        &self.inventories
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::option_rules::{OPTION_CONTROLS, OptionRulesError};
    use crate::schemes::OptionProfile;

    fn fixture(words: usize, stockpile: i32, health: i32) -> Vec<u8> {
        let mut bytes = b"OPTFILE".to_vec();
        for control in OPTION_CONTROLS.into_iter().take(words) {
            let value = match control.word {
                22 => stockpile,
                28 => health,
                _ => control.minimum,
            };
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn checked_health_boundaries_fill_all_forty_eight_physical_positions() {
        for health in [1, 200] {
            let bytes = fixture(32, 0, health);
            let rules = RuleConfiguration::parse(&bytes).unwrap();
            let effects = SupportedSetupEffects::from_rules(&rules, &[[0; 49]; 6], &[0; 49]);
            assert_eq!(effects.health_words(), &[[health as u16; 8]; 6]);
            assert_eq!(effects.health_words().iter().flatten().count(), 48);
            // No selected-team count or hole list filters physical slots0..5.
            assert_eq!(effects.health_words()[0][0], health as u16);
            assert_eq!(effects.health_words()[5][7], health as u16);
        }
        for health in [0, 201, -1, i32::MAX] {
            assert!(matches!(
                RuleConfiguration::parse(&fixture(32, 0, health)),
                Err(OptionRulesError::ControlRange { word: 28, .. })
            ));
        }
    }

    #[test]
    fn reset_replaces_every_inventory_and_merge_preserves_raw_ff_and_byte_wrapping() {
        let mut existing = [[0; 49]; 6];
        for (team, inventory) in existing.iter_mut().enumerate() {
            inventory.fill(team as u8 + 10);
            inventory[..8].copy_from_slice(&[0xff, 1, 200, 128, 254, 254, 0, 250]);
        }
        let mut replenishment = [3; 49];
        replenishment[..8].copy_from_slice(&[7, 0xff, 100, 129, 1, 2, 0, 10]);
        let reset_bytes = fixture(32, 0, 100);
        let reset = SupportedSetupEffects::from_rules(
            &RuleConfiguration::parse(&reset_bytes).unwrap(),
            &existing,
            &replenishment,
        );
        assert_eq!(reset.inventories(), &[replenishment; 6]);
        let merge_bytes = fixture(32, 1, 100);
        let merge = SupportedSetupEffects::from_rules(
            &RuleConfiguration::parse(&merge_bytes).unwrap(),
            &existing,
            &replenishment,
        );
        for (team, inventory) in merge.inventories().iter().enumerate() {
            assert_eq!(&inventory[..8], &[0xff, 0xff, 44, 1, 255, 0, 0, 4]);
            assert_eq!(&inventory[8..], &[team as u8 + 13; 41]);
        }
    }

    #[test]
    fn both_checked_payload_profiles_and_all_inputs_remain_unchanged() {
        for (words, profile) in [
            (31, OptionProfile::Supplied124),
            (32, OptionProfile::Frontend128),
        ] {
            let bytes = fixture(words, 1, 173);
            let original = bytes.clone();
            let existing = [[0x80; 49]; 6];
            let replenishment = [0x81; 49];
            let rules = RuleConfiguration::parse(&bytes).unwrap();
            assert_eq!(rules.profile(), profile);
            let effects = SupportedSetupEffects::from_rules(&rules, &existing, &replenishment);
            assert_eq!(effects.inventories(), &[[1; 49]; 6]);
            assert_eq!(effects.health_words(), &[[173; 8]; 6]);
            assert_eq!(existing, [[0x80; 49]; 6]);
            assert_eq!(replenishment, [0x81; 49]);
            assert_eq!(rules.raw_bytes(), original);
            assert_eq!(bytes, original);
            assert_eq!(rules.value(31).is_none(), words == 31);
        }
    }

    #[test]
    fn output_owns_health_and_inventory_after_sources_are_changed_and_dropped() {
        let effects = {
            let mut bytes = fixture(32, 0, 187);
            let mut existing = [[99; 49]; 6];
            let mut replenishment = [0; 49];
            for (index, byte) in replenishment.iter_mut().enumerate() {
                *byte = index as u8;
            }
            let effects = SupportedSetupEffects::from_rules(
                &RuleConfiguration::parse(&bytes).unwrap(),
                &existing,
                &replenishment,
            );
            bytes.fill(0);
            existing.fill([0; 49]);
            replenishment.fill(0xff);
            effects
        };
        assert_eq!(effects.health_words(), &[[187; 8]; 6]);
        for inventory in effects.inventories() {
            assert_eq!(inventory[0], 0);
            assert_eq!(inventory[48], 48);
            assert_eq!(inventory.iter().copied().map(u32::from).sum::<u32>(), 1176);
        }
    }
}
