//! Pixel operations and recipes behind the modern menu's cut-outs.
//!
//! Every recipe is a pure function of original frontend bitmaps; the steps
//! and thresholds follow `docs/MENU_ART_RECIPES.md`. Nothing derived here is
//! written back to the game folder or shipped.

/// An RGBA image, 8 bits per channel, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// One bit per pixel: `true` keeps the pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub keep: Vec<bool>,
}

impl Rgba {
    pub fn new(width: usize, height: usize, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == width * height * 4).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// The `width`×`height` window at (`x`, `y`); `None` when it leaves the image.
    pub fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Option<Self> {
        if x + width > self.width || y + height > self.height {
            return None;
        }
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in y..y + height {
            let from = (row * self.width + x) * 4;
            pixels.extend_from_slice(&self.pixels[from..from + width * 4]);
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// Clear every pixel that exactly matches `key`.
    pub fn key_colour(&self, key: [u8; 3]) -> Self {
        let mut out = self.clone();
        for pixel in out.pixels.as_chunks_mut::<4>().0 {
            if pixel[..3] == key {
                pixel[3] = 0;
            }
        }
        out
    }

    /// Luma grey, `0.2126·R + 0.7152·G + 0.0722·B`, alpha unchanged.
    pub fn greyscale(&self) -> Self {
        let mut out = self.clone();
        for pixel in out.pixels.as_chunks_mut::<4>().0 {
            let luma = luma(pixel[0], pixel[1], pixel[2]).round().clamp(0.0, 255.0) as u8;
            pixel[..3].fill(luma);
        }
        out
    }

    /// Lower alpha to the mask; with `feather`, to 255 × the mask's mean over
    /// the 3×3 window (clipped at the edge). Never raises the source alpha.
    pub fn apply_mask(&self, mask: &Mask, feather: bool) -> Self {
        let mut out = self.clone();
        for y in 0..self.height {
            for x in 0..self.width {
                let alpha = if feather {
                    let (mut sum, mut count) = (0u32, 0u32);
                    for ny in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                        for nx in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                            sum += u32::from(mask.keep[ny * self.width + nx]);
                            count += 1;
                        }
                    }
                    ((sum as f32 / count as f32) * 255.0).round() as u8
                } else if mask.keep[y * self.width + x] {
                    255
                } else {
                    0
                };
                let at = (y * self.width + x) * 4 + 3;
                out.pixels[at] = out.pixels[at].min(alpha);
            }
        }
        out
    }

    /// Crop to the bounding box of pixels with alpha above zero.
    pub fn trim(&self) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (self.width, self.height, 0, 0);
        let mut any = false;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixels[(y * self.width + x) * 4 + 3] > 0 {
                    any = true;
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if !any {
            return self.clone();
        }
        self.crop(x0, y0, x1 - x0 + 1, y1 - y0 + 1)
            .expect("bounding box inside the image")
    }
}

fn luma(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
}

impl Mask {
    /// Clear where the pixel is warm, bright parchment yellow:
    /// `G − B > 26 and G > 97 and R > 128`.
    pub fn parchment(image: &Rgba) -> Self {
        let keep = image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
                !(g - b > 26 && g > 97 && r > 128)
            })
            .collect();
        Self {
            width: image.width,
            height: image.height,
            keep,
        }
    }

    /// Keep pixels whose largest per-channel difference from `base` exceeds
    /// `threshold`, unless they are only an even darkening of the base: three
    /// channel ratios within `shadow_spread` whose mean lies in
    /// [`darkest`, 1). Pixels outside `base` are kept.
    pub fn difference(
        image: &Rgba,
        base: &Rgba,
        threshold: u8,
        shadow_spread: f32,
        darkest: f32,
    ) -> Self {
        let mut keep = vec![false; image.width * image.height];
        for y in 0..image.height {
            for x in 0..image.width {
                let p = y * image.width + x;
                if x >= base.width || y >= base.height {
                    keep[p] = true;
                    continue;
                }
                let (a, b) = (image.at(x, y), base.at(x, y));
                let mut diff = 0u8;
                let (mut lo, mut hi, mut sum) = (f32::INFINITY, f32::NEG_INFINITY, 0.0);
                for c in 0..3 {
                    diff = diff.max(a[c].abs_diff(b[c]));
                    let ratio = f32::from(a[c]) / f32::from(b[c].max(1));
                    lo = lo.min(ratio);
                    hi = hi.max(ratio);
                    sum += ratio;
                }
                let mean = sum / 3.0;
                let shadow = hi - lo < shadow_spread && mean >= darkest && mean < 1.0;
                keep[p] = diff > threshold && !shadow;
            }
        }
        Self {
            width: image.width,
            height: image.height,
            keep,
        }
    }

    fn morph(&self, radius: i32, grow: bool) -> Self {
        let disk: Vec<(i32, i32)> = (-radius..=radius)
            .flat_map(|dy| (-radius..=radius).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| dx * dx + dy * dy <= radius * radius)
            .collect();
        let (w, h) = (self.width as i32, self.height as i32);
        let mut keep = vec![false; self.keep.len()];
        for y in 0..h {
            for x in 0..w {
                let mut hit = !grow;
                for (dx, dy) in &disk {
                    let (nx, ny) = (x + dx, y + dy);
                    let value =
                        nx >= 0 && ny >= 0 && nx < w && ny < h && self.keep[(ny * w + nx) as usize];
                    if value == grow {
                        hit = grow;
                        break;
                    }
                }
                keep[(y * w + x) as usize] = hit;
            }
        }
        Self {
            width: self.width,
            height: self.height,
            keep,
        }
    }

    /// Keep a pixel if any pixel under the disk is kept.
    pub fn dilate(&self, radius: i32) -> Self {
        self.morph(radius, true)
    }

    /// Keep a pixel only if every pixel under the disk is kept; pixels
    /// outside the image count as cleared.
    pub fn erode(&self, radius: i32) -> Self {
        self.morph(radius, false)
    }

    pub fn open(&self, radius: i32) -> Self {
        self.erode(radius).dilate(radius)
    }

    pub fn close(&self, radius: i32) -> Self {
        self.dilate(radius).erode(radius)
    }

    /// Flip every 8-connected region of equal value smaller than `min_area`.
    pub fn drop_small_regions(&self, min_area: usize) -> Self {
        let (w, h) = (self.width, self.height);
        let mut keep = self.keep.clone();
        let mut seen = vec![false; keep.len()];
        let mut stack = Vec::new();
        let mut region = Vec::new();
        for start in 0..keep.len() {
            if seen[start] {
                continue;
            }
            let value = keep[start];
            region.clear();
            stack.push(start);
            seen[start] = true;
            while let Some(p) = stack.pop() {
                region.push(p);
                let (x, y) = (p % w, p / w);
                for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        let q = ny * w + nx;
                        if !seen[q] && keep[q] == value {
                            seen[q] = true;
                            stack.push(q);
                        }
                    }
                }
            }
            if region.len() < min_area {
                for &p in &region {
                    keep[p] = !value;
                }
            }
        }
        Self {
            width: w,
            height: h,
            keep,
        }
    }
}

