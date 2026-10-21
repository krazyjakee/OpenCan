//! Original fixed-word subdivision, coarse intersection and column-toggle fill.
use crate::{Error, HEIGHT, IndexedImage, MAX_CONTROL_POINTS, Mode, WIDTH, math};
use alloc::vec::Vec;
use w2_content::generation_random::GenerationPrelude;
use w2_sim::fixed_word::fixed_mul;

/// Shared by base selectors 3 and 5.
const LAYERED: &[[i32; 2]] = &[
    [120, 43],
    [1800, 43],
    [1800, 174],
    [960, 174],
    [960, 304],
    [1800, 304],
    [1800, 652],
    [120, 652],
    [120, 565],
    [960, 565],
    [960, 435],
    [120, 435],
];

const BASES: [&[[i32; 2]]; 8] = [
    &[[120, 695], [240, 261], [1680, 261], [1800, 695]],
    &[
        [120, 695],
        [240, 261],
        [600, 261],
        [720, 696],
        [1200, 696],
        [1320, 261],
        [1680, 261],
        [1800, 695],
    ],
    &[[120, 695], [240, 522], [1680, 522], [1800, 695]],
    LAYERED,
    &[[120, 43], [1800, 43], [1800, 565], [120, 565]],
    LAYERED,
    &[[120, 43], [1800, 43], [1440, 696], [360, 696]],
    &[[-120, 43], [2040, 43], [2040, 652], [-120, 652]],
];

fn push(points: &mut Vec<[i32; 2]>, point: [i32; 2]) -> Result<(), Error> {
    if points.len() == MAX_CONTROL_POINTS {
        return Err(Error::ControlPointLimit);
    }
    points.push(point);
    Ok(())
}

/// All additions/multiplications in original raster helpers retain signed words.
fn raster_terms(a: [i32; 2], b: [i32; 2], axis: usize, fill: bool) -> Option<(i32, i32, i32, i32)> {
    let minor = axis ^ 1;
    let start = a[axis].wrapping_add(0x7f) >> 8;
    let end = b[axis].wrapping_add(0x7f) >> 8;
    if start == end {
        return None;
    }
    let delta = b[axis].wrapping_sub(a[axis]);
    if delta == 0 {
        return None;
    }
    let slope = b[minor].wrapping_sub(a[minor]).wrapping_mul(256) / delta;
    let initial = a[minor].wrapping_mul(256).wrapping_add(
        start
            .wrapping_mul(256)
            .wrapping_sub(a[axis])
            .wrapping_add(128)
            .wrapping_mul(slope),
    );
    let final_word = b[minor].wrapping_mul(256).wrapping_add(
        end.wrapping_mul(256)
            .wrapping_sub(b[axis])
            .wrapping_add(128)
            .wrapping_mul(slope),
    );
    let count = end.wrapping_sub(start).unsigned_abs() as i32;
    let accumulator = initial.wrapping_add(0x8000);
    // The toggle helper subtracts the biased accumulator; coarse edges do not.
    let step = final_word.wrapping_sub(if fill { accumulator } else { initial }) / count;
    Some((start, count, accumulator, step))
}

fn coarse(image: &mut IndexedImage, a: [i32; 2], b: [i32; 2], draw: Option<u8>) -> i32 {
    let dx = b[0].wrapping_sub(a[0]);
    let dy = b[1].wrapping_sub(a[1]);
    let axis = usize::from(dy.unsigned_abs() > dx.unsigned_abs());
    let Some((mut major, count, mut accumulator, step)) = raster_terms(a, b, axis, false) else {
        return 0;
    };
    let direction = if b[axis].wrapping_add(0x7f) >> 8 >= major {
        1
    } else {
        -1
    };
    let mut intersections: i32 = 0;
    for _ in 0..count {
        let old = accumulator >> 16;
        let point = if axis == 0 {
            [major, old]
        } else {
            [old, major]
        };
        if let Some(value) = draw {
            image.set(point[0], point[1], value);
        } else {
            intersections = intersections.wrapping_add(i32::from(image.get(point[0], point[1])));
        }
        accumulator = accumulator.wrapping_add(step);
        if draw.is_none() && accumulator >> 16 != old {
            let point = if axis == 0 {
                [major, accumulator >> 16]
            } else {
                [accumulator >> 16, major]
            };
            intersections = intersections.wrapping_add(i32::from(image.get(point[0], point[1])));
        }
        major += direction;
    }
    intersections
}

