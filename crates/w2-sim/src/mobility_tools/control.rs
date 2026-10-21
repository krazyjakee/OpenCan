/// Exact422470 activation operands, supplied from the current actor rather
/// than reconstructed from menu labels, stock or a second input state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParachuteGate {
    pub word_168: u32,
    pub word_13c: u32,
    pub word_140: u32,
    pub descriptor_kind: u32,
    pub descriptor_subkind: u32,
}

/// Call only at the existing41d3c0 fast-fall branch, which tests signed Vy
/// against80000 before calling422470. Enter7a before the factory emission;
/// then increment258, take the existing packet, dispatch and run419480.
/// Those ordered effects belong to the normal adapter, not this predicate.
pub const fn parachute_opening_requested(gate: ParachuteGate) -> bool {
    gate.word_168 != 0
        && gate.word_13c != 0
        && gate.word_140 == 0
        && gate.descriptor_kind == 4
        && gate.descriptor_subkind == 12
}

///422540 tests only these two actor words. Leaving7a must run the ordinary
///mode entry, which restores the wind coefficient and velocity scaling.
pub const fn parachute_should_close(word_13c: u32, word_140: u32) -> bool {
    word_13c == 0 || word_140 != 0
}

///41cd40's mode7a branch runs BEFORE the ordinary timer branch. Opposing
///inputs cancel first. The actual registry virtual1c word is halved with signed
///division, then virtual114 receives X/Y/zero; its94 scale stays caller-owned.
pub fn parachute_control_impulse(
    registry_1c: i32,
    left: u32,
    right: u32,
    up: u32,
    down: u32,
) -> crate::motion_step::MotionVelocity {
    let half = registry_1c / 2;
    let horizontal = if left != 0 && right == 0 {
        half.wrapping_neg()
    } else if right != 0 && left == 0 {
        half
    } else {
        0
    };
    let vertical = if up != 0 && down == 0 {
        half.wrapping_neg()
    } else if down != 0 && up == 0 {
        half
    } else {
        0
    };
    crate::motion_step::MotionVelocity::new(horizontal, vertical)
}

///4194f0's mobility-specific coefficient operations. The names identify the
///original virtual setter, not an unproved storage-field alias. ROOT binds
///these synchronous setters to its existing body words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobilityModeCoefficients {
    pub virtual_a0: i32,
    pub virtual_a4: Option<i32>,
    pub virtual_ac: Option<i32>,
}

pub fn mode_coefficients(previous: u32, next: u32, parachute_6c: i32) -> MobilityModeCoefficients {
    MobilityModeCoefficients {
        virtual_a0: if next == 0x7a { 0xcccc } else { 0x10000 },
        virtual_a4: matches!(next, 0x78 | 0x79).then_some(0xfeb8),
        virtual_ac: if next == 0x7a {
            Some(parachute_6c.wrapping_shl(16) / 100)
        } else if previous == 0x7a {
            Some(0)
        } else {
            None
        },
    }
}

///420580 initializes278 to1;420830 reads and post-decrements the signed
///counter only after Teleport's provider phase reaches10000. The original
///counter is owned by the caller's action, never by a presentation clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeleportBefore {
    pub word_278: i32,
}

impl Default for TeleportBefore {
    fn default() -> Self {
        Self { word_278: 1 }
    }
}

impl TeleportBefore {
    ///One actual principal visit. True requests the synchronous factory
    ///dispatch at this visit, before reading the resulting actor mode.
    pub fn advance(&mut self, phase: i32) -> bool {
        if phase < 0x10000 {
            return false;
        }
        let previous = self.word_278;
        self.word_278 = previous.wrapping_sub(1);
        previous == 0
    }
}
