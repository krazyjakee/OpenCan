//! Cached425870/425a60 debris in the caller's existing common entity registry.
//!
//! This value owns no clock, registry, quota or random stream. The normal owner
//! inserts/removes it once under parent[5,0], maintaining the shared30d4 count.
//! Existing410ca0 sparks are emitted through the same borrowed fire services.

use crate::fire_hazards::{FireEffect, FireParticle, FireWorld};
use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::random::GameRandomStream;

mod terrain_burst;
pub use terrain_burst::{
    CommonExplosion, TerrainBurst, TerrainBurstError, emit_blast_rings, emit_terrain_burst,
};

mod death_labels;
pub use death_labels::emit_death_labels;

pub const MAX_COMMON_DEBRIS: usize = 24;
pub const COMMON_DEBRIS_PARENT: [u32; 2] = [5, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonDebris {
    pub spark_accumulator: i32,
    pub spark_delta: i32,
    pub phase: i32,
    pub phase_delta: i32,
    pub resource: i32,
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
}

impl CommonDebris {
    ///425870's six input words; the registry increments30d4 on actual insertion.
    pub const fn construct(words: [i32; 6]) -> Self {
        Self {
            spark_accumulator: 0,
            spark_delta: words[5].wrapping_mul(15),
            phase: 0,
            phase_delta: words[5],
            resource: words[4],
            position: GroundPosition::new(words[0], words[1]),
            velocity: MotionVelocity::new(words[2], words[3]),
        }
    }

    ///425a60's3ed visit. True requests immediate once-only registry removal.
    /// The caller stages this value and the shared services transaction together;
    /// a failed4175b0 query must not publish the partially advanced value.
    pub fn advance<W: FireWorld>(&mut self, world: &mut W) -> Result<bool, W::Error> {
        self.position.x = self.position.x.wrapping_add(self.velocity.x);
        self.position.y = self.position.y.wrapping_add(self.velocity.y);
        self.velocity.y = self.velocity.y.wrapping_add(world.gravity());
        self.phase = self.phase.wrapping_add(self.phase_delta);
        if (self.phase & !0xffff) >= 0x10000 {
            return Ok(true);
        }
        if self.position.y >> 16 >= world.retirement_line()
            || world.retirement_solid(self.position.x >> 16, self.position.y >> 16)?
        {
            world.effect(FireEffect {
                position: self.position,
                words: [0x17, 1, 0x20000, 0x10000, 0],
            });
            return Ok(true);
        }
        //425b8e overwrites constructor7c with the signed speed quotient.
        self.spark_delta = self
            .velocity
            .x
            .wrapping_abs()
            .wrapping_add(self.velocity.y.wrapping_abs())
            / 20;
        self.spark_accumulator = self.spark_accumulator.wrapping_add(self.spark_delta);
        while self.spark_accumulator >= 0x10000 {
            let resource = 0x281_i32.wrapping_sub(self.phase.wrapping_mul(3) >> 16);
            //45ca10 advances30c8 before45c3d0 checks the existing spark quota.
            let step = ((world.random(GameRandomStream::State30c8) & 0xffff) / 100)
                .wrapping_add(0x666) as i32;
            world.particle(FireParticle {
                words: [
                    0x60065,
                    self.position.x,
                    self.position.y,
                    0,
                    0,
                    resource,
                    step,
                ],
            });
            self.spark_accumulator = self.spark_accumulator.wrapping_sub(0x10000);
        }
        Ok(false)
    }

    ///3eb is a read-only45ce80 submission, with no phase update or random draw.
    pub const fn presentation_words(&self) -> [i32; 6] {
        [
            0x70000,
            self.position.x,
            self.position.y,
            0,
            self.resource | 0x800000,
            self.phase,
        ]
    }

    ///All nine retained425870 words; membership/count/order belong to the owner.
    pub const fn canonical_words(&self) -> [u32; 9] {
        [
            self.spark_accumulator as u32,
            self.spark_delta as u32,
            self.phase as u32,
            self.phase_delta as u32,
            self.resource as u32,
            self.position.x as u32,
            self.position.y as u32,
            self.velocity.x as u32,
            self.velocity.y as u32,
        ]
    }
}

///45c220 consumes four113c draws per attempt BEFORE the30d4<24/allocation
/// decision. The callback borrows the same owner, checks that shared quota and
/// inserts under[5,0]; false refuses insertion without suppressing these draws.
/// Returned count is actual successful insertions, never an independent pool.
///45b1b0 supplies `(power.wrapping_shl(16) / 8).wrapping_add(2)` as scale and
/// `power / 6` as attempts. Its blast/terrain/sound ordering remains the owner's.
pub fn emit_debris<W: FireWorld>(
    position: GroundPosition,
    velocity_scale: i32,
    attempts: i32,
    world: &mut W,
    mut try_construct: impl FnMut(&mut W, CommonDebris) -> Result<bool, W::Error>,
) -> Result<u32, W::Error> {
    let mut inserted = 0;
    for _ in 0..attempts {
        let x = (world.random(GameRandomStream::State113c) & 0xffff) as i32 - 0x8000;
        let y = (world.random(GameRandomStream::State113c) & 0xffff) as i32 - 0x18000;
        let resource = if world.random(GameRandomStream::State113c) & 0xffff >= 0x8000 {
            0x251
        } else {
            0x40251
        };
        //45c34c DIV40 retains EAX quotient, not EDX remainder, at45c34e.
        let phase_delta = (world.random(GameRandomStream::State113c) & 0xffff) / 40 + 0x28f;
        let debris = CommonDebris::construct([
            position.x,
            position.y,
            fixed_mul(velocity_scale, x),
            fixed_mul(velocity_scale, y),
            resource,
            phase_delta as i32,
        ]);
        if try_construct(world, debris)? {
            inserted += 1;
        }
    }
    Ok(inserted)
}

mod sprite_records;
pub use sprite_records::{
    COMMON_SPRITE_TASK_ADDRESS, COMMON_SPRITE_TASK_CATEGORY, CommonSpriteRecord,
    CommonSpriteRecords, MAX_COMMON_SPRITE_RECORDS,
};

#[cfg(test)]
mod tests;
