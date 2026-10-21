use super::ContactError;
use super::{BatProfile, MeleeId, ProdProfile};
use crate::hotseat_match::phase_vector;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirePunchProfile {
    pub damage: i32,
    pub angle_degrees: i32,
    pub strength: i32,
    pub jump_percent: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KamikazeProfile {
    pub dig_ms: i32,
    pub blast_power: i32,
    pub initial_sound: u32,
    pub damage: i32,
    pub strength: i32,
    pub angle_degrees: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragonBallProfile {
    /// The seven words copied from descriptor6c..84 by409e80.
    pub initial_sound: u32,
    pub contact_sound: u32,
    pub resource: u32,
    pub damage: i32,
    pub strength: i32,
    pub angle_degrees: i32,
    pub active_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeleeProfile {
    FirePunch(FirePunchProfile),
    DragonBall(DragonBallProfile),
    Kamikaze(KamikazeProfile),
    Prod(ProdProfile),
    BaseballBat(BatProfile),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeleeProfileError {
    FactoryKind,
    ByteSetting,
    Lifetime,
    FixedDescriptor,
}

impl MeleeProfile {
    /// Symbolic initialized values from42cde0. Checked GAME/WEP overrides must
    /// be applied by the normal configuration owner before action admission.
    pub const fn initialized(id: MeleeId) -> Self {
        match id {
            MeleeId::FirePunch => Self::FirePunch(FirePunchProfile {
                damage: 30,
                angle_degrees: 30,
                strength: 60,
                jump_percent: 100,
            }),
            MeleeId::DragonBall => Self::DragonBall(DragonBallProfile {
                initial_sound: 66,
                contact_sound: 67,
                resource: 503,
                damage: 30,
                strength: 60,
                angle_degrees: 60,
                active_ms: 500,
            }),
            MeleeId::Kamikaze => Self::Kamikaze(KamikazeProfile {
                dig_ms: 500,
                blast_power: 50,
                initial_sound: 63,
                damage: 30,
                strength: 120,
                angle_degrees: 30,
            }),
            MeleeId::Prod => Self::Prod(ProdProfile {
                damage: 0,
                strength: 5,
                angle_degrees: 22,
            }),
            MeleeId::BaseballBat => Self::BaseballBat(BatProfile {
                damage: 30,
                strength: 120,
            }),
        }
    }

    pub const fn id(self) -> MeleeId {
        match self {
            Self::FirePunch(_) => MeleeId::FirePunch,
            Self::DragonBall(_) => MeleeId::DragonBall,
            Self::Kamikaze(_) => MeleeId::Kamikaze,
            Self::Prod(_) => MeleeId::Prod,
            Self::BaseballBat(_) => MeleeId::BaseballBat,
        }
    }

    /// Kind4's423b70 sound prelude, after the common424 acknowledgement and
    /// before the factory/actor/task dispatch. This is separate from hit sound.
    pub const fn fire_sound(self) -> Option<u32> {
        match self {
            Self::BaseballBat(_) => Some(0x40),
            Self::DragonBall(p) => Some(p.initial_sound),
            Self::Kamikaze(p) => Some(p.initial_sound),
            Self::FirePunch(_) | Self::Prod(_) => None,
        }
    }

    ///424090 kind4 direction. Bat/Kamikaze use positive cosine in the firing
    /// packet; their later consumers determine the physical Y sign. There is
    /// no firearm trigger-spread draw on any of these five branches.
    pub fn packet_direction(self, aim: i32, facing: i32) -> Result<[i32; 2], ContactError> {
        if facing != -1 && facing != 1 {
            return Err(ContactError::Facing);
        }
        if !(0..=0x10000).contains(&aim) {
            return Err(ContactError::Aim);
        }
        Ok(match self {
            Self::FirePunch(_) | Self::Prod(_) => [0, 0],
            Self::DragonBall(_) => [facing << 16, 0],
            Self::BaseballBat(_) | Self::Kamikaze(_) => {
                let angle = if facing < 0 { 0x20000 - aim } else { aim };
                let direction = phase_vector((angle / 2) as u16);
                [direction.x, direction.y.wrapping_neg()]
            }
        })
    }

    /// Admit the recovered setting domains before actor/inventory/RNG changes.
    /// GAME maps ordinary melee numeric overrides to unsigned bytes; Dragon
    /// Ball lifetime and Kamikaze dig duration are unsigned16. Kamikaze blast
    /// power retains the full unsigned8 value for the common crater composer.
    /// Configurable6c is deliberately excluded from identity checks.
    pub fn checked(self, factory_kind: [u32; 2]) -> Result<Self, MeleeProfileError> {
        if factory_kind != self.id().factory_kind() {
            return Err(MeleeProfileError::FactoryKind);
        }
        let byte = |value: i32| (0..=255).contains(&value);
        let settings_ok = match self {
            Self::FirePunch(p) => [p.damage, p.angle_degrees, p.strength, p.jump_percent]
                .into_iter()
                .all(byte),
            Self::DragonBall(p) => {
                if !(0..=65535).contains(&p.active_ms) {
                    return Err(MeleeProfileError::Lifetime);
                }
                if (p.initial_sound, p.contact_sound, p.resource) != (66, 67, 503) {
                    return Err(MeleeProfileError::FixedDescriptor);
                }
                [p.damage, p.strength, p.angle_degrees]
                    .into_iter()
                    .all(byte)
            }
            Self::Kamikaze(p) => {
                if !(0..=65535).contains(&p.dig_ms) {
                    return Err(MeleeProfileError::Lifetime);
                }
                if p.initial_sound != 63 {
                    return Err(MeleeProfileError::FixedDescriptor);
                }
                [p.blast_power, p.damage, p.strength, p.angle_degrees]
                    .into_iter()
                    .all(byte)
            }
            Self::Prod(p) => [p.damage, p.strength, p.angle_degrees]
                .into_iter()
                .all(byte),
            Self::BaseballBat(p) => [p.damage, p.strength].into_iter().all(byte),
        };
        if settings_ok {
            Ok(self)
        } else {
            Err(MeleeProfileError::ByteSetting)
        }
    }
}
