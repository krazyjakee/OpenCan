//! Original 427270/405460 cloud lifetime. Its constructor uses a private
//! 12345678 LCG; work and drawing consume no shared gameplay random words.

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cloud {
    order: u32,
    phase: u32,
    step: u32,
    resource: u32,
    position: [i32; 2],
    previous_x: i32,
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
                previous_x: x,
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
            let previous_x = cloud.position[0];
            let mut wrapped = false;
            cloud.phase = cloud.phase.wrapping_add(cloud.step);
            cloud.position[0] = cloud.position[0]
                .wrapping_add(cloud.velocity.wrapping_add(cloud.wind.wrapping_mul(10)));
            if cloud.position[0] < left {
                cloud.position[0] = right;
                wrapped = true;
            } else if cloud.position[0] > right {
                cloud.position[0] = left;
                wrapped = true;
            }
            cloud.previous_x = if wrapped {
                cloud.position[0]
            } else {
                previous_x
            };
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

    pub(super) fn snap(&mut self) {
        for cloud in &mut self.items {
            cloud.previous_x = cloud.position[0];
        }
    }

    /// 3eb only submits the resource at original detail 5. Snapping and
    /// clipping remain with the shared normal scene packet consumer.
    /// Returns each packet alongside its optional 16.16 sub-pixel horizontal
    /// interpolation offset when `smooth` is enabled.
    pub(super) fn packets(
        &self,
        smooth: bool,
        fraction: f64,
    ) -> impl Iterator<Item = ([u32; 9], i32)> + '_ {
        let f = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.items.iter().map(move |cloud| {
            let subpixel_x = if smooth {
                let dx = i64::from(cloud.position[0]) - i64::from(cloud.previous_x);
                let interp_x = if dx.abs() > i64::from(i32::MAX) {
                    cloud.position[0]
                } else {
                    cloud
                        .previous_x
                        .wrapping_add((dx as f64 * f).round() as i32)
                };
                interp_x.wrapping_sub(cloud.position[0] & !0xffff)
            } else {
                0
            };
            (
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
                ],
                subpixel_x,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_clouds_interpolate_subpixel_and_snap_on_wrap() {
        let mut clouds = Clouds::new(false, 0, 1920 << 16).unwrap();
        let initial_x = clouds.items[0].position[0];
        let step_x = clouds.items[0].velocity;
        assert_ne!(step_x, 0);

        clouds.work_visit(0);
        let moved_x = clouds.items[0].position[0];
        assert_eq!(moved_x, initial_x.wrapping_add(step_x));

        // Classic mode leaves sub-pixel offset zero.
        let (_, classic_sub) = clouds.packets(false, 0.5).next().unwrap();
        assert_eq!(classic_sub, 0);

        // Smooth mode at 0.5 interpolates halfway in full 16.16 precision.
        let (packet, smooth_sub) = clouds.packets(true, 0.5).next().unwrap();
        let drawn_x = (packet[3] as i32).wrapping_add(smooth_sub);
        let expected_mid = initial_x.wrapping_add(step_x / 2);
        assert!((drawn_x - expected_mid).abs() <= 1);

        // Wrapping across the horizontal border snaps previous_x to the new edge.
        clouds.items[0].position[0] = (1920 + 127) << 16;
        clouds.items[0].velocity = 4 << 16;
        clouds.items[0].wind = 0;
        clouds.work_visit(0);
        let wrapped_x = clouds.items[0].position[0];
        assert_eq!(wrapped_x, -128 << 16);
        let (wrapped_packet, wrapped_sub) = clouds.packets(true, 0.5).next().unwrap();
        assert_eq!(
            (wrapped_packet[3] as i32).wrapping_add(wrapped_sub),
            wrapped_x
        );

        // Explicit snap collapses history to current pose.
        clouds.items[0].previous_x = wrapped_x - (10 << 16);
        clouds.snap();
        let (snapped_packet, snapped_sub) = clouds.packets(true, 0.5).next().unwrap();
        assert_eq!(
            (snapped_packet[3] as i32).wrapping_add(snapped_sub),
            wrapped_x
        );
    }
}