/// `paper`: bitmap 249 without its shaded left, right and bottom edges.
pub fn paper(page: &Rgba) -> Option<Rgba> {
    page.crop(
        6,
        0,
        page.width.checked_sub(12)?,
        page.height.checked_sub(6)?,
    )
}

/// `logo`: the WORMS:2 flag, from title page 333 against plain page 249.
pub fn logo(page: &Rgba, parchment: &Rgba) -> Rgba {
    let mask = Mask::difference(page, parchment, 24, 0.15, 0.45)
        .close(2)
        .drop_small_regions(800)
        .erode(1);
    page.apply_mask(&mask, true).trim()
}

/// `s<id>`: a red mascot icon cut out of its parchment backdrop.
pub fn sticker(image: &Rgba) -> Rgba {
    let mask = Mask::parchment(image)
        .open(1)
        .close(1)
        .drop_small_regions(60);
    image.apply_mask(&mask, true).trim()
}

/// `wormStrip`: bitmap 230 without its 6-pixel red frame, as a sticker.
pub fn worm_strip(strip: &Rgba) -> Option<Rgba> {
    let inner = strip.crop(
        6,
        6,
        strip.width.checked_sub(12)?,
        strip.height.checked_sub(12)?,
    )?;
    Some(sticker(&inner))
}

pub const PURPLE_KEY: [u8; 3] = [128, 0, 128];
pub const MAGENTA_KEY: [u8; 3] = [255, 0, 255];

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, fill: [u8; 4]) -> Rgba {
        Rgba::new(width, height, fill.repeat(width * height)).unwrap()
    }

    #[test]
    fn sticker_removes_parchment_and_trims() {
        let mut page = image(20, 20, [240, 220, 120, 255]);
        for y in 5..13 {
            for x in 5..15 {
                let i = (y * 20 + x) * 4;
                page.pixels[i..i + 4].copy_from_slice(&[200, 20, 30, 255]);
            }
        }
        let cut = sticker(&page);
        // The feather leaves a one-pixel soft fringe around the 10×8 icon.
        assert_eq!((cut.width, cut.height), (12, 10));
        assert_eq!(cut.pixels[(5 * 12 + 6) * 4 + 3], 255);
        assert!(cut.pixels[3] < 255);
    }

    #[test]
    fn drop_small_regions_fills_holes_and_removes_specks() {
        let mut mask = Mask {
            width: 10,
            height: 10,
            keep: vec![false; 100],
        };
        mask.keep[0] = true;
        for y in 3..8 {
            for x in 3..8 {
                mask.keep[y * 10 + x] = true;
            }
        }
        mask.keep[55] = false;
        let out = mask.drop_small_regions(4);
        assert!(!out.keep[0]);
        assert!(out.keep[55]);
        assert!(out.keep[33]);
    }

    #[test]
    fn difference_ignores_even_shadow_but_keeps_outline() {
        let base = image(3, 1, [200, 180, 100, 255]);
        let mut page = base.clone();
        page.pixels[..4].copy_from_slice(&[140, 126, 70, 255]); // ×0.7 shadow
        page.pixels[4..8].copy_from_slice(&[20, 18, 10, 255]); // ×0.1 outline
        page.pixels[8..12].copy_from_slice(&[255, 255, 255, 255]); // white cloth
        let mask = Mask::difference(&page, &base, 24, 0.15, 0.45);
        assert_eq!(mask.keep, vec![false, true, true]);
    }

    #[test]
    fn key_colour_and_grey() {
        let mut strip = image(2, 1, [128, 0, 128, 255]);
        strip.pixels[4..8].copy_from_slice(&[10, 200, 30, 255]);
        let keyed = strip.key_colour(PURPLE_KEY);
        assert_eq!(keyed.pixels[3], 0);
        assert_eq!(keyed.pixels[7], 255);
        let grey = keyed.greyscale();
        assert_eq!(grey.pixels[4], grey.pixels[5]);
    }
}
