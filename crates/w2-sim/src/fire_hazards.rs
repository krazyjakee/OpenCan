//! Original41efb0 retained flame task and41fc30 synchronous blast receiver.
//!
//! A value belongs to the caller's live ordered entity registry. This module
//! owns no registry, terrain, actor, random stream, rendering loop or clock.

mod contact;
mod emission;
mod motion;
mod sparks;
mod update;
mod world;

pub use emission::{PetrolFire, emit_oil_ignition, emit_petrol, spawn_child};
pub use sparks::{FIRE_SPARK_CATEGORY, FireSparkState, MAX_FIRE_SPARKS};
pub use world::{
    FireBlast, FireCandidate, FireEffect, FireHit, FireMaskTier, FireParticle, FireWorld,
};

///41efb0's shared registry category: hexadecimal13 (decimal19).
pub const FLAME_CATEGORY: u32 = 0x13;

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::hotseat_match::normalize_vector;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

/// Ten words copied by41efb0. Unknown field semantics remain raw until bound
/// to the selected producer; positions and velocities retain signed16.16 words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlameSeed {
    pub words: [i32; 10],
}

impl FlameSeed {
    pub const fn position(self) -> GroundPosition {
        GroundPosition::new(self.words[0], self.words[1])
    }
    pub const fn velocity(self) -> MotionVelocity {
        MotionVelocity::new(self.words[2], self.words[3])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlameError {
    Numeric(FixedDivError),
}

/// Retained state required by the cached update and child-emission consumers.
/// Fields follow behavior, not an original allocation/ABI layout contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlameState {
    pub seed: FlameSeed,
    pub elapsed: i32,
    pub strength: i32,
    pub phase: i32,
    pub decay: i32,
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub spark_accumulator: i32,
    pub visual_offset: MotionVelocity,
    pub terrain_accumulator: i32,
    pub cooldown: i32,
    pub appearance: u32,
}

impl FlameState {
    ///41efb0 consumes two1138 draws in order, even when presentation is hidden.
    /// The caller owns/increments the retained appearance serial and live count
    /// at actual successful construction; neither is inferred from frame count.
    pub fn construct(
        seed: FlameSeed,
        appearance_serial: u32,
        random: &mut GameRandomStreams,
    ) -> Result<Self, FlameError> {
        let phase = (random.next_u32(GameRandomStream::State1138) & 0xffff) as i32;
        //41f07a DIV leaves the quotient in EAX;41f07c retains EAX, not EDX.
        let variation = (random.next_u32(GameRandomStream::State1138) & 0xffff) / 500;
        let divisor = seed.words[7].wrapping_mul(50);
        let base = 0x03e8_0000_i32
            .checked_div(divisor)
            .ok_or(FlameError::Numeric(if divisor == 0 {
                FixedDivError::DivideByZero
            } else {
                FixedDivError::QuotientOverflow
            }))?;
        Ok(Self {
            seed,
            elapsed: 0,
            strength: 0xffff,
            phase,
            decay: base.wrapping_add(variation as i32),
            position: seed.position(),
            velocity: seed.velocity(),
            spark_accumulator: 0,
            visual_offset: MotionVelocity { x: 0, y: 0 },
            terrain_accumulator: 0,
            cooldown: 0,
            appearance: appearance_serial & 0xff,
        })
    }

    ///41fc30 receives3fd synchronously at its original ordered entity visit.
    /// It strengthens/moves the flame; it is not the actor's413fa0 hit formula.
    /// Exact-center and outside-radius inputs do nothing, including no RNG.
    pub fn receive_blast(&mut self, power: i32, origin: GroundPosition) -> Result<(), FlameError> {
        let radius = power.wrapping_mul(5).wrapping_shl(17);
        if radius == 0 {
            return Ok(());
        }
        let offset = MotionVelocity::new(
            self.position.x.wrapping_sub(origin.x),
            self.position.y.wrapping_sub(origin.y),
        );
        let distance = offset
            .x
            .wrapping_abs()
            .wrapping_add(offset.y.wrapping_abs());
        if distance > radius || distance == 0 {
            return Ok(());
        }
        let fraction = checked_fixed_div(radius.wrapping_sub(distance.max(0)), radius)
            .map_err(FlameError::Numeric)?;
        let amount = fixed_mul(power, fraction);
        let strength = self.strength.wrapping_add(amount.wrapping_shl(16) / 100);
        self.strength = if strength >= 0x10000 {
            0xffff
        } else {
            strength
        };
        if let Some(vector) = normalize_vector(offset) {
            self.velocity.x = self
                .velocity
                .x
                .wrapping_add(amount.wrapping_mul(vector.direction.x) / 2);
            self.velocity.y = self
                .velocity
                .y
                .wrapping_add(amount.wrapping_mul(vector.direction.y) / 2);
        }
        Ok(())
    }

    /// Original3eb's six45ce80 arguments. Resource/flags and its order word
    /// stay raw for the existing presentation consumer; no frame advances RNG.
    pub fn presentation_words(&self) -> [i32; 6] {
        [
            0xe0000_i32.wrapping_add(self.appearance as i32),
            self.position.x.wrapping_add(self.visual_offset.x),
            self.position.y.wrapping_add(self.visual_offset.y),
            0,
            0x258_i32.wrapping_sub(self.strength.wrapping_shl(2) >> 16),
            self.phase,
        ]
    }

    /// Every retained word participates in the common owner's canonical state.
    /// The entity key/order/live count are encoded by that registry, not here.
    pub fn canonical_words(&self) -> [u32; 24] {
        let mut words = [0; 24];
        for (dst, src) in words[..10].iter_mut().zip(self.seed.words) {
            *dst = src as u32;
        }
        words[10..].copy_from_slice(&[
            self.elapsed as u32,
            self.strength as u32,
            self.phase as u32,
            self.decay as u32,
            self.position.x as u32,
            self.position.y as u32,
            self.velocity.x as u32,
            self.velocity.y as u32,
            self.spark_accumulator as u32,
            self.visual_offset.x as u32,
            self.visual_offset.y as u32,
            self.terrain_accumulator as u32,
            self.cooldown as u32,
            self.appearance,
        ]);
        words
    }
}

#[cfg(test)]
mod tests;
