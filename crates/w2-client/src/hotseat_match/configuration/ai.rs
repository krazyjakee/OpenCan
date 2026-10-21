//! Checked42cde0 CPU descriptor facts joined with the current GAME overrides.
//! Initial327c..8e5b clearing is explicit; every selected default evaluator
//! descriptor here has its own literal construction, without a copied template.
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::ai::{CPU_DESCRIPTOR_OFFSETS, CpuProfile, CpuWeaponDescriptor};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::hotseat_match) struct CpuSetup {
    pub team_bytes: [i8; 6],
    pub profiles: [Option<CpuProfile>; 6],
    pub descriptors: Vec<(u8, CpuWeaponDescriptor)>,
}

impl CpuSetup {
    /// The admitted CPU rules have no user or host-time search-budget variant.
    pub const fn search_policy(&self) -> w2_sim::ai::CpuSearchPolicy {
        w2_sim::ai::CpuSearchPolicy
    }

    pub fn prepare(
        team_bytes: [i8; 6],
        settings: &GameWeaponSettings,
    ) -> Result<Option<Box<Self>>, String> {
        if team_bytes.iter().any(|&byte| byte > 0) {
            return Err(
                "The selected CPU team has an unsupported signed GAME difficulty byte.".into(),
            );
        }
        if team_bytes.iter().all(|&byte| byte == 0) {
            return Ok(None);
        }
        let profiles = team_bytes.map(|byte| CpuProfile::from_team(byte, 0));
        let descriptors = DEFAULTS
            .iter()
            .map(|&(physical, defaults)| {
                let cells = core::array::from_fn(|index| {
                    settings
                        .value(WeaponSettingTarget::Descriptor {
                            selector: physical,
                            offset: CPU_DESCRIPTOR_OFFSETS[index],
                        })
                        .map_or(defaults[index], |word| word as i32)
                });
                (physical, CpuWeaponDescriptor { cells })
            })
            .collect();
        Ok(Some(Box::new(Self {
            team_bytes,
            profiles,
            descriptors,
        })))
    }

    pub fn descriptor(&self, physical: u8) -> Option<CpuWeaponDescriptor> {
        self.descriptors
            .iter()
            .find(|&&(id, _)| id == physical)
            .map(|&(_, value)| value)
    }
}

//Source: complete cached42cde0 instruction/pseudo ledgers. These are numeric
//gameplay defaults, not bundled reference assets or an executable table dump.
const DEFAULTS: &[(u8, [i32; 20])] = &[
    (
        1,
        [
            1, 3, 2, 0, 10771968, 50, 0, 2, 629, 100, 100, 9000, 0, 0, 0, 0, 0, 0, 100, 100,
        ],
    ),
    (
        5,
        [
            1, 2, 2, 1, 0, 50, 0, 1, 629, 0, 100, 0, 0, 0, 0, 0, 0, 0, 100, 70,
        ],
    ),
    (
        6,
        [
            1, 2, 2, 1, 0, 30, 0, 1, 629, 0, 100, 0, 1, 5, 30, 45, 0, 0, 25, 70,
        ],
    ),
    (
        7,
        [
            1, 2, 2, 1, 0, 75, 0, 1, 629, 0, 100, 0, 1, 5, 30, 45, 0, 0, 25, 100,
        ],
    ),
    (
        9,
        [
            1, 5, 1, 0, 1, 0, 25, 2, 1920, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 20,
        ],
    ),
    (
        10,
        [
            1, 6, 1, 5, 1, 0, 5, 4, 1920, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 10,
        ],
    ),
    (
        11,
        [
            1, 1, 1, 5, 1, 0, 5, 5, 1920, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 20,
        ],
    ),
    (
        12,
        [
            1, 4, 1, 20, 1, 0, 5, 3, 1920, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 20,
        ],
    ),
    (
        13,
        [
            4, 1, 30, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 100, 0,
        ],
    ),
    (
        17,
        [
            2, 0, 2, 1, 2097152, 75, 0, 0, 629, 0, 100, 5000, 0, 0, 0, 0, 0, 0, 50, 100,
        ],
    ),
    (
        18,
        [
            2, 0, 1, 7680, 3000, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 0,
        ],
    ),
    (
        21,
        [
            3, 0, 500, 100, 20, 0, 0, 30, 0, 10, 50, 0, 0, 0, 0, 0, 0, 0, 50, 100,
        ],
    ),
    (
        23,
        [
            3, 70, 501, 100, 20, 0, 0, 25, 0, 10, 50, 0, 0, 0, 2, 10, 0, 0, 1, 0,
        ],
    ),
    (
        24,
        [
            3, 200, 502, 100, 20, 0, 0, 50, 0, 0, 50, 70, 0, 0, 0, 0, 0, 0, 20, 100,
        ],
    ),
    (
        32,
        [
            4, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 100, 0,
        ],
    ),
    (
        33,
        [
            1, 2, 2, 0, 0, 75, 0, 1, 629, 0, 100, 10000, 1, 5, 30, 45, 0, 0, 100, 100,
        ],
    ),
    (
        34,
        [
            1, 2, 2, 1, 0, 100, 0, 1, 629, 0, 100, 3000, 0, 0, 0, 0, 0, 0, 50, 0,
        ],
    ),
    (
        36,
        [
            3, 260, 0, 0, 0, 1, 0, 100, 0, 5, 200, 70, 0, 0, 0, 0, 0, 0, 25, 100,
        ],
    ),
    (
        37,
        [
            1, 2, 2, 1, 8674816, 0, 0, 1, 629, 0, 100, 9000, 2, 40, 5000, 0, 0, 0, 25, 0,
        ],
    ),
    (
        38,
        [
            2, 0, 2, 1, 2097152, 75, 0, 0, 629, 0, 100, 5000, 1, 3, 30, 30, 0, 5, 50, 100,
        ],
    ),
    (
        39,
        [
            3, 0, 508, 100, 20, 0, 0, 50, 0, 0, 50, 0, 2, 0, 0, 0, 0, 0, 10, 100,
        ],
    ),
    (
        40,
        [
            3, 0, 510, 100, 20, 0, 0, 30, 0, 0, 50, 0, 5, 0, 0, 0, 0, 0, 10, 100,
        ],
    ),
    (
        44,
        [
            3, 0, 0, 0, 69, 0, 100, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 100,
        ],
    ),
];
