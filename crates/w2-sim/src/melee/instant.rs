use super::{ContactError, ContactSpec};
use crate::hotseat_match::phase_vector;

/// Prod424e80 descriptor6c/70/74. Admission retains the checked GAME/WEP values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProdProfile {
    pub damage: i32,
    pub strength: i32,
    pub angle_degrees: i32,
}

/// Bat425275 descriptor6c/70. Direction is the existing prepared firing packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatProfile {
    pub damage: i32,
    pub strength: i32,
}

/// Original32-bit low-product arithmetic; no float conversion or new RNG.
pub fn directed_impulse(
    angle_degrees: i32,
    strength: i32,
    facing: i32,
) -> Result<[i32; 2], ContactError> {
    if facing != -1 && facing != 1 {
        return Err(ContactError::Facing);
    }
    let phase = angle_degrees.wrapping_shl(16) / 360;
    let direction = phase_vector(phase as u16);
    let x = (direction.x.wrapping_mul(strength) / 10).wrapping_mul(facing);
    // Preserve the original multiply followed by IDIV -10, including wrapping.
    let y = direction.y.wrapping_neg().wrapping_mul(strength) / -10;
    Ok([x, y])
}

impl ProdProfile {
    pub fn contact(self, position: [i32; 2], facing: i32) -> Result<ContactSpec, ContactError> {
        let impulse = directed_impulse(self.angle_degrees, self.strength, facing)?;
        ContactSpec {
            center: [
                position[0].wrapping_add(facing.wrapping_mul(6 << 16)),
                position[1],
            ],
            half_extent: [12 << 16, 12 << 16],
            damage: self.damage,
            impulse,
            kind: 0,
            sound: 0,
            effect: 0,
            category_mask: 0x2600,
            direct: true,
        }
        .checked()
    }
}

impl BatProfile {
    pub fn contact(
        self,
        position: [i32; 2],
        facing: i32,
        packet_direction: [i32; 2],
    ) -> Result<ContactSpec, ContactError> {
        if facing != -1 && facing != 1 {
            return Err(ContactError::Facing);
        }
        ContactSpec {
            center: [
                position[0].wrapping_add(facing.wrapping_mul(26 << 16)),
                position[1],
            ],
            half_extent: [26 << 16, 30 << 16],
            damage: self.damage,
            impulse: [
                packet_direction[0].wrapping_mul(self.strength) / 10,
                packet_direction[1].wrapping_mul(self.strength) / 10,
            ],
            kind: 6,
            sound: 0x41,
            effect: 0x1fa,
            category_mask: 0x806600,
            direct: true,
        }
        .checked()
    }
}
