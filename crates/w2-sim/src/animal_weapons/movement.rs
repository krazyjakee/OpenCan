//! Recovered437380 ground visit and4377f0 flight arithmetic.
//! The host lends the common body's existing collision/position primitives.

use super::AnimalState;
use crate::fixed_word::fixed_mul;
use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus};
use crate::hotseat_match::phase_vector;
use crate::motion_step::MotionVelocity;
use crate::random::GameRandomStream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalGait {
    pub speed_percent: i32,
    pub search_limit: i32,
    pub unsupported_angle: i32,
    pub unsupported_power_percent: i32,
    pub unsupported_cue: u32,
    pub jump_angle: i32,
    pub jump_power_percent: i32,
    pub jump_cue: u32,
}

impl AnimalGait {
    pub const fn from_words(words: [i32; 9]) -> Self {
        Self {
            speed_percent: words[0],
            search_limit: words[1],
            unsupported_angle: words[2],
            unsupported_power_percent: words[3],
            unsupported_cue: words[4] as u32,
            jump_angle: words[5],
            jump_power_percent: words[6],
            jump_cue: words[7] as u32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalWalkEnvironment {
    ///Raw virtual+e8 result; its common physical binding is host-owned.
    ///Do not infer a ceiling/sleep/angle meaning from this guard.
    pub guard_e8: bool,
    pub wet: bool,
    pub active: bool,
    pub waterline: i32,
    pub tick: u32,
}

/// Existing body operations, executed immediately in the surrounding match
/// transaction. `accept_position` is virtualfc: clear positions are committed,
/// including the forward/upward trials; it is not a read-only overlap query.
pub trait AnimalMovementHost {
    type Error;
    fn position(&self) -> GroundPosition;
    fn ground_step(&mut self, delta_x: i32, limit: i32) -> Result<GroundStep, Self::Error>;
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error>;
    fn collision_mask(&self) -> u32;
    fn set_collision_mask(&mut self, mask: u32);
    ///Virtual114/414680 with angular argument0: held90 blocks this write,
    ///94 scales each component, and the wake word is left unchanged.
    fn add_velocity(&mut self, velocity: MotionVelocity) -> Result<(), Self::Error>;
    fn request_detonation(&mut self) -> Result<(), Self::Error>;
    fn next_random(&mut self, stream: GameRandomStream) -> Result<u32, Self::Error>;
    ///Exact virtual48/413c00: replace the common old128 sound handle, then
    ///45bf60(cue,kind0,10000,10000,0). The host owns that handle separately
    ///from the flight loop3b4; no guessed kind3 or second RNG is permitted.
    fn walking_cue(&mut self, cue: u32) -> Result<(), Self::Error>;
}

pub const fn animal_walk_delta(speed_percent: i32, facing: i32) -> i32 {
    (speed_percent.wrapping_shl(17) / 100).wrapping_mul(facing)
}

/// IMUL truncates the speed product before unsigned DIV100. The cosine
/// product is negated AFTER fixed multiplication, preserving negative rounding.
pub fn animal_jump_velocity(
    angle: i32,
    power_percent: i32,
    facing: i32,
    draw: u32,
) -> MotionVelocity {
    let speed = ((0x50000_u32.wrapping_add((draw & 0xffff).wrapping_mul(2)))
        .wrapping_mul(power_percent as u32)
        / 100) as i32;
    let phase = (angle.wrapping_shl(16) / 360) as u16;
    let direction = phase_vector(phase);
    MotionVelocity::new(
        fixed_mul(direction.x, speed).wrapping_mul(facing),
        fixed_mul(direction.y.wrapping_neg(), speed).wrapping_neg(),
    )
}

pub fn animal_flight_velocity(steering: i32) -> MotionVelocity {
    let direction = phase_vector(steering as u16);
    MotionVelocity::new(direction.x.wrapping_mul(8), direction.y.wrapping_mul(8))
}

/// Four113c draws in original call order: velocityY, velocityX, positionY,
/// positionX. Candidate position is used even after a blocked move/retirement.
pub const fn animal_flight_particle(candidate: GroundPosition, draws: [u32; 4]) -> [i32; 12] {
    [
        0x60000,
        candidate
            .x
            .wrapping_add(((draws[3] & 0xffff) as i32).wrapping_mul(4)),
        candidate
            .y
            .wrapping_add(((draws[2] & 0xffff) as i32).wrapping_mul(4)),
        0,
        (draws[1] & 0xffff) as i32 - 0x8000,
        (draws[0] & 0xffff) as i32 - 0x8000,
        0,
        0,
        0x1f9,
        0,
        0x10000,
        0x51e,
    ]
}

impl AnimalState {
    /// Original437380; no second physics or terrain loop. Even successful
    /// look-ahead commits are followed by the terrain-only final placement.
    pub fn walk<H: AnimalMovementHost>(
        &mut self,
        gait: AnimalGait,
        environment: AnimalWalkEnvironment,
        host: &mut H,
    ) -> Result<(), H::Error> {
        if environment.guard_e8 || environment.wet || environment.active {
            return Ok(());
        }
        let original = host.position();
        let step = host.ground_step(
            animal_walk_delta(gait.speed_percent, self.facing),
            gait.search_limit,
        )?;
        let mut position = step.position;
        if step.status != GroundStepStatus::Blocked {
            host.accept_position(position)?;
        }
        let mut jump = false;
        if step.status == GroundStepStatus::Unsupported {
            if gait.unsupported_angle < 0 {
                return host.request_detonation();
            }
            if gait.unsupported_angle > 0 && gait.jump_angle != 1 {
                return self.jump(
                    gait.unsupported_angle,
                    gait.unsupported_power_percent,
                    gait.unsupported_cue,
                    environment.tick,
                    host,
                );
            }
            jump = gait.jump_angle >= 0;
        }
        if step.status == GroundStepStatus::Blocked {
            if gait.jump_angle >= 0 {
                self.facing = self.facing.wrapping_neg();
            }
            jump = true;
        }
        if position.y >> 16 >= environment.waterline {
            position.y = environment.waterline.wrapping_sub(1).wrapping_shl(16);
            jump = true;
        }
        if gait.jump_angle > 0 {
            if position.y.wrapping_sub(original.y).wrapping_abs() >= 0x40000 {
                jump = true;
            }
            let far = GroundPosition::new(
                position.x.wrapping_add(self.facing.wrapping_mul(60 << 16)),
                position.y.wrapping_sub(8 << 16),
            );
            if !host.accept_position(far)?
                || !host.accept_position(GroundPosition::new(
                    position.x.wrapping_add(self.facing.wrapping_mul(30 << 16)),
                    position.y,
                ))?
            {
                jump = true;
            }
            if jump
                && !host.accept_position(GroundPosition::new(
                    position.x,
                    position.y.wrapping_sub(48 << 16),
                ))?
            {
                jump = false;
            }
        }
        let previous = host.collision_mask();
        host.set_collision_mask(1 << 18);
        let placement = host.accept_position(position);
        host.set_collision_mask(previous);
        placement?;
        if !jump || gait.jump_angle == 0 {
            return Ok(());
        }
        if gait.jump_angle < 0 {
            return host.request_detonation();
        }
        self.jump(
            gait.jump_angle,
            gait.jump_power_percent,
            gait.jump_cue,
            environment.tick,
            host,
        )
    }

    fn jump<H: AnimalMovementHost>(
        &mut self,
        angle: i32,
        power: i32,
        cue: u32,
        tick: u32,
        host: &mut H,
    ) -> Result<(), H::Error> {
        let draw = host.next_random(GameRandomStream::State1138)?;
        host.add_velocity(animal_jump_velocity(angle, power, self.facing, draw))?;
        if cue != 0 && tick.wrapping_sub(self.last_sound_tick) > 25 {
            host.walking_cue(cue)?;
            self.last_sound_tick = tick;
        }
        Ok(())
    }
}
