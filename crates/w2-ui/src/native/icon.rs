//! The OpenCan window icon, drawn at startup from the shapes in
//! `docs/art/opencan-icon.svg` so the client ships no image files.

/// Icon edge in pixels.
pub(super) const SIZE: u32 = 64;
/// Supersamples per pixel edge, for antialiased edges.
const SAMPLES: u32 = 4;
/// The SVG's coordinate space.
const ART: f32 = 512.0;
const BACKGROUND: [f32; 3] = rgb(0x6c, 0x5c, 0xe7);
const HALO: [f32; 3] = rgb(0x7f, 0x70, 0xf0);
const OUTLINE: [f32; 3] = rgb(0x1d, 0x14, 0x46);
const STRIPE_LIGHT: [f32; 3] = rgb(0xff, 0x7e, 0xb6);
const STRIPE_DARK: [f32; 3] = rgb(0xff, 0x5f, 0xa2);
/// The worm's centre line: the SVG path's three cubic Béziers, with the
/// smooth (`S`) control points reflected.
const SPINE: [[[f32; 2]; 4]; 3] = [
    [
        [96.0, 330.0],
        [140.0, 200.0],
        [210.0, 200.0],
        [236.0, 300.0],
    ],
    [
        [236.0, 300.0],
        [262.0, 400.0],
        [330.0, 410.0],
        [372.0, 290.0],
    ],
    [
        [372.0, 290.0],
        [414.0, 170.0],
        [420.0, 170.0],
        [440.0, 196.0],
    ],
];
/// Half the SVG stroke widths: the outline, then the striped body inside it.
const OUTLINE_RADIUS: f32 = 56.0;
const BODY_RADIUS: f32 = 42.0;
/// The stripe pattern: 20 dark units in every 64, turned by -18 degrees.
const STRIPE_PERIOD: f32 = 64.0;
const STRIPE_WIDTH: f32 = 20.0;
const STRIPE_ANGLE: f32 = 18.0;
const EYE: [f32; 2] = [436.0, 200.0];
const EYE_RADIUS: f32 = 11.0;

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// Straight-alpha RGBA rows for `winit::window::Icon::from_rgba`.
pub(super) fn rgba() -> Vec<u8> {
    let spine = spine();
    let step = ART / (SIZE * SAMPLES) as f32;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for row in 0..SIZE {
        for column in 0..SIZE {
            let mut sum = [0.0; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = ((column * SAMPLES + sx) as f32 + 0.5) * step;
                    let y = ((row * SAMPLES + sy) as f32 + 0.5) * step;
                    if let Some(colour) = sample(x, y, &spine) {
                        for channel in 0..3 {
                            sum[channel] += colour[channel];
                        }
                        sum[3] += 1.0;
                    }
                }
            }
            for channel in 0..3 {
                let value = if sum[3] > 0.0 {
                    sum[channel] / sum[3]
                } else {
                    0.0
                };
                pixels.push((value * 255.0).round() as u8);
            }
            pixels.push((sum[3] / (SAMPLES * SAMPLES) as f32 * 255.0).round() as u8);
        }
    }
    pixels
}

fn sample(x: f32, y: f32, spine: &[[f32; 2]]) -> Option<[f32; 3]> {
    let corner = 112.0;
    let dx = ((x - ART / 2.0).abs() - (ART / 2.0 - corner)).max(0.0);
    let dy = ((y - ART / 2.0).abs() - (ART / 2.0 - corner)).max(0.0);
    if dx * dx + dy * dy > corner * corner {
        return None;
    }
    if (x - EYE[0]).hypot(y - EYE[1]) <= EYE_RADIUS {
        return Some(OUTLINE);
    }
    let distance = distance_to(spine, [x, y]);
    if distance <= BODY_RADIUS {
        // The pattern is rotated by -18 degrees, so undo that to find its column.
        let (sin, cos) = STRIPE_ANGLE.to_radians().sin_cos();
        let column = (x * cos - y * sin).rem_euclid(STRIPE_PERIOD);
        return Some(if column < STRIPE_WIDTH {
            STRIPE_DARK
        } else {
            STRIPE_LIGHT
        });
    }
    if distance <= OUTLINE_RADIUS {
        return Some(OUTLINE);
    }
    Some(if (x - ART / 2.0).hypot(y - ART / 2.0) <= 200.0 {
        HALO
    } else {
        BACKGROUND
    })
}

fn spine() -> Vec<[f32; 2]> {
    let mut points = vec![SPINE[0][0]];
    for [p0, p1, p2, p3] in SPINE {
        for step in 1..=32 {
            let t = step as f32 / 32.0;
            let u = 1.0 - t;
            let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |axis: usize| {
                weights[0] * p0[axis]
                    + weights[1] * p1[axis]
                    + weights[2] * p2[axis]
                    + weights[3] * p3[axis]
            };
            points.push([at(0), at(1)]);
        }
    }
    points
}

fn distance_to(polyline: &[[f32; 2]], point: [f32; 2]) -> f32 {
    polyline
        .windows(2)
        .map(|segment| {
            let [a, b] = [segment[0], segment[1]];
            let along = [b[0] - a[0], b[1] - a[1]];
            let offset = [point[0] - a[0], point[1] - a[1]];
            let length = along[0] * along[0] + along[1] * along[1];
            let t = ((offset[0] * along[0] + offset[1] * along[1]) / length).clamp(0.0, 1.0);
            (offset[0] - t * along[0]).hypot(offset[1] - t * along[1])
        })
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_is_a_rounded_tile_with_the_striped_pink_worm_on_purple() {
        let pixels = rgba();
        assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
        let at = |x: u32, y: u32| {
            let index = ((y * SIZE + x) * 4) as usize;
            [
                pixels[index],
                pixels[index + 1],
                pixels[index + 2],
                pixels[index + 3],
            ]
        };
        assert_eq!(at(0, 0)[3], 0, "rounded corners are transparent");
        let worm = at(29, 37);
        assert_eq!(worm[3], 255);
        assert!(
            worm[0] > worm[1] && worm[0] > worm[2],
            "worm is pink: {worm:?}"
        );
        let background = at(8, 24);
        assert!(
            background[2] > background[0] && background[2] > background[1],
            "background is purple: {background:?}"
        );
    }
}