fn toggle(image: &mut IndexedImage, mut a: [i32; 2], mut b: [i32; 2]) {
    if b[0] < a[0] {
        core::mem::swap(&mut a, &mut b);
    }
    let Some((mut x, count, mut accumulator, step)) = raster_terms(a, b, 0, true) else {
        return;
    };
    for _ in 0..count {
        let y = (accumulator >> 16).max(0);
        image.set(x, y, image.get(x, y) ^ 1);
        x += 1;
        accumulator = accumulator.wrapping_add(step);
    }
}

fn inside(point: [i32; 2]) -> bool {
    point.iter().all(|value| (*value & -65536) > 0xfffff)
        && point[0] >> 16 < WIDTH as i32 - 16
        && point[1] >> 16 < HEIGHT as i32 - 16
}

struct Subdivision<'a, F> {
    image: &'a mut IndexedImage,
    points: &'a mut Vec<[i32; 2]>,
    prelude: GenerationPrelude,
    math_profile: math::MathProfile,
    checkpoint: &'a mut F,
}
impl<F: FnMut() -> Result<(), Error>> Subdivision<'_, F> {
    fn edge(
        &mut self,
        mut a: [i32; 2],
        b: [i32; 2],
        mut random: u32,
        mut depth: usize,
    ) -> Result<(), Error> {
        loop {
            (self.checkpoint)()?;
            if depth > 32 {
                return Err(Error::ControlPointLimit);
            }
            let delta = [b[0].wrapping_sub(a[0]), b[1].wrapping_sub(a[1])];
            let (normal, length) = math::normalize(delta, self.math_profile)?;
            if length >> 16 < 64 {
                return push(self.points, a);
            }
            let coarse_a = [a[0] >> 8, a[1] >> 8];
            let coarse_b = [b[0] >> 8, b[1] >> 8];
            coarse(self.image, coarse_a, coarse_b, Some(0));
            let midpoint = [a[0].wrapping_add(b[0]) / 2, a[1].wrapping_add(b[1]) / 2];
            let mut selected = midpoint;
            if inside(midpoint) {
                let fraction = (length / WIDTH as i32).clamp(0, 65536);
                let coefficient = self.prelude.word_4248.wrapping_add(fixed_mul(
                    self.prelude.word_424c.wrapping_sub(self.prelude.word_4248),
                    fraction,
                ));
                let displacement = fixed_mul(
                    (random & 0xffff) as i32 - 0x8000,
                    fixed_mul(coefficient, length),
                );
                let candidate = [
                    midpoint[0].wrapping_sub(fixed_mul(
                        fixed_mul(normal[1], displacement),
                        self.prelude.word_4250 as i32,
                    )),
                    midpoint[1].wrapping_add(fixed_mul(
                        fixed_mul(normal[0], displacement),
                        self.prelude.word_4254 as i32,
                    )),
                ];
                if inside(candidate) {
                    let c = [candidate[0] >> 8, candidate[1] >> 8];
                    if coarse(self.image, coarse_a, c, None) == 0
                        && coarse(self.image, c, coarse_b, None) == 0
                    {
                        selected = candidate;
                    }
                }
            }
            let c = [selected[0] >> 8, selected[1] >> 8];
            coarse(self.image, coarse_a, c, Some(1));
            coarse(self.image, c, coarse_b, Some(1));
            self.edge(
                a,
                selected,
                random.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f),
                depth + 1,
            )?;
            a = selected;
            random = random.wrapping_mul(0x11c4ed).wrapping_add(0xb3a4875f);
            depth += 1;
        }
    }
}

