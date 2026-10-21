use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};

/// Full-word projection accessor shared by the full59 and selected58 entries.
/// Defaults are proved initializer facts, never borrowed from a similar family.
pub(super) struct Settings<'a> {
    pub(super) settings: &'a GameWeaponSettings,
    pub(super) id: GameWeaponId,
}
impl Settings<'_> {
    pub(super) fn word(&self, offset: u16, initialized: u32) -> u32 {
        self.settings
            .value(WeaponSettingTarget::Descriptor {
                selector: self.id.value() as u8,
                offset,
            })
            .unwrap_or(initialized)
    }
}
