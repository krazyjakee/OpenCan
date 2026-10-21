//! Checked original GAME descriptor identity and inspectable dispatch boundaries.
//!
//! Metadata from 42cde0 describes 49 physical 480-byte slots. Labels are display
//! facts; template copies do not establish aliases or distinct gameplay counts.
//! Plans describe 425060 call/request boundaries and execute no game behavior.

use std::fmt;

use crate::weapon_dispatch::frontend_inventory_slot;
use crate::weapon_scheme::WeaponRowId;

pub const GAME_WEAPON_SLOTS: usize = 49;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWeaponIdError {
    pub raw: u32,
}

impl fmt::Display for GameWeaponIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "GAME weapon selector {} is outside 0..=48",
            self.raw
        )
    }
}

impl std::error::Error for GameWeaponIdError {}

/// Whole-word validation precedes narrowing, indexing and descriptor access.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameWeaponId(u8);

impl GameWeaponId {
    pub const fn new(raw: u32) -> Result<Self, GameWeaponIdError> {
        if raw >= GAME_WEAPON_SLOTS as u32 {
            Err(GameWeaponIdError { raw })
        } else {
            Ok(Self(raw as u8))
        }
    }

    pub const fn raw(self) -> u32 {
        self.0 as u32
    }

    pub const fn value(self) -> u32 {
        self.raw()
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    pub fn metadata(self) -> &'static GameWeaponMetadata {
        &GAME_WEAPONS[self.index()]
    }

    /// The frontend slot relation is corroborated by the packed GAME producer
    /// and all three per-selector control arrays in original 42cde0.
    pub fn from_wep_row(row: WeaponRowId) -> Self {
        Self::new(frontend_inventory_slot(row) as u32)
            .expect("proved frontend slot is within the 49 GAME slots")
    }

    pub fn iter() -> impl ExactSizeIterator<Item = Self> + DoubleEndedIterator {
        (0_u8..GAME_WEAPON_SLOTS as u8).map(Self)
    }
}

/// These classifications each require their own original consumer proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponClassification {
    Unresolved,
}

/// Immutable selected descriptor facts, with labels kept separate from IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWeaponMetadata {
    pub id: GameWeaponId,
    pub short_label: Option<&'static str>,
    pub long_label: Option<&'static str>,
    /// Original descriptor +64, +68 and +6c full words, respectively.
    pub kind: u32,
    pub subkind: u32,
    pub mode: u32,
    /// Full 120-dword copy before subsequent explicit descriptor changes.
    /// This records a construction fact, never an alias classification.
    pub copied_template_from: Option<GameWeaponId>,
    pub alias: WeaponClassification,
    pub hidden: WeaponClassification,
    pub globally_unused: WeaponClassification,
    frontend_row: Option<u8>,
}

impl GameWeaponMetadata {
    pub fn wep_row(self) -> Option<WeaponRowId> {
        self.frontend_row
            .map(|row| WeaponRowId::new(usize::from(row)).expect("proved WEP row is within 0..38"))
    }

    pub const fn handler_plan(self) -> HandlerPlan {
        handler_plan(self.kind, self.subkind, self.mode)
    }
}

