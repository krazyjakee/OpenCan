//!41f590 support, airborne acceleration/damping and discrete contact sweep.
use super::*;

impl FlameState {
    /// True only when the accepted position changes:41f7f0 then skips decay.
    pub(super) fn advance_motion<W: FireWorld>(&mut self, world: &mut W) -> Result<bool, W::Error> {
        if world.ground_solid(
            self.position.x >> 16,
            (self.position.y >> 16).wrapping_add(1),
        )? {
            return Ok(false);
        }
        self.velocity.x = self.velocity.x.wrapping_add(world.wind());
        self.velocity.y = self
            .velocity
            .y
            .wrapping_add(world.gravity().wrapping_mul(2));
        self.velocity.x = self
            .velocity
            .x
            .wrapping_add((world.random(GameRandomStream::State1138) & 0xffff) as i32 - 0x8000);
        self.velocity.y = self
            .velocity
            .y
            .wrapping_add((world.random(GameRandomStream::State1138) & 0xffff) as i32 - 0x8000);
        self.velocity.x = fixed_mul(self.velocity.x, 0xe666);
        self.velocity.y = fixed_mul(self.velocity.y, 0xe666);
        let mut accepted = self.position;
        let mut fraction = 0x3333_i32;
        while fraction <= 0x10000 {
            let candidate = GroundPosition {
                x: self
                    .position
                    .x
                    .wrapping_add(fixed_mul(self.velocity.x, fraction)),
                y: self
                    .position
                    .y
                    .wrapping_add(fixed_mul(self.velocity.y, fraction)),
            };
            if world.ground_solid(candidate.x >> 16, candidate.y >> 16)? {
                self.velocity = MotionVelocity { x: 0, y: 0 };
                break;
            }
            accepted = candidate;
            fraction = fraction.wrapping_add(0x1999);
        }
        let moved = accepted != self.position;
        self.position = accepted;
        Ok(moved)
    }
}
