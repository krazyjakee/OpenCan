//!436e70 initial Petrol payload,41f250 descendants and40ac90 oil boundary.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetrolFire {
    /// Original descriptor11c byte;436e70 divides it by two toward zero.
    pub generation_setting: u8,
    pub decay_span: i32,
    pub child_delay_ms: i32,
}

impl PetrolFire {
    pub const fn seed(self, position: GroundPosition) -> FlameSeed {
        FlameSeed {
            words: [
                position.x,
                position.y,
                0,
                0x40000,
                0,
                8,
                1,
                self.decay_span,
                self.child_delay_ms,
                (self.generation_setting / 2) as i32,
            ],
        }
    }
}

/// Always one initial flame, including count0. Cue27 follows even when the
/// common allocator refuses that flame. The checked profile must supply a
/// nonzero constructor span regardless of the generation setting.
pub fn emit_petrol<W: FireWorld>(
    profile: PetrolFire,
    position: GroundPosition,
    world: &mut W,
) -> Result<(), W::Error> {
    world.construct(profile.seed(position))?;
    world.effect(FireEffect::burst(position));
    Ok(())
}

///41f250 mutates the actual reused packet, including when allocation fails.
/// The second sibling therefore starts from the first sibling's updated anchor.
pub fn spawn_child<W: FireWorld>(seed: &mut FlameSeed, world: &mut W) -> Result<bool, W::Error> {
    if world.live_flames() > 200 {
        return Ok(false);
    }
    let distance =
        ((world.random(GameRandomStream::State1138) & 3) as i32 + 3).wrapping_mul(seed.words[4]);
    let x = (seed.words[0] >> 16).wrapping_add(distance);
    let y = seed.words[1] >> 16;
    let mut free = None;
    for rise in 0..=6 {
        if !world.ground_solid(x, y.wrapping_sub(rise))? {
            free = Some(y.wrapping_sub(rise));
            break;
        }
    }
    if let Some(y) = free {
        seed.words[0] = x.wrapping_shl(16);
        seed.words[1] = y.wrapping_shl(16);
    } else {
        seed.words[4] = seed.words[4].wrapping_neg();
    }
    world.construct(*seed)
}

/// Original oil receiver's payload producer. The caller owns oil world state,
/// ignition/removal admission and its registry visit (#63). This function owns
/// the exact synchronous blast -> four constructors -> cue sequence only.
pub fn emit_oil_ignition<W: FireWorld>(
    position: GroundPosition,
    current: Option<&mut FlameState>,
    world: &mut W,
) -> Result<(), W::Error> {
    world.blast(
        current,
        FireBlast {
            position,
            effect_word: 1,
            impulse_percent: 100,
            power: 50,
            flags: 0,
        },
    )?;
    for (x, y) in [
        (-0x80000, -0x80000),
        (0x80000, -0x80000),
        (-0x80000, 0x80000),
        (0x80000, 0x80000),
    ] {
        world.construct(FlameSeed {
            words: [position.x, position.y, x, y, 0, 4, 1, 5000, 100, 15],
        })?;
    }
    world.effect(FireEffect::burst(position));
    Ok(())
}
