//! The Wormies window icon, drawn at startup from the shapes in
//! `docs/art/wormies-icon.svg` so the client ships no image files.

/// Icon edge in pixels.
pub(super) const SIZE: u32 = 64;
/// Supersamples per pixel edge, for antialiased edges.
const SAMPLES: u32 = 4;
/// The SVG's coordinate space.
const ART: f32 = 512.0;
const SKY_TOP: [f32; 3] = rgb(0x3f, 0xa9, 0xf5);
const SKY_BOTTOM: [f32; 3] = rgb(0xa8, 0xe0, 0xff);
const GRASS: [f32; 3] = rgb(0x4c, 0xaf, 0x50);
const SOIL_TOP: [f32; 3] = rgb(0x9a, 0x63, 0x37);
const SOIL_BOTTOM: [f32; 3] = rgb(0x5b, 0x38, 0x20);
const BURROW: [f32; 3] = rgb(0x3b, 0x24, 0x14);
const WORM_LIGHT: [f32; 3] = rgb(0xff, 0xa6, 0xc9);
const WORM_DARK: [f32; 3] = rgb(0xec, 0x6a, 0x9c);
const WORM_OUTLINE: [f32; 3] = rgb(0xb8, 0x40, 0x6f);
/// The worm's centre line: two cubic Béziers rising out of the burrow.
const SPINE: [[[f32; 2]; 4]; 2] = [
    [
        [230.0, 392.0],
        [214.0, 310.0],
        [300.0, 286.0],
        [290.0, 214.0],
    ],
    [
        [290.0, 214.0],
        [284.0, 172.0],
        [244.0, 160.0],
        [236.0, 132.0],
    ],
];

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
    let in_burrow = ((x - 236.0) / 96.0).powi(2) + ((y - 368.0) / 22.0).powi(2) <= 1.0;
    // The body is hidden below ground except inside the burrow mouth.
    if y < 368.0 || in_burrow {
        let distance = distance_to(spine, [x, y]);
        if distance <= 44.0 {
            return Some(lerp(WORM_LIGHT, WORM_DARK, (x - 190.0) / 150.0));
        }
        if distance <= 52.0 {
            return Some(WORM_OUTLINE);
        }
    }
    Some(if in_burrow {
        BURROW
    } else if y >= 380.0 {
        lerp(SOIL_TOP, SOIL_BOTTOM, (y - 380.0) / (ART - 380.0))
    } else if y >= 356.0 {
        GRASS
    } else {
        lerp(SKY_TOP, SKY_BOTTOM, y / ART)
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

fn lerp(from: [f32; 3], to: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|channel| from[channel] + (to[channel] - from[channel]) * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_is_a_rounded_tile_with_the_pink_worm_in_front_of_the_sky() {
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
        let worm = at(36, 30);
        assert_eq!(worm[3], 255);
        assert!(
            worm[0] > worm[1] && worm[0] > worm[2],
            "worm is pink: {worm:?}"
        );
        let sky = at(8, 24);
        assert!(sky[2] > sky[0], "sky is blue: {sky:?}");
    }
}
