//!41f7f0 live-event chronology composed with the owned family algorithms.
use super::*;

impl FlameState {
    pub(super) fn particles<H: FireWorld>(&self, count: i32, resource: i32, world: &mut H) {
        for _ in 0..count.max(0) {
            let x = (world.random(GameRandomStream::State113c) & 0xffff) as i32 - 0x8000;
            let y = (world.random(GameRandomStream::State113c) & 0xffff) as i32 - 0x8000;
            let phase = ((world.random(GameRandomStream::State113c) & 0xffff) / 200) as i32 + 0x20c;
            world.particle(FireParticle {
                words: [
                    0xdff00,
                    self.position.x,
                    self.position.y,
                    x,
                    y,
                    resource,
                    phase,
                ],
            });
        }
    }

    /// Return true only at the source's actual destruction branch. The common
    /// live registry, including same-visit child append, remains the caller's.
    pub fn advance<H: FireWorld>(&mut self, world: &mut H) -> Result<bool, H::Error> {
        world.activity();
        let hold_decay = self.advance_motion(world)?;
        self.spark_accumulator = self
            .spark_accumulator
            .wrapping_add(0x10000_i32.wrapping_sub(self.strength) / 24)
            .wrapping_add(0x51e);
        if self.spark_accumulator & !0xffff != 0 {
            self.particles(self.spark_accumulator >> 16, 0x281, world);
        }
        self.spark_accumulator &= 0xffff;
        if self.cooldown != 0 {
            self.cooldown = self.cooldown.wrapping_sub(20).max(0);
        }
        if self.cooldown == 0 && world.frame_counter().wrapping_add(self.seed.words[9]) & 15 != 0 {
            self.contact(world)?;
        }
        if self.elapsed >= 0 && self.strength >= 0x1999 && self.seed.words[9] > 0 {
            self.elapsed = self.elapsed.wrapping_add(20);
            if self.elapsed >= self.seed.words[8] {
                let mut child = self.seed;
                child.words[9] = child.words[9].wrapping_sub(1);
                child.words[0] = self.position.x;
                child.words[1] = self.position.y;
                child.words[2] = self.velocity.x.wrapping_mul(3) / 4;
                child.words[3] = self.velocity.y.wrapping_mul(3) / 4;
                if self.seed.words[4] == 0 {
                    child.words[4] = -1;
                    spawn_child(&mut child, world)?;
                    child.words[4] = 1;
                }
                spawn_child(&mut child, world)?;
                self.elapsed = -1;
            }
        }
        if !hold_decay {
            self.strength = self.strength.wrapping_sub(self.decay);
        }
        if self.strength <= 0 {
            return Ok(true);
        }
        if self.position.y >> 16 >= world.retirement_line()
            || world.retirement_solid(self.position.x >> 16, self.position.y >> 16)?
        {
            self.particles(
                self.seed.words[9].wrapping_mul(4).wrapping_add(4),
                0x27c,
                world,
            );
            world.effect(FireEffect::retirement(self.position));
            return Ok(true);
        }
        self.phase = self.phase.wrapping_add(0x5e3) & 0xffff;
        world.position_notice(6, self.position);
        self.visual_offset.x = ((world.random(GameRandomStream::State1138) & 0xffff) as i32)
            .wrapping_mul(3)
            .wrapping_sub(0x18000);
        self.visual_offset.y = ((world.random(GameRandomStream::State1138) & 0xffff) as i32)
            .wrapping_mul(3)
            .wrapping_sub(0x18000);
        self.accumulate_terrain(world)?;
        Ok(false)
    }
}
