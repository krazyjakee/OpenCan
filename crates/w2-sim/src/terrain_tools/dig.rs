use super::{DigProfile, TerrainToolProfileError};
use crate::fixed_word::fixed_mul;
use crate::melee::{ContactError, ContactSpec, directed_impulse};

///The family continuation of actor250/1dc/1e0/1e4, stored by the existing
///physical actor's controls transaction and included in canonical state.
///This retains no actor position, velocity, health or random stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DigState {
    pub remaining_ms: i32,
    pub torch_phase: i32,
    pub torch_whole: i32,
    pub torch_anchor_x: i32,
}

///Actual context holder identity. Atlas crops/offsets belong to the prepared
///common resource owner and must be bound before these operations are enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigMask {
    Drill,
    TorchLeftUp,
    TorchLeftFlat,
    TorchLeftDown,
    TorchRightUp,
    TorchRightFlat,
    TorchRightDown,
}

impl DigMask {
    pub const ALL: [Self; 7] = [
        Self::Drill,
        Self::TorchLeftUp,
        Self::TorchLeftFlat,
        Self::TorchLeftDown,
        Self::TorchRightUp,
        Self::TorchRightFlat,
        Self::TorchRightDown,
    ];

    pub const fn context_slot(self) -> u32 {
        match self {
            Self::Drill => 0x21c,
            Self::TorchLeftUp => 0x23c,
            Self::TorchLeftFlat => 0x240,
            Self::TorchLeftDown => 0x244,
            Self::TorchRightUp => 0x248,
            Self::TorchRightFlat => 0x24c,
            Self::TorchRightDown => 0x250,
        }
    }

    ///4403e0's exact half-open Masks.IMG crops and absolute source origins.
    pub const fn atlas_crop(self) -> [u16; 4] {
        match self {
            Self::Drill => [104, 8, 123, 34],
            Self::TorchLeftUp => [320, 0, 352, 32],
            Self::TorchLeftFlat => [256, 0, 288, 32],
            Self::TorchLeftDown => [288, 0, 320, 32],
            Self::TorchRightUp => [256, 32, 288, 64],
            Self::TorchRightFlat => [320, 32, 352, 64],
            Self::TorchRightDown => [288, 32, 320, 64],
        }
    }

    pub const fn atlas_origin(self) -> [i32; 2] {
        match self {
            Self::Drill => [113, 19],
            Self::TorchLeftUp => [337, 19],
            Self::TorchLeftFlat => [273, 19],
            Self::TorchLeftDown => [305, 19],
            Self::TorchRightUp => [273, 51],
            Self::TorchRightFlat => [337, 51],
            Self::TorchRightDown => [305, 51],
        }
    }

    ///Before building the right-facing holders,4403e0 copies raw pixels
    ///(256+i,y) to(354-i,y+32), i0..95/y0..31. Preserve the three untouched
    ///columns256..258; a generic image flip would move the actual footprint.
    pub const fn raw_atlas_pixel(x: i32, y: i32) -> [i32; 2] {
        if x >= 259 && x <= 354 && y >= 32 && y < 64 {
            [610 - x, y - 32]
        } else {
            [x, y]
        }
    }

    ///4228c0 rereads facing AFTER immediate contacts; directionY was captured
    ///earlier. Equality at either1999 threshold keeps the flat holder.
    pub fn torch(facing: i32, direction_y: i32) -> Result<Self, TerrainToolProfileError> {
        let offset = if direction_y < -0x1999 {
            0
        } else if direction_y > 0x1999 {
            2
        } else {
            1
        };
        match (facing, offset) {
            (-1, 0) => Ok(Self::TorchLeftUp),
            (-1, 1) => Ok(Self::TorchLeftFlat),
            (-1, _) => Ok(Self::TorchLeftDown),
            (1, 0) => Ok(Self::TorchRightUp),
            (1, 1) => Ok(Self::TorchRightFlat),
            (1, _) => Ok(Self::TorchRightDown),
            _ => Err(TerrainToolProfileError::Facing),
        }
    }
}

