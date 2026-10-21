use super::{ContactError, ContactSpec, KamikazeProfile, directed_impulse};

impl KamikazeProfile {
    ///4216b2..4216c8 uses the newly written authoritative position.
    pub fn contact(self, position: [i32; 2], facing: i32) -> Result<ContactSpec, ContactError> {
        ContactSpec {
            center: position,
            half_extent: [24 << 16, 24 << 16],
            damage: self.damage,
            impulse: directed_impulse(self.angle_degrees, self.strength, facing)?,
            kind: 4,
            sound: 0x44,
            effect: 0x1f8,
            category_mask: 0x802600,
            direct: true,
        }
        .checked()
    }
}

/// Actor24c action timer, retained by the normal actor/action owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KamikazeAction {
    pub remaining_dig_ms: i32,
}

impl KamikazeAction {
    pub const fn new(profile: KamikazeProfile) -> Self {
        Self {
            remaining_dig_ms: profile.dig_ms,
        }
    }

    /// The original subtracts20 before deciding whether to erase terrain.
    /// A one-tick or already exhausted timer performs no erasure.
    pub fn advance_dig(&mut self) -> bool {
        if self.remaining_dig_ms != 0 {
            self.remaining_dig_ms = self.remaining_dig_ms.wrapping_sub(20).max(0);
        }
        self.remaining_dig_ms != 0
    }
}

///421480 direction admission: strict half-unit thresholds, then3/5 on both
/// nonzero diagonal components. The input is424090's actual firing direction.
pub fn kamikaze_direction(packet_direction: [i32; 2]) -> [i32; 2] {
    let quantize = |value: i32| {
        if value < -0x8000 {
            -65536
        } else if value > 0x8000 {
            65536
        } else {
            0
        }
    };
    let [mut x, mut y] = packet_direction.map(quantize);
    if x != 0 && y != 0 {
        x = x * 3 / 5;
        y = y * 3 / 5;
    }
    [x, y]
}

///421330 rounds down to whole pixels before its optional border clamps.
pub fn kamikaze_entry_position(
    position: [i32; 2],
    forced_borders: bool,
    clamp_top: bool,
) -> [i32; 2] {
    let mut rounded = position.map(|word| word & !0xffff);
    if forced_borders {
        rounded[0] = rounded[0].clamp(24 << 16, 1896 << 16);
        rounded[1] = rounded[1].clamp(24 << 16, 672 << 16);
    } else if clamp_top {
        rounded[1] = rounded[1].max(24 << 16);
    }
    rounded
}

/// Directed travel replaces the authoritative position; it does not create a
/// second movement controller or integrate another velocity step.
pub fn kamikaze_next_position(position: [i32; 2], direction: [i32; 2]) -> [i32; 2] {
    core::array::from_fn(|axis| {
        (position[axis] & !0xffff).wrapping_add(direction[axis].wrapping_mul(16))
    })
}