const fn descriptor(
    selector: u8,
    labels: [Option<&'static str>; 2],
    words: [u32; 3],
    frontend_row: Option<u8>,
    copied_template_from: Option<u8>,
) -> GameWeaponMetadata {
    GameWeaponMetadata {
        id: GameWeaponId(selector),
        short_label: labels[0],
        long_label: labels[1],
        kind: words[0],
        subkind: words[1],
        mode: words[2],
        copied_template_from: match copied_template_from {
            Some(source) => Some(GameWeaponId(source)),
            None => None,
        },
        alias: WeaponClassification::Unresolved,
        hidden: WeaponClassification::Unresolved,
        globally_unused: WeaponClassification::Unresolved,
        frontend_row,
    }
}

/// All physical selectors, including the explicitly unbound 11 slots.
/// Original templates and copied templates retain their individual identities.
pub const GAME_WEAPONS: [GameWeaponMetadata; GAME_WEAPON_SLOTS] = [
    descriptor(0, [None, None], [0, 0, 0], None, None),
    descriptor(
        1,
        [Some("Bazooka"), Some("Bazooka")],
        [1, 3, 2],
        Some(0),
        None,
    ),
    descriptor(
        2,
        [Some("Homing Missile"), Some("Homing Missile")],
        [1, 7, 2],
        Some(1),
        None,
    ),
    descriptor(
        3,
        [Some("Mortar"), Some("Mortar")],
        [1, 3, 2],
        Some(33),
        None,
    ),
    descriptor(
        4,
        [Some("Homing Pigeon"), Some("Homing Pigeon")],
        [1, 7, 2],
        Some(35),
        None,
    ),
    descriptor(
        5,
        [Some("Grenade"), Some("Grenade")],
        [1, 2, 2],
        Some(2),
        None,
    ),
    descriptor(
        6,
        [Some("Cluster Bomb"), Some("Cluster Bomb")],
        [1, 2, 2],
        Some(3),
        None,
    ),
    descriptor(
        7,
        [Some("Banana Bomb"), Some("Banana Bomb")],
        [1, 2, 2],
        Some(4),
        None,
    ),
    descriptor(
        8,
        [Some("Homing Cluster"), Some("Homing Cluster Bomb")],
        [1, 2, 2],
        Some(6),
        None,
    ),
    descriptor(
        9,
        [Some("Shotgun"), Some("Shotgun")],
        [1, 5, 1],
        Some(8),
        None,
    ),
    descriptor(
        10,
        [Some("Handgun"), Some("Handgun")],
        [1, 6, 1],
        Some(9),
        None,
    ),
    descriptor(11, [Some("Uzi"), Some("Uzi")], [1, 1, 1], Some(10), None),
    descriptor(
        12,
        [Some("Minigun"), Some("Minigun")],
        [1, 4, 1],
        Some(11),
        None,
    ),
    descriptor(
        13,
        [Some("Fire Punch"), Some("Fire Punch")],
        [4, 1, 30],
        Some(12),
        None,
    ),
    descriptor(
        14,
        [Some("Dragon Ball"), Some("Dragon Ball")],
        [4, 3, 66],
        Some(13),
        None,
    ),
    descriptor(
        15,
        [Some("Kamikaze"), Some("Kamikaze")],
        [4, 4, 500],
        Some(14),
        None,
    ),
    descriptor(16, [Some("Prod"), Some("Prod")], [4, 8, 0], Some(25), None),
    descriptor(
        17,
        [Some("Dynamite"), Some("Dynamite")],
        [2, 0, 2],
        Some(15),
        None,
    ),
    descriptor(18, [Some("Mine"), Some("Mine")], [2, 0, 1], Some(16), None),
    descriptor(
        19,
        [Some("Sheep"), Some("Sheep")],
        [2, 0, 2],
        Some(30),
        None,
    ),
    descriptor(
        20,
        [Some("Super Sheep"), Some("Super Sheep")],
        [2, 0, 2],
        Some(36),
        Some(19),
    ),
    descriptor(
        21,
        [Some("Air Strike"), Some("Air Strike")],
        [3, 0, 500],
        Some(18),
        None,
    ),
    descriptor(
        22,
        [Some("Homing Strike"), Some("Homing Air Strike")],
        [3, 0, 499],
        Some(19),
        None,
    ),
    descriptor(
        23,
        [Some("Napalm Strike"), Some("Napalm Strike")],
        [3, 70, 501],
        Some(20),
        None,
    ),
    descriptor(
        24,
        [Some("Mail Strike"), Some("Mail Strike")],
        [3, 200, 502],
        Some(21),
        None,
    ),
    descriptor(
        25,
        [Some("Blow Torch"), Some("Blow Torch")],
        [4, 11, 15],
        Some(34),
        None,
    ),
    descriptor(
        26,
        [Some("Pneumatic Drill"), Some("Pneumatic Drill")],
        [4, 7, 15],
        Some(23),
        None,
    ),
    descriptor(
        27,
        [Some("Girder"), Some("Girder")],
        [4, 16, 0],
        Some(22),
        None,
    ),
    descriptor(
        28,
        [Some("Baseball Bat"), Some("Baseball Bat")],
        [4, 2, 30],
        Some(24),
        None,
    ),
    descriptor(
        29,
        [Some("Ninja Rope"), Some("Ninja Rope")],
        [4, 5, 0],
        Some(27),
        None,
    ),
    descriptor(
        30,
        [Some("Bungee"), Some("Bungee")],
        [4, 6, 0],
        Some(28),
        None,
    ),
    descriptor(
        31,
        [Some("Parachute"), Some("Parachute")],
        [4, 12, 0],
        Some(29),
        None,
    ),
    descriptor(
        32,
        [Some("Teleport"), Some("Teleport")],
        [4, 10, 0],
        Some(26),
        None,
    ),
    descriptor(
        33,
        [Some("Super Banana"), Some("Super Banana Bomb")],
        [1, 2, 2],
        Some(37),
        None,
    ),
    descriptor(
        34,
        [Some("Holy Grenade"), Some("Holy Hand-Grenade")],
        [1, 2, 2],
        Some(5),
        None,
    ),
    descriptor(
        35,
        [Some("Salvation Army"), Some("Salvation Army")],
        [2, 0, 2],
        None,
        Some(19),
    ),
    descriptor(
        36,
        [Some("MB Bomb"), Some("MB Bomb")],
        [3, 260, 0],
        None,
        None,
    ),
    descriptor(
        37,
        [Some("Petrol Bomb"), Some("Petrol Bomb")],
        [1, 2, 2],
        Some(7),
        None,
    ),
    descriptor(
        38,
        [Some("Ming Vase"), Some("Priceless Ming Vase")],
        [2, 0, 2],
        Some(17),
        None,
    ),
    descriptor(
        39,
        [Some("Sheep Strike"), Some("Confused Sheep Strike")],
        [3, 0, 508],
        None,
        None,
    ),
    descriptor(
        40,
        [Some("Carpet Bomb"), Some("Mike's Carpet Bomb")],
        [3, 0, 510],
        None,
        None,
    ),
    descriptor(
        41,
        [Some("Mad Cow"), Some("Mad Cow")],
        [2, 1, 2],
        Some(31),
        Some(19),
    ),
    descriptor(
        42,
        [Some("Old Woman"), Some("Old Woman")],
        [2, 0, 2],
        Some(32),
        Some(19),
    ),
    descriptor(
        43,
        [Some("Cloned Sheep"), Some("Cloned Sheep")],
        [2, 1, 2],
        None,
        Some(19),
    ),
    descriptor(
        44,
        [Some("Donkey"), Some("Concrete Donkey")],
        [3, 0, 0],
        None,
        None,
    ),
    descriptor(
        45,
        [Some("Skip Go"), Some("Skip Go")],
        [4, 14, 0],
        None,
        None,
    ),
    descriptor(
        46,
        [Some("Surrender"), Some("Surrender")],
        [4, 13, 0],
        None,
        None,
    ),
    descriptor(
        47,
        [Some("Nuclear Bomb"), Some("Nuclear Bomb")],
        [4, 15, 64],
        None,
        None,
    ),
    descriptor(
        48,
        [Some("Magic Bullet"), Some("Patsy's Magic Bullet")],
        [1, 7, 2],
        None,
        None,
    ),
];

/// An original code/request boundary, not a call to host or original code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerPlan {
    Procedure {
        address: u32,
    },
    ActorVirtual {
        vtable_offset: u16,
        state: u32,
    },
    StateThenRequest {
        state: u32,
        opcode: u32,
        team_mark: u32,
    },
    /// Proved special-case jump to common finalization, not global unused data.
    NoSpecialBoundary,
    Request {
        opcode: u32,
    },
    /// Nuclear branch still needs actor+ec gating and actual water/request
    /// payload providers. Listing these opcodes does not emit either request.
    ConditionalWaterRequests {
        actor_gate_offset: u16,
        opcodes: [u32; 2],
    },
    Unknown {
        kind: u32,
        subkind: u32,
        mode: u32,
    },
}

