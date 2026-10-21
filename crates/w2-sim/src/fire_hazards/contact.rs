//!41f390 first eligible registry contact and41f750 terrain accumulator.
use super::*;

impl FlameState {
    pub(super) fn contact<W: FireWorld>(&mut self, world: &mut W) -> Result<(), W::Error> {
        let extent = self.strength.wrapping_mul(15).wrapping_add(0x50000);
        let mut index = 0;
        while index < world.candidate_count() {
            let candidate = world.candidate(index);
            index += 1;
            let Some(candidate) = candidate else { continue };
            if FireHit::CATEGORY_MASK & 1_u32.wrapping_shl(candidate.category & 31) == 0 {
                continue;
            }
            let x = self
                .position
                .x
                .wrapping_sub(candidate.position.x)
                .wrapping_abs();
            let y = self
                .position
                .y
                .wrapping_sub(candidate.position.y)
                .wrapping_abs();
            if x >= extent || y >= extent {
                continue;
            }
            let offset = MotionVelocity {
                x: candidate.position.x.wrapping_sub(self.position.x),
                y: candidate
                    .position
                    .y
                    .wrapping_sub(self.position.y)
                    .wrapping_sub(0x80000),
            };
            let direction = normalize_vector(offset)
                .map_or(MotionVelocity { x: 0, y: 0 }, |vector| vector.direction);
            let hit = FireHit {
                position: self.position,
                impulse: MotionVelocity {
                    x: direction.x,
                    y: direction
                        .y
                        .wrapping_add(if direction.y < 0 { -0x4ccc } else { 0x4ccc }),
                },
                damage: self.seed.words[6],
            };
            world.contact(self, candidate.key, hit)?;
            self.cooldown = (world.random(GameRandomStream::State1138) & 127) as i32 + 100;
            self.particles(1, 0x27b, world);
            break;
        }
        Ok(())
    }

    pub(super) fn accumulate_terrain<W: FireWorld>(
        &mut self,
        world: &mut W,
    ) -> Result<(), W::Error> {
        self.terrain_accumulator = self.terrain_accumulator.wrapping_add(self.strength / 40);
        if self.terrain_accumulator & !0xffff >= 0x10000 {
            let tier = if self.strength >= 0xc000 {
                FireMaskTier::Strong
            } else if self.strength >= 0x8000 {
                FireMaskTier::Medium
            } else if self.strength >= 0x4000 {
                FireMaskTier::Weak
            } else {
                FireMaskTier::Faint
            };
            world.stamp(tier, self.position.x >> 16, self.position.y >> 16)?;
            self.terrain_accumulator &= 0xffff;
        }
        Ok(())
    }
}
