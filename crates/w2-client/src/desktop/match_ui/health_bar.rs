//!427e70 width and427d20 pixel roles, independent of paint/simulation clocks.
//!Caller supplies the actual448bb0 team/grey/black RGB roles. Flash selection
//!remains with its original predicate; this raster owns no interpolation.
use w2_ui::{self as ui, Color32, Painter, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pixel {
    Transparent,
    Background,
    Border,
    Fill,
}

struct Bar {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
}

impl Bar {
    fn prepare(fraction: i32) -> Result<Self, &'static str> {
        let width = (fraction.wrapping_mul(100) >> 16).wrapping_add(4);
        //The caller's ordinary interpolator supplies0..1. Do not substitute a
        //clamped health fraction for an unsupported or corrupted producer.
        if !(4..=104).contains(&width) {
            return Err("Original displayed health fraction is outside the supported bar extent.");
        }
        let width = width as usize;
        let height = 17;
        let mut bar = Self {
            width,
            height,
            pixels: vec![Pixel::Background; width * height],
        };
        for x in 1..width {
            bar.put(x, 0, Pixel::Border);
            bar.put(x, height - 1, Pixel::Border);
        }
        for y in 1..height {
            bar.put(0, y, Pixel::Border);
            bar.put(width - 1, y, Pixel::Border);
        }
        for (x, y) in [
            (1, 1),
            (width - 2, 1),
            (1, height - 2),
            (width - 2, height - 2),
        ] {
            bar.put(x, y, Pixel::Border);
        }
        for y in 2..height - 2 {
            for x in 2..width - 2 {
                bar.put(x, y, Pixel::Fill);
            }
        }
        for (x, y) in [
            (2, 2),
            (width - 3, 2),
            (2, height - 3),
            (width - 3, height - 3),
        ] {
            bar.put(x, y, Pixel::Background);
        }
        for (x, y) in [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ] {
            bar.put(x, y, Pixel::Transparent);
        }
        Ok(bar)
    }

    fn put(&mut self, x: usize, y: usize, pixel: Pixel) {
        self.pixels[y * self.width + x] = pixel;
    }
}

///Compose the actual stepped source raster. Palette binding remains explicit;
///there is no rounded rectangle or a second health interpolator.
pub(super) fn paint(
    painter: &Painter,
    anchor: ui::Pos2,
    scale: f32,
    fraction: i32,
    fill: Color32,
    border: Color32,
    background: Color32,
) -> Result<Rect, &'static str> {
    let bar = Bar::prepare(fraction)?;
    let bounds = Rect::from_min_size(
        anchor,
        ui::vec2(bar.width as f32, bar.height as f32) * scale,
    );
    //Merge equal row runs so a full bar needs bounded simple rectangles and
    //never a mutable texture/cache keyed to changing health or rendering rate.
    for y in 0..bar.height {
        let row = &bar.pixels[y * bar.width..(y + 1) * bar.width];
        let mut x = 0;
        while x < bar.width {
            let pixel = row[x];
            let start = x;
            x += 1;
            while x < bar.width && row[x] == pixel {
                x += 1;
            }
            let colour = match pixel {
                Pixel::Transparent => continue,
                Pixel::Background => background,
                Pixel::Border => border,
                Pixel::Fill => fill,
            };
            painter.rect_filled(
                Rect::from_min_size(
                    anchor + ui::vec2(start as f32, y as f32) * scale,
                    ui::vec2((x - start) as f32, 1.0) * scale,
                ),
                0.0,
                colour,
            );
        }
    }
    Ok(bounds)
}