/// Exact recovered 425060 discriminator branches. Unsupported combinations
/// preserve all raw words, including high bits, rather than guessing a handler.
pub const fn handler_plan(kind: u32, subkind: u32, mode: u32) -> HandlerPlan {
    let address = match (kind, mode) {
        (1, 1) => Some(0x424d90),
        (1, 2) | (2, 2) => Some(0x435b40),
        (2, 1) => Some(0x451cb0),
        (3, _) => Some(0x433150),
        _ => None,
    };
    if let Some(address) = address {
        return HandlerPlan::Procedure { address };
    }
    if kind == 4 {
        return match subkind {
            2 => HandlerPlan::Procedure { address: 0x4218c0 },
            3 => HandlerPlan::Procedure { address: 0x409e80 },
            8 => HandlerPlan::Procedure { address: 0x424e80 },
            16 => HandlerPlan::Procedure { address: 0x424f20 },
            1 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x6c,
            },
            4 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x6d,
            },
            5 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x70,
            },
            7 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x6e,
            },
            10 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x6f,
            },
            11 => HandlerPlan::ActorVirtual {
                vtable_offset: 0x80,
                state: 0x71,
            },
            14 => HandlerPlan::StateThenRequest {
                state: 0x65,
                opcode: 0x409,
                team_mark: 7,
            },
            6 | 9 | 12 => HandlerPlan::NoSpecialBoundary,
            13 => HandlerPlan::Request { opcode: 0x40a },
            15 => HandlerPlan::ConditionalWaterRequests {
                actor_gate_offset: 0xec,
                opcodes: [0x430, 0x431],
            },
            _ => HandlerPlan::Unknown {
                kind,
                subkind,
                mode,
            },
        };
    }
    HandlerPlan::Unknown {
        kind,
        subkind,
        mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_physical_selectors_are_checked_before_any_narrowing() {
        assert_eq!(GameWeaponId::iter().len(), 49);
        for raw in 0..=48 {
            let id = GameWeaponId::new(raw).unwrap();
            assert_eq!(id.raw(), raw);
            assert_eq!(id.index(), raw as usize);
            assert_eq!(id.metadata().id, id);
        }
        for raw in [49, 255, 256, 0x1_0000, 0x1_0030, 0x8000_0000, u32::MAX] {
            assert_eq!(GameWeaponId::new(raw), Err(GameWeaponIdError { raw }));
        }
    }

    #[test]
    fn all_38_wep_relations_match_independent_original_control_read_facts() {
        let expected_selectors = [
            1, 2, 5, 6, 7, 34, 8, 37, 9, 10, 11, 12, 13, 14, 15, 17, 18, 38, 21, 22, 23, 24, 27,
            26, 28, 16, 32, 29, 30, 31, 19, 41, 42, 3, 25, 4, 20, 33,
        ];
        for (row, selector) in expected_selectors.into_iter().enumerate() {
            let row = WeaponRowId::new(row).unwrap();
            let id = GameWeaponId::from_wep_row(row);
            assert_eq!(id.raw(), selector);
            assert_eq!(id.metadata().wep_row(), Some(row));
        }
    }

    #[test]
    fn eleven_unbound_slots_never_silently_become_row_zero() {
        let expected = [0, 35, 36, 39, 40, 43, 44, 45, 46, 47, 48];
        let actual: Vec<_> = GameWeaponId::iter()
            .filter(|id| id.metadata().wep_row().is_none())
            .map(GameWeaponId::raw)
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(
            GameWeaponId::new(1).unwrap().metadata().wep_row(),
            Some(WeaponRowId::new(0).unwrap())
        );
    }

    #[test]
    fn five_template_copies_preserve_identity_without_asserting_aliases() {
        let source = GameWeaponId::new(19).unwrap();
        let copies: Vec<_> = GameWeaponId::iter()
            .filter(|id| id.metadata().copied_template_from.is_some())
            .map(GameWeaponId::raw)
            .collect();
        assert_eq!(copies, [20, 35, 41, 42, 43]);
        for raw in copies {
            let id = GameWeaponId::new(raw).unwrap();
            let metadata = id.metadata();
            assert_eq!(metadata.copied_template_from, Some(source));
            assert_ne!(id, source);
            assert_eq!(metadata.kind, 2);
            assert_eq!(metadata.mode, 2);
            assert_ne!(metadata.short_label, source.metadata().short_label);
            assert_eq!(metadata.alias, WeaponClassification::Unresolved);
            assert_eq!(metadata.hidden, WeaponClassification::Unresolved);
            assert_eq!(metadata.globally_unused, WeaponClassification::Unresolved);
        }
        assert_eq!(GameWeaponId::new(41).unwrap().metadata().subkind, 1);
        assert_eq!(GameWeaponId::new(43).unwrap().metadata().subkind, 1);
    }

    #[test]
    fn labels_and_equal_handler_words_do_not_collapse_physical_identity() {
        let homing = GameWeaponId::new(2).unwrap();
        let magic = GameWeaponId::new(48).unwrap();
        assert_ne!(homing, magic);
        assert_eq!(
            homing.metadata().handler_plan(),
            magic.metadata().handler_plan()
        );
        assert_eq!(homing.metadata().short_label, Some("Homing Missile"));
        assert_eq!(magic.metadata().long_label, Some("Patsy's Magic Bullet"));
        let cluster = GameWeaponId::new(8).unwrap().metadata();
        assert_eq!(cluster.short_label, Some("Homing Cluster"));
        assert_eq!(cluster.long_label, Some("Homing Cluster Bomb"));
        assert_eq!(GameWeaponId::new(0).unwrap().metadata().short_label, None);
    }

    #[test]
    fn direct_procedures_follow_actual_kind_mode_and_subkind_boundaries() {
        for ((kind, subkind, mode), address) in [
            ((1, 99, 1), 0x424d90),
            ((1, 99, 2), 0x435b40),
            ((2, 99, 1), 0x451cb0),
            ((2, 99, 2), 0x435b40),
            ((3, u32::MAX, u32::MAX), 0x433150),
            ((4, 2, 500), 0x4218c0),
            ((4, 3, 66), 0x409e80),
            ((4, 8, 0), 0x424e80),
            ((4, 16, 0), 0x424f20),
        ] {
            assert_eq!(
                handler_plan(kind, subkind, mode),
                HandlerPlan::Procedure { address }
            );
        }
        for (kind, subkind, mode) in [
            (0, 0, 0),
            (1, 3, 0),
            (1, 3, 3),
            (2, 0, u32::MAX),
            (4, 0x1_0002, 0),
            (5, 1, 1),
        ] {
            assert_eq!(
                handler_plan(kind, subkind, mode),
                HandlerPlan::Unknown {
                    kind,
                    subkind,
                    mode
                }
            );
        }
    }

    #[test]
    fn virtual_and_request_plans_retain_unimplemented_service_boundaries() {
        for subkind in [1, 4, 5, 7, 10, 11] {
            assert_eq!(
                handler_plan(4, subkind, u32::MAX),
                HandlerPlan::ActorVirtual {
                    vtable_offset: 0x80,
                    state: match subkind {
                        1 => 0x6c,
                        4 => 0x6d,
                        5 => 0x70,
                        7 => 0x6e,
                        10 => 0x6f,
                        11 => 0x71,
                        _ => unreachable!(),
                    }
                }
            );
        }
        for subkind in [6, 9, 12] {
            assert_eq!(handler_plan(4, subkind, 0), HandlerPlan::NoSpecialBoundary);
        }
        assert_eq!(
            handler_plan(4, 14, 0),
            HandlerPlan::StateThenRequest {
                state: 0x65,
                opcode: 0x409,
                team_mark: 7
            }
        );
        assert_eq!(
            handler_plan(4, 13, 0),
            HandlerPlan::Request { opcode: 0x40a }
        );
        assert_eq!(
            handler_plan(4, 15, 64),
            HandlerPlan::ConditionalWaterRequests {
                actor_gate_offset: 0xec,
                opcodes: [0x430, 0x431],
            }
        );
    }
}
