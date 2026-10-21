//! Selected437730/436f70/4370f0 target steering. The enclosing entity event
//! supplies the post-physics position/velocity and the actual terrain query.
use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::hotseat_match::{normalize_vector, phase_vector, vector_phase};
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomingProfile {
    /// Original body368:1 direct steering,2 terrain-aware pigeon steering.
    pub kind: u32,
    pub delay_ms: i32,
    pub duration_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomingState {
    pub target: GroundPosition,
    pub kind: u32,
    pub delay_ms: i32,
    pub remaining_ms: i32,
    pub initialized: bool,
    pub steering_velocity: MotionVelocity,
    /// Original348; submerge may permanently disable steering.
    pub mode: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomingStep {
    pub velocity: MotionVelocity,
    pub wrote_velocity: bool,
    /// Original428 owner notification occurs when a nonzero delay expires.
    pub delay_expired: bool,
}

impl HomingState {
    pub fn new(target: GroundPosition, profile: HomingProfile) -> Self {
        Self {
            target,
            kind: profile.kind,
            delay_ms: profile.delay_ms,
            remaining_ms: profile.duration_ms,
            initialized: false,
            steering_velocity: MotionVelocity { x: 0, y: 0 },
            mode: 2,
        }
    }

    pub fn advance(
        &mut self,
        position: GroundPosition,
        velocity: MotionVelocity,
        wet: bool,
        impact_mask: u32,
        mut solid: impl FnMut(i32, i32) -> bool,
    ) -> Result<HomingStep, FixedDivError> {
        let mut step = HomingStep {
            velocity,
            wrote_velocity: false,
            delay_expired: false,
        };
        if self.mode != 2 {
            return Ok(step);
        }
        if wet && impact_mask & 0x400000 != 0 {
            self.mode = 0;
            return Ok(step);
        }
        if self.delay_ms != 0 {
            self.delay_ms = self.delay_ms.wrapping_sub(20);
            if self.delay_ms <= 0 {
                self.delay_ms = 0;
                step.delay_expired = true;
            }
            return Ok(step);
        }
        if self.remaining_ms == 0 {
            return Ok(step);
        }
        if self.kind == 1 || self.kind == 2 {
            if !self.initialized {
                self.steering_velocity = velocity;
                self.initialized = true;
            }
            let delta = MotionVelocity::new(
                self.target.x.wrapping_sub(position.x),
                self.target.y.wrapping_sub(position.y),
            );
            if let Some(normal) = normalize_vector(delta)
                && normal.magnitude as i32 >= 0x10000
            {
                let scale = 0x7800000_i32
                    .wrapping_sub(normal.magnitude as i32)
                    .clamp(0x1e00000, 0x7800000)
                    / 1920;
                self.steering_velocity.x = self
                    .steering_velocity
                    .x
                    .wrapping_add(fixed_mul(normal.direction.x, scale).wrapping_mul(2));
                self.steering_velocity.y = self
                    .steering_velocity
                    .y
                    .wrapping_add(fixed_mul(normal.direction.y, scale).wrapping_mul(2));
                self.steering_velocity = limit_proportional(self.steering_velocity)?;
                step.velocity = self.steering_velocity;
                step.wrote_velocity = true;
            }
            if self.kind == 2 {
                self.steering_velocity =
                    pigeon(position, self.target, self.steering_velocity, &mut solid);
                step.velocity = self.steering_velocity;
                step.wrote_velocity = true;
            }
        }
        self.remaining_ms = self.remaining_ms.wrapping_sub(20);
        if self.remaining_ms <= 0 {
            self.remaining_ms = 0;
            self.initialized = false;
        }
        Ok(step)
    }
}

fn limit_proportional(velocity: MotionVelocity) -> Result<MotionVelocity, FixedDivError> {
    let x = velocity.x.clamp(-0x100000, 0x100000);
    if x != velocity.x {
        return Ok(MotionVelocity {
            x,
            y: checked_fixed_div(fixed_mul(x, velocity.y), velocity.x)?,
        });
    }
    let y = velocity.y.clamp(-0x100000, 0x100000);
    if y != velocity.y {
        return Ok(MotionVelocity {
            x: checked_fixed_div(fixed_mul(y, velocity.x), velocity.y)?,
            y,
        });
    }
    Ok(velocity)
}

fn pigeon(
    position: GroundPosition,
    target: GroundPosition,
    velocity: MotionVelocity,
    solid: &mut impl FnMut(i32, i32) -> bool,
) -> MotionVelocity {
    let delta = MotionVelocity::new(
        target.x.wrapping_sub(position.x),
        target.y.wrapping_sub(position.y),
    );
    let distance = normalize_vector(delta).map_or(0, |normal| normal.magnitude as i32);
    let normal = normalize_vector(velocity);
    let direction = normal.map_or(MotionVelocity { x: 0, y: 0 }, |v| v.direction);
    let mut speed = normal.map_or(0, |v| v.magnitude as i32);
    let mut phase = i32::from(vector_phase(direction.x, direction.y.wrapping_neg()).unwrap_or(0));
    let mut side = 0;
    for offset in [5, 10, 15, 20] {
        if solid(position.x >> 16, (position.y >> 16).wrapping_sub(offset)) {
            side = -1;
            break;
        }
        if solid(position.x >> 16, (position.y >> 16).wrapping_add(offset)) {
            side = 1;
            break;
        }
    }
    let mut remaining = (distance >> 16).min(300);
    let direction = phase_vector(phase as u16);
    let mut probe = position;
    loop {
        if solid(probe.x >> 16, probe.y >> 16) {
            let negative = if side == 0 {
                delta.x > 0 && velocity.x > 0
            } else {
                (velocity.x > 0 && side == 1) || (velocity.x < 0 && side == -1)
            };
            let divisor = if negative { -700 } else { 700 };
            phase = phase.wrapping_add(remaining.wrapping_shl(16) / divisor);
            speed = 0xc0000;
            break;
        }
        probe.x = probe.x.wrapping_add(direction.x.wrapping_mul(10));
        probe.y = probe.y.wrapping_add(direction.y.wrapping_mul(10));
        remaining = remaining.wrapping_sub(20);
        if remaining <= 0 {
            break;
        }
    }
    let direction = phase_vector(phase as u16);
    MotionVelocity {
        x: fixed_mul(speed, direction.x).clamp(-0x100000, 0x100000),
        y: fixed_mul(speed, direction.y.wrapping_neg())
            .wrapping_neg()
            .clamp(-0x100000, 0x100000),
    }
}
