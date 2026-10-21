//! Owned GAME weapon-setting overrides from original game42cde0.
//!
//! Only observed reads/conversions are exposed. Descriptor defaults, names,
//! pointers and unlisted words are retained outside this fixed setting view.
//! The frontend projection supplies every byte read here, including constants;
//! zero division is diagnosed before any result becomes visible.
mod reads;

use reads::READS;

use crate::game_config::GameConfigRecord;
use crate::weapon_projection::WeaponProjection;
use std::fmt;

pub const GAME_WEAPON_SETTING_COUNT: usize = 359;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponSettingTarget {
    Descriptor { selector: u8, offset: u16 },
    Delay { selector: u8 },
    CrateWeight { selector: u8 },
    CrateQuantity { selector: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponSettingConversion {
    Unsigned8,
    Unsigned16,
    Signed8Milliseconds,
    Unsigned8Milliseconds,
    Scale50,
    Inverse10000,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWeaponSettingsError {
    pub game_offset: usize,
}
impl fmt::Display for GameWeaponSettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Weapon setting at GAME{:#x} divides by zero; executable setting view unavailable",
            self.game_offset
        )
    }
}
impl std::error::Error for GameWeaponSettingsError {}

#[derive(Clone, Copy, Debug)]
struct Read {
    offset: u16,
    target: WeaponSettingTarget,
    conversion: WeaponSettingConversion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWeaponSetting {
    pub game_offset: usize,
    pub target: WeaponSettingTarget,
    pub conversion: WeaponSettingConversion,
    pub value: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameWeaponSettings {
    values: [u32; GAME_WEAPON_SETTING_COUNT],
}

impl GameWeaponSettings {
    pub fn from_record(record: GameConfigRecord<'_>) -> Result<Self, GameWeaponSettingsError> {
        Self::from_bytes(|offset| record.raw_bytes()[offset])
    }

    /// All original consumer bytes have an explicit frontend store. No GAME
    /// holes, default configuration or guessed padding is synthesized.
    pub fn from_projection(projection: &WeaponProjection) -> Result<Self, GameWeaponSettingsError> {
        Self::from_bytes(|offset| {
            projection
                .patches()
                .find_map(|patch| {
                    offset
                        .checked_sub(patch.game_offset())
                        .and_then(|index| patch.bytes().get(index).copied())
                })
                .expect("every proved consumer byte has a frontend store")
        })
    }

    fn from_bytes(read_byte: impl Fn(usize) -> u8) -> Result<Self, GameWeaponSettingsError> {
        let mut values = [0; GAME_WEAPON_SETTING_COUNT];
        for (read, output) in READS.iter().zip(&mut values) {
            let offset = usize::from(read.offset);
            let byte = read_byte(offset);
            *output = match read.conversion {
                WeaponSettingConversion::Unsigned8 => u32::from(byte),
                WeaponSettingConversion::Unsigned16 => {
                    u32::from(u16::from_le_bytes([byte, read_byte(offset + 1)]))
                }
                WeaponSettingConversion::Signed8Milliseconds => {
                    (i32::from(byte as i8) * 1000) as u32
                }
                WeaponSettingConversion::Unsigned8Milliseconds => u32::from(byte) * 1000,
                WeaponSettingConversion::Scale50 => u32::from(byte) * 50,
                WeaponSettingConversion::Inverse10000 => {
                    if byte == 0 {
                        return Err(GameWeaponSettingsError {
                            game_offset: offset,
                        });
                    }
                    10000 / u32::from(byte)
                }
            };
        }
        Ok(Self { values })
    }

    pub fn settings(
        &self,
    ) -> impl ExactSizeIterator<Item = GameWeaponSetting> + DoubleEndedIterator + '_ {
        READS
            .iter()
            .zip(&self.values)
            .map(|(read, value)| GameWeaponSetting {
                game_offset: usize::from(read.offset),
                target: read.target,
                conversion: read.conversion,
                value: *value,
            })
    }

    /// Join the actual setting overrides to the same checked physical descriptor.
    pub fn discriminators(&self, id: crate::game_weapon_dispatch::GameWeaponId) -> [u32; 3] {
        let metadata = id.metadata();
        let selector = id.index() as u8;
        [
            (0x64, metadata.kind),
            (0x68, metadata.subkind),
            (0x6c, metadata.mode),
        ]
        .map(|(offset, fallback)| {
            self.value(WeaponSettingTarget::Descriptor { selector, offset })
                .unwrap_or(fallback)
        })
    }

    pub fn handler_plan(
        &self,
        id: crate::game_weapon_dispatch::GameWeaponId,
    ) -> crate::game_weapon_dispatch::HandlerPlan {
        let [kind, subkind, mode] = self.discriminators(id);
        crate::game_weapon_dispatch::handler_plan(kind, subkind, mode)
    }

    pub fn value(&self, target: WeaponSettingTarget) -> Option<u32> {
        self.settings()
            .find(|setting| setting.target == target)
            .map(|setting| setting.value)
    }
}

#[cfg(test)]
mod tests;