fn spline(points: &[[i32; 2]], t: i32) -> [i32; 2] {
    let q = fixed_mul(t, t);
    let r = fixed_mul(q, t);
    let weights = [
        q.wrapping_sub(t)
            .wrapping_mul(3)
            .wrapping_sub(r)
            .wrapping_add(65536),
        r.wrapping_sub(q.wrapping_mul(2))
            .wrapping_mul(3)
            .wrapping_add(4 * 65536),
        t.wrapping_sub(r)
            .wrapping_add(q)
            .wrapping_mul(3)
            .wrapping_add(65536),
        r,
    ];
    core::array::from_fn(|axis| {
        let sum = points
            .iter()
            .zip(weights)
            .fold(0_i32, |sum, (point, weight)| {
                sum.wrapping_add(fixed_mul(point[axis], weight))
            });
        sum / 6
    })
}

pub(crate) fn shape(
    image: &mut IndexedImage,
    prelude: GenerationPrelude,
    mode: Mode,
    math_profile: math::MathProfile,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<(u32, u32, Vec<[i32; 2]>), Error> {
    let selector = prelude.selector as usize;
    let base = BASES[selector / 2];
    let base: Vec<_> = base
        .iter()
        .map(|point| point.map(|value| value.wrapping_shl(16)))
        .collect();
    let closed = selector >= 6;
    let scalar = u32::from(selector >= 8);
    let mut random = prelude.random;
    let mut points = Vec::new();
    if !closed {
        for _ in 0..3 {
            push(&mut points, base[0])?;
        }
    }
    let edges = if closed { base.len() } else { base.len() - 1 };
    for edge in 0..edges {
        let previous = if closed {
            (edge + base.len() - 1) % base.len()
        } else {
            edge
        };
        let next = if closed { edge } else { edge + 1 };
        coarse(
            image,
            base[previous].map(|v| v >> 8),
            base[next].map(|v| v >> 8),
            Some(1),
        );
    }
    for edge in 0..edges {
        let previous = if closed {
            (edge + base.len() - 1) % base.len()
        } else {
            edge
        };
        let next = if closed { edge } else { edge + 1 };
        Subdivision {
            image,
            points: &mut points,
            prelude,
            math_profile,
            checkpoint,
        }
        .edge(base[previous], base[next], random.next_u32(), 0)?;
    }
    if closed {
        for index in 0..4 {
            let point = points[index];
            push(&mut points, point)?;
        }
    } else {
        for _ in 0..4 {
            push(&mut points, *base.last().ok_or(Error::Arithmetic)?)?;
        }
    }
    image.pixels.fill(0);
    let mut first = None;
    let mut previous = None;
    for segment in points.windows(4).take(points.len().saturating_sub(4)) {
        for t in (0..65536).step_by(0x3333) {
            checkpoint()?;
            let point = spline(segment, t).map(|value| value >> 8);
            if let Some(last) = previous {
                toggle(image, last, point);
            } else {
                first = Some(point);
            }
            previous = Some(point);
        }
    }
    if closed && let (Some(last), Some(first)) = (previous, first) {
        toggle(image, last, first);
    }
    let step = if mode == Mode::Thumbnail { 12 } else { 1 };
    for x in (0..WIDTH).step_by(step) {
        checkpoint()?;
        let mut value = scalar as u8;
        for y in 0..HEIGHT {
            value ^= image.pixels[y * WIDTH + x];
            image.pixels[y * WIDTH + x] = value;
        }
    }
    if step != 1 {
        for y in (0..HEIGHT).step_by(step) {
            for x in (0..WIDTH).step_by(step) {
                image.set(
                    (x / step) as i32,
                    (y / step) as i32,
                    image.get(x as i32, y as i32),
                );
            }
        }
    }
    Ok((scalar, random.state(), points))
}
