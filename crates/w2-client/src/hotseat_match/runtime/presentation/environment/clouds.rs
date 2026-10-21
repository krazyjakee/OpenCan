//! Original 427270/405460 cloud lifetime. Its constructor uses a private
//! 12345678 LCG; work and drawing consume no shared gameplay random words.

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cloud {
    order: u32,
    phase: u32,
    step: u32,
    resource: u32,
    position: [i32; 2],
    velocity: i32,
    wind: i32,
    target: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Clouds {
    items: Vec<Cloud>,
    left: i32,
    right: i32,
}

impl Clouds {
    pub(super) fn new(bordered: bool, left: i32, right: i32) -> Result<Self, String> {
        let mut result = Self {
            items: Vec::new(),
            left,
            right,
        };
        if bordered {
            return Ok(result);
        }
        let width = right
            .checked_sub(left)
            .filter(|width| *width >= 65536)
            .ok_or("The cloud horizontal extent is unavailable.")?
            >> 16;
        let mut seed = 0x1234_5678_u32;
        for ordinal in 0_i32..32 {
            let x = ((left >> 16) + (seed & 0xffff) as i32 % width).wrapping_shl(16);
            seed = seed.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
            let mut velocity = (seed & 0xffff) as i32 + 0x8000;
            seed = seed.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
            if seed & 0x10000 != 0 {
                velocity = -velocity;
            }
            seed = seed.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
            let y = (-256 + 69 * ordinal / 32 + 43).wrapping_shl(16);
            let (step, resource) = match 2 - 3 * ordinal / 32 {
                0 => (0x200, 3),
                1 => (0x166, 4),
                _ => (0xcc, 5),
            };
            result.items.push(Cloud {
                order: 0x150000 - ordinal as u32,
                phase: x.wrapping_add(y) as u32 & 0xffff,
                step,
                resource,
                position: [x, y],
                velocity,
                wind: 0,
                target: 0,
            });
        }
        Ok(result)
    }

    /// 3ea precedes the controller's 42c notification. Position uses the
    /// previous wind; then the envelope advances toward the previous target.
    pub(super) fn work_visit(&mut self, next_target: i32) {
        let left = self.left.wrapping_sub(128 << 16);
        let right = self.right.wrapping_add(128 << 16);
        for cloud in &mut self.items {
            cloud.phase = cloud.phase.wrapping_add(cloud.step);
            cloud.position[0] = cloud.position[0]
                .wrapping_add(cloud.velocity.wrapping_add(cloud.wind.wrapping_mul(10)));
            if cloud.position[0] < left {
                cloud.position[0] = right;
            } else if cloud.position[0] > right {
                cloud.position[0] = left;
            }
            let difference = cloud.target.wrapping_sub(cloud.wind);
            cloud.wind = if difference.wrapping_abs() < 0x147 {
                cloud.target
            } else if cloud.wind < cloud.target {
                cloud.wind.wrapping_add(0x147)
            } else {
                cloud.wind.wrapping_sub(0x147)
            };
            cloud.target = next_target;
        }
    }

    /// 3eb only submits the resource at original detail 5. Snapping and
    /// clipping remain with the shared normal scene packet consumer.
    pub(super) fn packets(&self) -> impl Iterator<Item = [u32; 9]> + '_ {
        self.items.iter().map(|cloud| {
            [
                4,
                cloud.order,
                0,
                cloud.position[0] as u32 & 0xffff0000,
                cloud.position[1] as u32 & 0xffff0000,
                0,
                0,
                cloud.resource,
                cloud.phase,
            ]
        })
    }
}
