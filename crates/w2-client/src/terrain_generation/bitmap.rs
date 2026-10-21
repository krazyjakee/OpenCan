//! Narrow conventional mono BMP profile. Integer enlargement replicates pixels;
//! unsupported conversion/filtering requests never silently select host rules.
use super::*;
use crate::StringErr;
use w2_formats::mono_bitmap::MonoBitmap;
use w2_terrain::{HEIGHT, WIDTH};

pub(super) fn import(
    bytes: &[u8],
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<MonoImage, String> {
    let parsed = MonoBitmap::parse(bytes).string_err()?;
    if parsed.palette[..3] != [0, 0, 0] || parsed.palette[4..7] != [255, 255, 255] {
        return Err("BMP import supports the conventional black-0, white-1 monochrome palette. Reversed and colored palettes require an additional verified conversion profile.".to_owned());
    }
    let width = parsed.width as usize;
    let height = parsed.height as usize;
    if width > WIDTH
        || height > HEIGHT
        || !WIDTH.is_multiple_of(width)
        || !HEIGHT.is_multiple_of(height)
    {
        return Err("BMP import supports full-size 1920 × 696 or exact integer enlargement to that size. Fractional scaling and reduction are unavailable.".to_owned());
    }
    let scale_x = WIDTH / width;
    let scale_y = HEIGHT / height;
    let mut mono =
        MonoImage::new(WIDTH as u16, HEIGHT as u16, vec![0; WIDTH / 8 * HEIGHT]).string_err()?;
    for y in 0..HEIGHT {
        checkpoint()?;
        for x in 0..WIDTH {
            let bit = parsed
                .bit_at((x / scale_x) as u32, (y / scale_y) as u32)
                .ok_or("BMP pixel exceeds its checked rows.")?;
            mono.set(x as i32, y as i32, bit);
        }
    }
    checkpoint()?;
    Ok(mono)
}
