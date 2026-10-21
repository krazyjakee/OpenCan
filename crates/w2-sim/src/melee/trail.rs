use crate::random::{GameRandomStream, GameRandomStreams};

/// Actual45c920 request produced by an ascending Fire Punch/Kamikaze visit.
/// The existing effect owner consumes this request before the next contact or
/// terminal phase. Drawing is simulation work even when presentation is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeleeTrail {
    pub layer: u32,
    pub position: [i32; 2],
    pub velocity: [i32; 2],
}

impl MeleeTrail {
    pub fn fire_punch(position: [i32; 2], random: &mut GameRandomStreams) -> Self {
        Self::draw(position, -0x20000, 0xc0000, random)
    }

    pub fn kamikaze(position: [i32; 2], random: &mut GameRandomStreams) -> Self {
        Self::draw(position, 0, 0x60000, random)
    }

    fn draw(position: [i32; 2], offset: i32, layer: u32, random: &mut GameRandomStreams) -> Self {
        let mut draw = || (random.next_u32(GameRandomStream::State113c) & 0xffff) as i32;
        let vy = draw() - 0x8000;
        let vx = draw() - 0x8000;
        let y = position[1]
            .wrapping_add(draw().wrapping_mul(4))
            .wrapping_add(offset);
        let x = position[0]
            .wrapping_add(draw().wrapping_mul(4))
            .wrapping_add(offset);
        Self {
            layer,
            position: [x, y],
            velocity: [vx, vy],
        }
    }

    pub const fn words(self) -> [i32; 12] {
        [
            self.layer as i32,
            self.position[0],
            self.position[1],
            0,
            self.velocity[0],
            self.velocity[1],
            0,
            0,
            0x1f9,
            0,
            0x10000,
            0x51e,
        ]
    }
}
