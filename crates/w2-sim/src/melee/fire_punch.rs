use super::{ContactError, ContactSpec, FirePunchProfile, directed_impulse};

impl FirePunchProfile {
    ///420e90..420e9c: low32-bit product before signed division.
    pub fn launch_velocity(self) -> [i32; 2] {
        [
            0,
            self.jump_percent
                .wrapping_shl(17)
                .wrapping_mul(3)
                .wrapping_neg()
                / 100,
        ]
    }

    /// Only the ascending, active6c principal runs this direct contact.
    pub fn contact(self, position: [i32; 2], facing: i32) -> Result<ContactSpec, ContactError> {
        ContactSpec {
            center: [
                position[0].wrapping_add(facing.wrapping_shl(19)),
                position[1],
            ],
            half_extent: [16 << 16, 30 << 16],
            damage: self.damage,
            impulse: directed_impulse(self.angle_degrees, self.strength, facing)?,
            kind: 8,
            sound: 0x44,
            effect: 0x1f8,
            category_mask: 0x802600,
            direct: true,
        }
        .checked()
    }
}

/// Entry and principal both reread authoritative motion before upward erasure.
pub fn fire_punch_erase_position(position: [i32; 2], velocity: [i32; 2]) -> Option<[i32; 2]> {
    (velocity[1] < 0).then(|| {
        [
            position[0] >> 16,
            (position[1].wrapping_add(velocity[1]) >> 16).wrapping_sub(2),
        ]
    })
}
