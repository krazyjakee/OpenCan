//! The battlefield simulation, in logical (game) pixels: a destructible
//! island, idling worms, falling debris and explosion effects, stepped at the
//! original's 50 Hz. Pure CPU state; drawing lives in `draw.rs`.

use crate::menu_art::recipes::Rgba;
use crate::menu_art::sprites::{GfxArt, Sheet, ThemeArt};

pub(super) const IDLES: [&str; 10] = [
    "idle-breathe",
    "blink",
    "blink-2",
    "idle-lazy",
    "idle-scratch",
    "idle-moustache",
    "idle-glance",
    "look-over",
    "look-up",
    "idle-peek",
];

/// JavaScript's `Math.round`: halves round up.
pub(super) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// mulberry32, as the prototype uses, so a seed builds the same island.
#[derive(Clone, Debug)]
pub(super) struct Mulberry(u32);

impl Mulberry {
    pub(super) fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub(super) fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let seed = self.0;
        let mut t = (seed ^ (seed >> 15)).wrapping_mul(1 | seed);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// Deterministic hills: four summed sines, shaped into one or two islands.
pub(super) fn make_heights(w: usize, h: usize, seed: u32) -> Vec<f64> {
    let mut rand = Mulberry::new(seed);
    let (wf, hf) = (w as f64, h as f64);
    let waves: Vec<(f64, f64, f64)> = (0..4)
        .map(|i| {
            let i = f64::from(i);
            let f = (0.6 + rand.next() * 1.4) * (i + 1.0) * std::f64::consts::TAU / wf;
            let p = rand.next() * std::f64::consts::TAU;
            (f, p, (hf * 0.11) / (i + 1.0))
        })
        .collect();
    let twin = rand.next() < 0.5;
    (0..w)
        .map(|x| {
            let x = x as f64;
            let u = x / wf;
            let mut island = (std::f64::consts::PI * ((u - 0.04) / 0.92).clamp(0.0, 1.0)).sin();
            if twin {
                island *= 1.0 - 0.85 * (-((u - 0.52) / 0.05).powi(2)).exp();
            }
            let hills: f64 = waves.iter().map(|(f, p, a)| a * (f * x + p).sin()).sum();
            // Where the island thins out the land sinks below the water line.
            hf * 0.95 - island * hf * 0.5 + hills * island
        })
        .collect()
}

#[derive(Clone, Debug)]
pub(super) struct Worm {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub flip: bool,
    /// Original slope latch: -1 uphill, 0 flat, +1 downhill.
    pub slope_pose: i8,
    pub anim: &'static str,
    pub start: i64,
    pub next: f64,
    pub drowned: bool,
}

impl Worm {
    pub(super) fn draw_animation(&self) -> &'static str {
        match (self.anim, self.slope_pose) {
            ("walk", -1) => "walk-up",
            ("walk", 1) => "walk-down",
            _ => self.anim,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Debris {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub frame: u32,
    pub depth: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Effect {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub start: i64,
}

pub(super) struct Scene {
    pub seed: u32,
    rand: Mulberry,
    /// Indices into the theme's objects, picked once per theme.
    picks: Vec<usize>,
    pub w: usize,
    pub h: usize,
    /// The island, `land.width` wide and `h` tall, drawn at `land_x`.
    pub land: Rgba,
    pub land_x: f64,
    pub water_y: f64,
    /// The island changed since it was last uploaded.
    pub land_dirty: bool,
    pub worms: Vec<Worm>,
    pub debris: Vec<Debris>,
    pub effects: Vec<Effect>,
    pub ticks: i64,
}

impl Scene {
    pub(super) fn new(theme: &ThemeArt, seed: u32) -> Self {
        let mut rand = Mulberry::new(seed);
        let count = theme.objects.len();
        let picks = (0..4)
            .filter_map(|_| {
                let pick = (rand.next() * count as f64) as usize;
                (pick < count).then_some(pick)
            })
            .collect();
        Self {
            seed,
            rand,
            picks,
            w: 0,
            h: 0,
            land: Rgba::new(0, 0, Vec::new()).expect("empty image"),
            land_x: 0.0,
            water_y: 0.0,
            land_dirty: false,
            worms: Vec::new(),
            debris: Vec::new(),
            effects: Vec::new(),
            ticks: 0,
        }
    }

    pub(super) fn is_built(&self) -> bool {
        self.w > 0 && self.h > 0
    }

    /// Rebuild the island and its worms for a `w`×`h` logical view.
    pub(super) fn resize(&mut self, w: usize, h: usize, theme: &ThemeArt) {
        self.w = w;
        self.h = h;
        self.build_terrain(theme);
        self.spawn_worms();
    }

    fn build_terrain(&mut self, theme: &ThemeArt) {
        let (w, h) = (self.w, self.h);
        let tw = js_round(w as f64 * 0.9).max(1.0) as usize;
        let heights = make_heights(tw, h, self.seed);
        let mut pixels = vec![0_u8; tw * h * 4];
        let soil = &theme.soil;
        for x in 0..tw {
            // The polygon's top edge at this column's centre.
            let top = (heights[x] + heights[(x + 1).min(tw - 1)]) / 2.0;
            let from = (top - 0.5).ceil().clamp(0.0, h as f64) as usize;
            for y in from..h {
                let s = ((y % soil.height) * soil.width + x % soil.width) * 4;
                let d = (y * tw + x) * 4;
                pixels[d..d + 4].copy_from_slice(&soil.pixels[s..s + 4]);
            }
        }
        // The grass strip's left 64 columns are the top edge, one per column.
        if let Some(grass) = &theme.grass {
            let columns = grass.width.min(64);
            for (x, &top) in heights.iter().enumerate() {
                if top > h as f64 || columns == 0 {
                    continue;
                }
                let y0 = js_round(top - 3.0) as i64;
                for row in 0..grass.height {
                    let y = y0 + row as i64;
                    if !(0..h as i64).contains(&y) {
                        continue;
                    }
                    let s = (row * grass.width + x % columns) * 4;
                    if grass.pixels[s + 3] == 0 {
                        continue;
                    }
                    let d = (y as usize * tw + x) * 4;
                    pixels[d..d + 4].copy_from_slice(&grass.pixels[s..s + 4]);
                }
            }
        }
        // Plant the theme objects behind the surface.
        let picks = self.picks.len();
        for (i, &pick) in self.picks.iter().enumerate() {
            let object = &theme.objects[pick].1;
            let spread = 0.15 + 0.7 * ((i as f64 + 0.5) / picks as f64);
            let x = (tw as f64 * spread + (self.rand.next() - 0.5) * 30.0).floor();
            let y = heights[(x.max(0.0) as usize).min(tw - 1)];
            if y > h as f64 * 0.8 {
                continue;
            }
            let left = js_round(x - object.width as f64 / 2.0) as i64;
            let top = js_round(y - object.height as f64 + 8.0) as i64;
            for oy in 0..object.height {
                let ly = top + oy as i64;
                if !(0..h as i64).contains(&ly) {
                    continue;
                }
                for ox in 0..object.width {
                    let lx = left + ox as i64;
                    let s = (oy * object.width + ox) * 4;
                    if !(0..tw as i64).contains(&lx) || object.pixels[s + 3] == 0 {
                        continue;
                    }
                    let d = (ly as usize * tw + lx as usize) * 4;
                    if pixels[d + 3] == 0 {
                        pixels[d..d + 4].copy_from_slice(&object.pixels[s..s + 4]);
                    }
                }
            }
        }
        self.land = Rgba::new(tw, h, pixels).expect("island size");
        self.land_x = js_round((w as f64 - tw as f64) / 2.0);
        self.water_y = js_round(h as f64 * 0.8);
        self.land_dirty = true;
    }

    /// First solid row at or below `from_y` in column `x`, or far below the
    /// view when the column is open.
    pub(super) fn surface(&self, x: f64, from_y: f64) -> f64 {
        let lx = js_round(x - self.land_x);
        let open = self.h as f64 + 50.0;
        if lx < 0.0 || lx >= self.land.width as f64 {
            return open;
        }
        let lx = lx as usize;
        let from = js_round(from_y).max(0.0) as usize;
        (from..self.h)
            .find(|&y| self.land.pixels[(y * self.land.width + lx) * 4 + 3] > 0)
            .map_or(open, |y| y as f64)
    }

    fn spawn_worms(&mut self) {
        let count = js_round(self.w as f64 / 110.0).clamp(4.0, 8.0);
        let tw = self.land.width as f64;
        let mut worms = Vec::new();
        for i in 0..count as usize {
            let spread = (i as f64 + self.rand.next() * 0.6) / count;
            let x = self.land_x + tw * (0.12 + 0.76 * spread);
            let y = self.surface(x, 0.0) - 1.0;
            let flip = self.rand.next() < 0.5;
            let start = (self.rand.next() * 100.0).floor() as i64;
            let next = 100.0 + (self.rand.next() * 300.0).floor();
            worms.push(Worm {
                x,
                y,
                vx: 0.0,
                vy: 0.0,
                flip,
                slope_pose: 0,
                anim: "idle-breathe",
                start,
                next,
                drowned: false,
            });
        }
        worms.retain(|worm| worm.y < self.water_y - 4.0);
        self.worms = worms;
        self.debris = (0..24).map(|_| self.new_debris(true)).collect();
    }

    fn new_debris(&mut self, anywhere: bool) -> Debris {
        let x = self.rand.next() * self.w as f64;
        let y = if anywhere {
            self.rand.next() * self.h as f64
        } else {
            -20.0
        };
        Debris {
            x,
            y,
            vx: (self.rand.next() - 0.3) * 0.4,
            vy: 0.25 + self.rand.next() * 0.4,
            frame: (self.rand.next() * 128.0) as u32,
            depth: 0.4 + self.rand.next() * 0.6,
        }
    }

    /// Blow a hole of `radius` at (`x`, `y`) in island space (the view before
    /// the island's parallax offset). True when any land was removed.
    pub(super) fn boom(&mut self, x: f64, y: f64, radius: f64) -> bool {
        if !self.is_built() {
            return false;
        }
        let cx = x - self.land_x;
        let (tw, h) = (self.land.width as i64, self.h as i64);
        let ring = radius + 2.5;
        let mut hit = false;
        let rows = ((y - ring).floor() as i64).max(0)..((y + ring).ceil() as i64 + 1).min(h);
        for py in rows {
            let columns =
                ((cx - ring).floor() as i64).max(0)..((cx + ring).ceil() as i64 + 1).min(tw);
            for px in columns {
                let d = (px as f64 + 0.5 - cx).hypot(py as f64 + 0.5 - y);
                let i = (py * tw + px) as usize * 4;
                let pixel = &mut self.land.pixels[i..i + 4];
                if pixel[3] == 0 {
                    continue;
                }
                if d <= radius {
                    pixel.fill(0);
                    hit = true;
                } else if d <= ring && d >= radius - 0.5 {
                    // A 3 px scorch ring at radius + 1, 35% black.
                    for channel in &mut pixel[..3] {
                        *channel = (f64::from(*channel) * 0.65).round() as u8;
                    }
                }
            }
        }
        self.land_dirty = true;
        let kind = if radius > 26.0 {
            "explosion-75"
        } else {
            "explosion-50"
        };
        self.effects.push(Effect {
            kind,
            x,
            y,
            start: self.ticks,
        });
        self.effects.push(Effect {
            kind: "smoke-dark-50",
            x,
            y: y - 6.0,
            start: self.ticks + 4,
        });
        for worm in &mut self.worms {
            let d = (worm.x - x).hypot(worm.y - 12.0 - y);
            if d < radius * 2.2 {
                worm.vy = -2.2 * (1.0 - d / (radius * 2.2)) - 0.6;
                worm.vx = if worm.x < x { -1.0 } else { 1.0 } * (1.4 - d / (radius * 2.0));
                worm.y -= 2.0;
                worm.anim = "fly-down";
                worm.start = self.ticks;
            }
        }
        hit
    }

    /// One 50 Hz tick.
    pub(super) fn step(&mut self, gfx: &GfxArt) {
        self.ticks += 1;
        let ticks = self.ticks;
        for index in 0..self.worms.len() {
            let mut worm = self.worms[index].clone();
            self.step_worm(&mut worm, gfx, ticks);
            self.worms[index] = worm;
        }
        self.worms.retain(|worm| !worm.drowned);
        for index in 0..self.debris.len() {
            let d = &mut self.debris[index];
            d.x += d.vx + ((ticks as f64 + f64::from(d.frame) * 7.0) / 40.0).sin() * 0.15;
            d.y += d.vy * d.depth;
            if d.y > self.water_y {
                self.debris[index] = self.new_debris(false);
            }
        }
        self.effects.retain(|effect| {
            gfx.fx
                .get(effect.kind)
                .is_some_and(|s| ticks - effect.start < s.frame_count() as i64 * 2)
        });
    }

    fn step_worm(&mut self, worm: &mut Worm, gfx: &GfxArt, ticks: i64) {
        let age = ticks - worm.start;
        let ground = self.surface(worm.x, worm.y - 6.0) - 1.0;
        if worm.y < ground - 1.0 || worm.vy < 0.0 {
            worm.slope_pose = 0;
            // Airborne: fall under gravity, land when the surface catches up.
            worm.vy = (worm.vy + 0.12).min(4.0);
            worm.y += worm.vy;
            worm.x += worm.vx;
            if worm.y >= ground && worm.vy > 0.0 {
                worm.y = ground;
                worm.vy = 0.0;
                worm.vx = 0.0;
                worm.anim = "land";
                worm.start = ticks;
                worm.next = (ticks + 12) as f64;
            }
            if worm.y > self.water_y + 10.0 {
                worm.drowned = true;
            }
            if worm.anim != "fly-down" && worm.vy > 1.5 {
                worm.anim = "fly-down";
                worm.start = ticks;
            }
            return;
        }
        worm.y = ground;
        if worm.anim == "walk" && age % 3 == 0 {
            let nx = worm.x + if worm.flip { 1.0 } else { -1.0 };
            let ny = self.surface(nx, worm.y - 6.0) - 1.0;
            if (ny - worm.y).abs() <= 4.0 && ny < self.water_y - 4.0 {
                worm.x = nx;
                worm.y = ny;
            } else {
                worm.flip = !worm.flip;
            }
        }
        if ticks as f64 >= worm.next {
            let roll = self.rand.next();
            if roll < 0.25 {
                worm.anim = "walk";
                worm.next = ticks as f64 + 60.0 + self.rand.next() * 160.0;
            } else if roll < 0.32 {
                worm.anim = "jump";
                worm.vy = -2.4;
                worm.vx = if worm.flip { 0.6 } else { -0.6 };
                worm.y -= 1.0;
            } else {
                worm.anim = IDLES[(self.rand.next() * IDLES.len() as f64) as usize % IDLES.len()];
                let play = gfx.anims.get(worm.anim).map_or(40, Sheet::play_ticks);
                worm.next = (ticks + play) as f64 + 40.0 + self.rand.next() * 120.0;
                if self.rand.next() < 0.3 {
                    worm.flip = !worm.flip;
                }
            }
            worm.start = ticks;
        }
        self.update_slope_pose(worm);
    }

    fn update_slope_pose(&self, worm: &mut Worm) {
        // Average three reachable steps on either side, using the same surface
        // and step limit as menu walking so craters and cliffs aren't slopes.
        let mut total = 0.0;
        let mut count = 0;
        for direction in [-1.0, 1.0] {
            let mut y = worm.y;
            for step in 1..=3 {
                let x = worm.x + direction * f64::from(step);
                let next = self.surface(x, y - 6.0) - 1.0;
                if (next - y).abs() > 4.0 || next >= self.water_y - 4.0 {
                    break;
                }
                total += (next - y) * direction;
                count += 1;
                y = next;
            }
        }
        let slope = if count == 0 {
            0.0
        } else {
            total / f64::from(count) * if worm.flip { 1.0 } else { -1.0 }
        };
        // 41e12e enters a lean above ~18 degrees and holds it until level
        // ground or a sign change; turning therefore clears the old lean.
        const THRESHOLD: f64 = 0x547a as f64 / 65536.0;
        match worm.slope_pose {
            -1 if slope >= 0.0 => worm.slope_pose = 0,
            1 if slope <= 0.0 => worm.slope_pose = 0,
            0 if slope < -THRESHOLD => worm.slope_pose = -1,
            0 if slope > THRESHOLD => worm.slope_pose = 1,
            _ => {}
        }
    }
}