impl DigState {
    pub const fn new(duration_ms: i32) -> Self {
        Self {
            remaining_ms: duration_ms,
            torch_phase: 0,
            torch_whole: 0,
            torch_anchor_x: 0,
        }
    }

    pub fn enter_torch(&mut self, duration_ms: i32, requested_floor_x: i32) {
        *self = Self {
            torch_anchor_x: requested_floor_x,
            ..Self::new(duration_ms)
        };
    }

    ///421170 decrements BEFORE its random branch, including the last visit.
    ///422740 decrements only after both actual position probes allow it to
    ///continue. Neither clamps negative values to zero.
    pub fn decrement(&mut self) -> bool {
        self.remaining_ms = self.remaining_ms.wrapping_sub(20);
        self.remaining_ms > 0
    }

    ///4227a9..42283b: ratef5c, nine-pixel horizontal cycle, current signed Y
    ///plus two4023fc products then wrapping shift2 /5. Keep both fixed-point
    ///roundings; combine neither into a float nor one algebraic product.
    pub fn torch_position(
        &mut self,
        current: [i32; 2],
        facing: i32,
        direction_y: i32,
    ) -> Result<[i32; 2], TerrainToolProfileError> {
        if facing != -1 && facing != 1 {
            return Err(TerrainToolProfileError::Facing);
        }
        self.torch_phase = self.torch_phase.wrapping_add(0xf5c);
        let whole = self.torch_phase >> 16;
        if self.torch_whole != whole {
            self.torch_whole = whole;
            self.torch_anchor_x = current[0];
        }
        let x = self.torch_anchor_x.wrapping_add(
            (self.torch_phase & 0xffff)
                .wrapping_mul(facing)
                .wrapping_mul(9),
        );
        let dy = fixed_mul(fixed_mul(direction_y, 0x90000), 0xf5c).wrapping_shl(2) / 5;
        Ok([x, current[1].wrapping_add(dy)])
    }
}

///4211c4 uses bits16..19 of ONE1138 draw, not a modulo probability or draw
///from the visual113c stream. The failed branch consumes no jitter/sign draws.
pub const fn drill_cuts(draw: u32) -> bool {
    draw & 0xf0000 < 0x50000
}

pub fn drill_sample(
    position: [i32; 2],
    facing: i32,
    x_draw: u32,
    y_draw: u32,
) -> Result<[i32; 2], TerrainToolProfileError> {
    if facing != -1 && facing != 1 {
        return Err(TerrainToolProfileError::Facing);
    }
    Ok([
        position[0].wrapping_add(
            ((x_draw & 0xffff) as i32)
                .wrapping_mul(3)
                .wrapping_sub(0x18000)
                .wrapping_sub(facing.wrapping_shl(17)),
        ),
        position[1].wrapping_add((y_draw & 0xffff) as i32),
    ])
}

impl DigProfile {
    pub fn drill_contact(
        self,
        center: [i32; 2],
        sign_draw: u32,
    ) -> Result<ContactSpec, ContactError> {
        ContactSpec {
            center,
            half_extent: [16 << 16, 16 << 16],
            damage: self.damage,
            impulse: directed_impulse(
                self.angle_degrees,
                self.strength,
                if sign_draw & 0x100 == 0 { 1 } else { -1 },
            )?,
            kind: 2,
            sound: 0x35,
            effect: 0,
            category_mask: 0x806600,
            direct: true,
        }
        .checked()
    }

    pub fn torch_contact(
        self,
        proposed: [i32; 2],
        facing: i32,
    ) -> Result<ContactSpec, ContactError> {
        ContactSpec {
            center: [
                proposed[0].wrapping_add(facing.wrapping_mul(12 << 16)),
                proposed[1],
            ],
            half_extent: [12 << 16, 25 << 16],
            damage: self.damage,
            impulse: directed_impulse(self.angle_degrees, self.strength, facing)?,
            kind: 7,
            sound: 0x17,
            effect: 0,
            category_mask: 0x806600,
            direct: true,
        }
        .checked()
    }
}
