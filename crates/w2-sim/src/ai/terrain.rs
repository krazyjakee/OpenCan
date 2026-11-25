use crate::terrain::MonoMask;

/// Read-only terrain analysis used by original CPU scoring. `lower_limit` is
/// the current world's original27c limit, supplied by its existing owner.
#[derive(Clone, Copy, Debug)]
pub struct CpuTerrain<'a> {
    pub pixels: MonoMask<'a>,
    pub lower_limit: u16,
}

/// Original4568a0 result. A negative status is a fall-distance encoding; the
/// returned y then remains the input y, as in the actual out-parameter writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuTerrainStep {
    pub position: [i32; 2],
    pub status: i32,
}

impl CpuTerrain<'_> {
    ///456770 probes only the perimeter of the five-by-five square, in this
    ///order, and stops at the first nonzero original terrain pixel.
    #[inline]
    pub fn blocked(self, [x, y]: [i32; 2]) -> bool {
        let layout = self.pixels.layout();
        let clip = layout.clip();
        // When the entire 5x5 perimeter lies inside the validated clip, every
        // bit is in-bounds and the 16 perimeter bits can be tested directly by
        // byte masks without repeated clip/offset validation.
        if x >= clip.left + 2 && x <= clip.right - 3 && y >= clip.top + 2 && y <= clip.bottom - 3 {
            let rows = self.pixels.rows();
            let stride = layout.stride();
            let left = (x - 2) as usize;
            let byte = left >> 3;
            let shift = left & 7;
            let r0 = (y - 2) as usize * stride + byte;
            let r1 = r0 + stride;
            let r2 = r1 + stride;
            let r3 = r2 + stride;
            let r4 = r3 + stride;
            if shift <= 3 {
                let edge_mask = 0x1f_u8 << shift;
                let side_mask = 0x11_u8 << shift;
                return (((rows[r0] | rows[r4]) & edge_mask)
                    | ((rows[r1] | rows[r2] | rows[r3]) & side_mask))
                    != 0;
            }
            let edge = 0x1f_u16 << shift;
            let edge_lo = edge as u8;
            let edge_hi = (edge >> 8) as u8;
            let side_lo = 1_u8 << shift;
            let side_hi = 1_u8 << (shift - 4);
            return ((((rows[r0] | rows[r4]) & edge_lo)
                | ((rows[r0 + 1] | rows[r4 + 1]) & edge_hi))
                | (((rows[r1] | rows[r2] | rows[r3]) & side_lo)
                    | ((rows[r1 + 1] | rows[r2 + 1] | rows[r3 + 1]) & side_hi)))
                != 0;
        }
        const OFFSETS: [[i32; 2]; 16] = [
            [-2, -2],
            [-1, -2],
            [0, -2],
            [1, -2],
            [2, -2],
            [-2, -1],
            [2, -1],
            [-2, 0],
            [2, 0],
            [-2, 1],
            [2, 1],
            [-2, 2],
            [-1, 2],
            [0, 2],
            [1, 2],
            [2, 2],
        ];
        OFFSETS
            .iter()
            .any(|&[dx, dy]| self.pixels.get(x.wrapping_add(dx), y.wrapping_add(dy)) != 0)
    }

    ///4568a0's pixel-space search, distinct from the worm's real footprint and
    ///ground-step service. CPU safety probes must not move an actual actor.
    pub fn step(self, position: [i16; 2], direction: i8, limit: u8) -> CpuTerrainStep {
        self.step_words(position.map(i32::from), i32::from(direction), limit)
    }

    fn step_words(self, position: [i32; 2], direction: i32, limit: u8) -> CpuTerrainStep {
        let x = position[0].wrapping_add(direction);
        let mut y = position[1];
        if self.blocked([x, y]) {
            for _ in 0..limit {
                y = y.wrapping_sub(1);
                if !self.blocked([x, y]) {
                    return CpuTerrainStep {
                        position: [x, y],
                        status: 1,
                    };
                }
            }
            return CpuTerrainStep {
                position,
                status: 0,
            };
        }
        for _ in 0..limit {
            if self.blocked([x, y.wrapping_add(1)]) {
                return CpuTerrainStep {
                    position: [x, y],
                    status: 1,
                };
            }
            y = y.wrapping_add(1);
        }
        //The original starts this scan again at the ORIGINAL y; it does not
        //reuse the just-exhausted local search coordinate.
        y = position[1];
        let mut status = -1;
        while y <= i32::from(self.lower_limit) {
            y = y.wrapping_add(1);
            if self.blocked([x, y]) {
                break;
            }
            status -= 1;
        }
        CpuTerrainStep {
            position: [x, position[1]],
            status,
        }
    }

    ///4569b0's directional safety value. The fixed256 visits and five-pixel
    ///step are original search limits, independent of presentation cadence.
    pub fn safety(self, position: [i16; 2], direction: i8) -> i32 {
        let mut position = position.map(i32::from);
        let bottom = i32::from(self.lower_limit);
        while position[1] < bottom && !self.blocked([position[0], position[1].wrapping_add(1)]) {
            position[1] += 1;
        }
        if position[1] >= bottom {
            return 0x13333;
        }
        for visits in 0..256 {
            let result = self.step_words(position, i32::from(direction), 5);
            position = result.position;
            if result.status == 0 {
                return 0;
            }
            if result.status < 0 {
                position[1] = position[1].wrapping_sub(result.status + 1);
                if position[1] >= bottom {
                    return ((256 - visits) << 8) + 0x3333;
                }
            }
        }
        0x3333
    }
}

