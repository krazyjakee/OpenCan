use w2_formats::{
    game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget},
    option_projection::OptionProjection,
};
use w2_sim::world_objects::{
    CrateCandidates, CrateChoice, CrateDropSettings, InitialHazardOptions, SpecialCrateBag,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WorldObjectOptions {
    pub initial: InitialHazardOptions,
    pub drop: CrateDropSettings,
    ///Complete GAMEc48 byte used by4403e0's guarded Mainfa0 ticket initializer.
    ///It is not clamped into a percentage or shared with the mine dud bag.
    pub booby_word: u8,
}
impl WorldObjectOptions {
    pub const fn empty() -> Self {
        Self {
            initial: InitialHazardOptions {
                count: 0,
                delay_byte: 0,
                oil_drums: 0,
            },
            drop: CrateDropSettings {
                chance: 0,
                health_difference: 0,
                intelligence_chance: 0,
                secrets_enabled: 0,
            },
            booby_word: 0,
        }
    }
    pub fn prepare(options: &OptionProjection) -> Result<Self, String> {
        let byte = |offset: usize| {
            options
                .game_spans()
                .into_iter()
                .find_map(|(start, bytes)| {
                    offset
                        .checked_sub(start)
                        .and_then(|index| bytes.get(index).copied())
                })
                .ok_or_else(|| {
                    format!("The checked world-object option at GAME{offset:#x} is unavailable.")
                })
        };
        Ok(Self {
            initial: InitialHazardOptions {
                count: byte(0xc45)?,
                delay_byte: byte(0xc44)?,
                oil_drums: byte(0xc46)?,
            },
            drop: CrateDropSettings {
                chance: byte(0xc47)?,
                health_difference: byte(0xc49)?,
                intelligence_chance: byte(0xc4a)?,
                secrets_enabled: byte(0xc4b)?,
            },
            booby_word: byte(0xc48)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct CrateCatalog {
    pub weights: [i32; 49],
    pub quantities: [u32; 49],
    ///Only the sole59 special-pool predicate reads this view. Non-special
    ///indices are not a projection of the full descriptor table or a menu gate.
    special_4c: [u32; 49],
}
impl CrateCatalog {
    ///42cde0's initialized cells before WEP overrides; never grants stock.
    pub const fn empty() -> Self {
        let mut quantities = [1; 49];
        quantities[43] = 5;
        let mut special_4c = [0; 49];
        special_4c[35] = 1;
        special_4c[43] = 1;
        Self {
            weights: [0; 49],
            quantities,
            special_4c,
        }
    }
    pub fn prepare(settings: &GameWeaponSettings) -> Self {
        //42cde0 initializes all49 weights to0 and quantities to1, then
        //overrides quantity43 (Maina6f8) to5, before the
        //proved WEP overrides. Missing rows are retained initialized entries,
        //never aliases inferred from frontend row order.
        let weights = core::array::from_fn(|raw| {
            settings
                .value(WeaponSettingTarget::CrateWeight {
                    selector: raw as u8,
                })
                .unwrap_or(0) as i32
        });
        let quantities = core::array::from_fn(|raw| {
            settings
                .value(WeaponSettingTarget::CrateQuantity {
                    selector: raw as u8,
                })
                .unwrap_or(if raw == 43 { 5 } else { 1 })
        });
        //Accepted42cde0/#59 proves special35/43 word4c=1 and the other
        //special entries0. Preserve any actual future checked full-word store.
        let special_4c = core::array::from_fn(|raw| {
            settings
                .value(WeaponSettingTarget::Descriptor {
                    selector: raw as u8,
                    offset: 0x4c,
                })
                .unwrap_or(u32::from(matches!(raw, 35 | 43)))
        });
        Self {
            weights,
            quantities,
            special_4c,
        }
    }
    pub fn quantity(&self, choice: CrateChoice) -> u32 {
        match choice {
            //The original address a64c-4 is a648: weight48, not a weapon
            //quantity indexed by a converted negative sentinel.
            CrateChoice::Sentinel => self.weights[48] as u32,
            CrateChoice::Weapon(raw) => self.quantities[usize::from(raw)],
        }
    }
    pub fn canonical_words(&self) -> [u32; 147] {
        let mut words = [0; 147];
        for raw in 0..49 {
            words[raw] = self.weights[raw] as u32;
            words[49 + raw] = self.quantities[raw];
            words[98 + raw] = self.special_4c[raw];
        }
        words
    }
    pub fn special_candidates(&self, terrain_scalar: u32) -> CrateCandidates {
        CrateCandidates::special(|raw| {
            w2_sim::special_weapons::special_pool_entry(
                raw as i32,
                terrain_scalar,
                self.special_4c[raw as usize],
            )
            .is_some()
        })
    }
    pub fn special_bag(&self, terrain_scalar: u32) -> SpecialCrateBag {
        SpecialCrateBag::new(|raw| {
            w2_sim::special_weapons::special_pool_entry(
                raw as i32,
                terrain_scalar,
                self.special_4c[raw as usize],
            )
            .is_some()
        })
    }
}
