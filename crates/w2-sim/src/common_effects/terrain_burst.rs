//!45b1b0's selected audio/debris and45c470's two direct-construction rings.

use super::*;
use crate::mobility_tools::constraint::constraint_coefficients;
use core::fmt;

///Only the complete twelve-word42e construction packet is established here.
///The registry owns dispatch7/0,42e,50 and the actual receiver/lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonExplosion {
    pub words: [u32; 12],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainBurst {
    pub debris_insertions: u32,
    pub ring_attempts: u32,
    pub explosion: Option<CommonExplosion>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerrainBurstError<E> {
    PowerOutsideProfile(i32),
    World(E),
}

impl<E: fmt::Display> fmt::Display for TerrainBurstError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PowerOutsideProfile(power) => {
                write!(f, "common terrain burst power outside0..255: {power}")
            }
            Self::World(error) => error.fmt(f),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for TerrainBurstError<E> {}

///The admitted normal profile is power0..255. Reject before any service call.
///The before_debris callback performs original417040 after queued audio and
///before construction, using the SAME owner; terrain is not duplicated here.
///Same-owner audio precedes debris113c draws; the two rings follow debris.
///Ring construction bypasses45c3d0's quota through FireWorld::ring_particle.
///Queue the returned42e packet after the rings in this SAME owner transaction;
///this function does not invent that receiver or its subsequent lifecycle.
pub fn emit_terrain_burst<W: FireWorld>(
    effect: i32,
    power: i32,
    position: GroundPosition,
    world: &mut W,
    mut before_debris: impl FnMut(&mut W) -> Result<(), W::Error>,
    try_construct: impl FnMut(&mut W, CommonDebris) -> Result<bool, W::Error>,
) -> Result<TerrainBurst, TerrainBurstError<W::Error>> {
    if !(0..=255).contains(&power) {
        return Err(TerrainBurstError::PowerOutsideProfile(power));
    }
    if effect == 1 {
        let cue = (world.random(GameRandomStream::State113c) & 0xff) % 3 + 0x25;
        world.effect(FireEffect {
            position,
            words: [cue, 7, 0x10000, 0x10000, 0],
        });
    } else if (3..=5).contains(&effect) && world.random(GameRandomStream::State113c) & 0xf == 0 {
        world.effect(FireEffect {
            position,
            words: [0x33, 6, 0x10000, 0x10000, 0],
        });
    }
    before_debris(world).map_err(TerrainBurstError::World)?;
    let debris_insertions = emit_debris(
        position,
        (power.wrapping_shl(16) / 8).wrapping_add(2),
        power / 6,
        world,
        try_construct,
    )
    .map_err(TerrainBurstError::World)?;
    let mut rings = emit_blast_rings(effect, power, position, world)?;
    rings.debris_insertions = debris_insertions;
    Ok(rings)
}

///45c470's two direct-construction rings and following42e packet. The SAME
///math serves45b1b0's terrain burst and41c5d0's death labels. No sound, terrain
///or debris service runs here. Ring construction bypasses45c3d0's quota.
///The caller retains the returned42e after these rings in its same transaction.
pub fn emit_blast_rings<W: FireWorld>(
    effect: i32,
    power: i32,
    position: GroundPosition,
    world: &mut W,
) -> Result<TerrainBurst, TerrainBurstError<W::Error>> {
    if !(0..=255).contains(&power) {
        return Err(TerrainBurstError::PowerOutsideProfile(power));
    }
    let count = power / 10 + 3;
    let tier = if power < 30 {
        0
    } else if power < 45 {
        1
    } else {
        2
    };
    for (position_divisor, velocity_divisor, phase_base) in [(60, 30, 0x666), (100, 15, 0x3d7)] {
        //Original IDIV happens before the ordinary low-word IMUL, not after.
        let radius = (power + 5) / position_divisor;
        let speed = (power + 5) / velocity_divisor;
        for index in 0..count {
            let angle = (0x8000 + index * 0x10000) / count;
            let direction = constraint_coefficients(angle);
            let phase_step =
                ((world.random(GameRandomStream::State113c) & 0xffff) / 100) as i32 + phase_base;
            world.ring_particle(FireParticle {
                words: [
                    0x60001 + (index * count) % 32,
                    position
                        .x
                        .wrapping_add(direction.cosine.wrapping_mul(radius)),
                    position.y.wrapping_add(direction.sine.wrapping_mul(radius)),
                    direction.cosine.wrapping_mul(speed),
                    direction.sine.wrapping_mul(speed),
                    0x27b + tier,
                    phase_step,
                ],
            });
        }
    }
    let explosion = match effect {
        1 => {
            let tier = if power < 40 {
                0
            } else if power < 60 {
                1
            } else if power < 80 {
                2
            } else {
                3
            };
            Some((0x28d + tier, 0x1999))
        }
        2 => Some((0x295, 0x51e)),
        3..=5 => Some((0x291, 0x1999)),
        _ => None,
    }
    .map(|(resource, phase_delta)| CommonExplosion {
        words: [
            0x60000,
            position.x as u32,
            position.y as u32,
            0,
            0,
            0,
            0,
            0,
            resource,
            0,
            0x10000,
            phase_delta,
        ],
    });
    Ok(TerrainBurst {
        debris_insertions: 0,
        ring_attempts: (count * 2) as u32,
        explosion,
    })
}