/// Shared nine-point approximate footprint query used by original CPU
/// predictors (`452f90`, `43c770`, `405950`). Keep the repeated left-middle
/// probe: replacing it with the unqueried right-middle point would change
/// original planning decisions.
#[inline]
pub(super) fn footprint_occupied(
    [x, y]: [i32; 2],
    occupied: &mut impl FnMut(i32, i32) -> bool,
) -> bool {
    const OFFSETS: [[i32; 2]; 9] = [
        [-4, -4],
        [0, -4],
        [4, -4],
        [-4, 0],
        [0, 0],
        [-4, 0],
        [-4, 4],
        [0, 4],
        [4, 4],
    ];
    OFFSETS
        .iter()
        .any(|&[dx, dy]| occupied(x.wrapping_add(dx), y.wrapping_add(dy)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{ClipRect, MaskLayout};

    #[test]
    fn perimeter_probe_preserves_the_hollow_center_and_real_clip() {
        let layout = MaskLayout::packed(8, 8).unwrap();
        let mut rows = [0_u8; 8];
        rows[3] = 1 << 3;
        let terrain = CpuTerrain {
            pixels: MonoMask::new(layout, &rows).unwrap(),
            lower_limit: 8,
        };
        assert!(!terrain.blocked([3, 3]));
        assert!(terrain.blocked([3, 5]));
        assert!(!terrain.blocked([-3, -3]));
    }

    #[test]
    fn exhausted_drop_retains_original_y_and_safety_reports_the_real_edge() {
        let rows = [0_u8; 8];
        let terrain = CpuTerrain {
            pixels: MonoMask::new(MaskLayout::packed(8, 8).unwrap(), &rows).unwrap(),
            lower_limit: 8,
        };
        assert_eq!(
            terrain.step([3, 2], 1, 5),
            CpuTerrainStep {
                position: [4, 2],
                status: -8,
            }
        );
        assert_eq!(terrain.safety([3, 2], 1), 0x13333);
    }

    #[test]
    fn fast_blocked_matches_exact_perimeter_probe_for_every_shift_and_clip() {
        const OFFSETS: [[i32; 2]; 16] = [
            [-2, -2],
            [-1, -2],
            [0, -2],
            [1, -2],
            [2, -2],
            [-2, -1],
            [2, -1],
            [-2, 0],
            [2, 0],
            [-2, 1],
            [2, 1],
            [-2, 2],
            [-1, 2],
            [0, 2],
            [1, 2],
            [2, 2],
        ];
        // Width 21 exercises both padded strides and non-byte-aligned edges.
        let full = MaskLayout::aligned(21, 14).unwrap();
        let clipped = full
            .with_clip(ClipRect {
                left: 2,
                top: 2,
                right: 19,
                bottom: 12,
            })
            .unwrap();
        for layout in [full, clipped] {
            let stride = layout.stride();
            for bit_y in 0..14_i32 {
                for bit_x in 0..21_i32 {
                    let mut rows = [0_u8; 4 * 14];
                    rows[bit_y as usize * stride + (bit_x as usize >> 3)] = 1 << (bit_x & 7);
                    let pixels = MonoMask::new(layout, &rows).unwrap();
                    let terrain = CpuTerrain {
                        pixels,
                        lower_limit: 14,
                    };
                    for y in (bit_y - 3)..=(bit_y + 3) {
                        for x in (bit_x - 3)..=(bit_x + 3) {
                            let expected = OFFSETS.iter().any(|&[dx, dy]| {
                                pixels.get(x.wrapping_add(dx), y.wrapping_add(dy)) != 0
                            });
                            assert_eq!(
                                terrain.blocked([x, y]),
                                expected,
                                "mismatch at ({x}, {y}) with bit ({bit_x}, {bit_y})"
                            );
                        }
                    }
                }
            }
        }
    }
}
