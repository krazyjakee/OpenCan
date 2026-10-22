use super::FirearmId;
use crate::ground_step::GroundPosition;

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

impl FirearmPrelude {
    ///423f7a..423feb: the ejected case, a twelve-word45c920 request at layer
    ///60000 from the shooter's pre-424 position. Each axis takes the low half
    ///of its 113c draw less 0x18000 (Y drawn first), X turned to face behind
    ///the shooter, then the environment gravity (motion registry338).
    pub const fn puff_words(
        self,
        position: GroundPosition,
        facing: i32,
        gravity: i32,
        y_draw: u32,
        x_draw: u32,
    ) -> [u32; 12] {
        let vx = ((x_draw & 0xffff) as i32 - 0x18000).wrapping_mul(facing);
        let vy = (y_draw & 0xffff) as i32 - 0x18000;
        let resource = self.puff_resource | if facing > 0 { 0x40000 } else { 0 };
        [
            0x60000,
            position.x as u32,
            position.y as u32,
            0,
            vx as u32,
            vy as u32,
            0,
            gravity as u32,
            resource,
            0,
            0xa0000,
            0x1999,
        ]
    }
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
