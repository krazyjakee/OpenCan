use super::FirearmId;

/// Original423b70's class1/kind selector, bound by42403c's seven cells.
/// These are global effects, never bank speech/charging voice ordinals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirearmSound {
    /// Start only when the existing actor loop handle314 is absent. The
    /// common presentation owner retains/stops that handle at its real scope.
    Loop(u32),
    Effect(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmPrelude {
    pub sound: FirearmSound,
    /// Registry image ID before facing>0 adds40000. The original query's
    /// remaining words are0,a0000,1999; it then draws113c Y followed by X.
    pub puff_resource: u32,
}

impl FirearmId {
    pub const fn prelude(self) -> FirearmPrelude {
        match self {
            Self::Uzi => FirearmPrelude {
                sound: FirearmSound::Loop(0x1002e),
                puff_resource: 0x292,
            },
            Self::Minigun => FirearmPrelude {
                sound: FirearmSound::Loop(0x1002f),
                puff_resource: 0x292,
            },
            Self::Shotgun => FirearmPrelude {
                sound: FirearmSound::Effect(0x30),
                puff_resource: 0x296,
            },
            Self::Handgun => FirearmPrelude {
                sound: FirearmSound::Effect(0x32),
                puff_resource: 0x292,
            },
        }
    }
}
