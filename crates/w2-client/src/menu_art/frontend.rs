//! Frontend bitmaps from `frontend.exe` and the recipes run over them.

use super::recipes::{self, MAGENTA_KEY, PURPLE_KEY, Rgba};
use crate::frontend_menu::pe::BitmapResources;
use std::collections::BTreeMap;

/// Mascot icons on parchment, cut out as stickers. Pairs are the frontend's
/// normal and highlighted states.
pub const STICKERS: [u16; 30] = [
    211, 218, 212, 219, 216, 217, 262, 264, 265, 266, 270, 271, 272, 273, 334, 335, 242, 440, 442,
    438, 439, 446, 443, 444, 445, 447, 448, 449, 451, 452,
];

/// Pages and cards used as they are.
pub const RAW: [u16; 19] = [
    249, 227, 231, 233, 234, 235, 236, 237, 238, 239, 256, 257, 258, 394, 395, 275, 278, 323, 324,
];

/// Languages tried in order before any language the executable has.
const LANGUAGES: [u16; 2] = [2057, 1033];

/// Every derived and raw frontend image, by recipe name: `paper`, `logo`,
/// `wormStrip`, `s<id>`, `s262grey`, `strip340`, `strip341`, `strip244` and
/// `<id>` for raw bitmaps. A recipe whose source is missing or malformed is
/// simply absent; the menu draws plain panels in its place.
#[derive(Default)]
pub struct FrontendArt {
    pub images: BTreeMap<String, Rgba>,
}

impl FrontendArt {
    pub fn get(&self, name: &str) -> Option<&Rgba> {
        self.images.get(name)
    }
}

/// Decode and derive everything from `frontend.exe` bytes.
pub fn derive(exe: &[u8]) -> Result<FrontendArt, String> {
    let resources = BitmapResources::parse(exe)?;
    let mut cache: BTreeMap<u16, Option<Rgba>> = BTreeMap::new();
    let mut bitmap = |id: u16| -> Option<Rgba> {
        cache
            .entry(id)
            .or_insert_with(|| {
                let dib = LANGUAGES
                    .iter()
                    .find_map(|&language| resources.resource(2, id, Some(language)).ok().flatten())
                    .or_else(|| resources.resource(2, id, None).ok().flatten())?;
                decode_dib(dib)
            })
            .clone()
    };
    let mut images = BTreeMap::new();
    let mut put = |name: String, image: Option<Rgba>| {
        if let Some(image) = image {
            images.insert(name, image);
        }
    };
    let parchment = bitmap(249);
    put("paper".into(), parchment.as_ref().and_then(recipes::paper));
    put(
        "logo".into(),
        bitmap(333)
            .zip(parchment.clone())
            .map(|(page, parchment)| recipes::logo(&page, &parchment)),
    );
    put(
        "wormStrip".into(),
        bitmap(230).and_then(|strip| recipes::worm_strip(&strip)),
    );
    for id in STICKERS {
        let sticker = bitmap(id).map(|image| recipes::sticker(&image));
        if id == 262 {
            put("s262grey".into(), sticker.as_ref().map(Rgba::greyscale));
        }
        put(format!("s{id}"), sticker);
    }
    for id in [340, 341] {
        put(
            format!("strip{id}"),
            bitmap(id).map(|image| image.key_colour(PURPLE_KEY)),
        );
    }
    put(
        "strip244".into(),
        bitmap(244).map(|image| image.key_colour(MAGENTA_KEY)),
    );
    for id in RAW {
        put(id.to_string(), bitmap(id));
    }
    Ok(FrontendArt { images })
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// An uncompressed (BI_RGB) DIB of 1, 4, 8, 24 or 32 bits per pixel, opaque.
pub fn decode_dib(dib: &[u8]) -> Option<Rgba> {
    let header = u32_at(dib, 0)? as usize;
    if !(40..=124).contains(&header) {
        return None;
    }
    let width = u32_at(dib, 4)? as i32;
    let raw_height = u32_at(dib, 8)? as i32;
    let bpp = usize::from(u16_at(dib, 14)?);
    if u32_at(dib, 16)? != 0 || width <= 0 || width > 4096 || raw_height == 0 {
        return None;
    }
    let (width, height) = (width as usize, raw_height.unsigned_abs() as usize);
    if height > 4096 {
        return None;
    }
    let colours = match bpp {
        1 | 4 | 8 => match u32_at(dib, 32)? as usize {
            0 => 1 << bpp,
            count if count <= 1 << bpp => count,
            _ => return None,
        },
        24 | 32 => 0,
        _ => return None,
    };
    let palette = dib.get(header..header + colours * 4)?;
    let stride = (width * bpp).div_ceil(32) * 4;
    let rows = dib.get(header + colours * 4..)?;
    if rows.len() < stride * height {
        return None;
    }
    let top_down = raw_height < 0;
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = if top_down { y } else { height - 1 - y };
        let line = &rows[row * stride..(row + 1) * stride];
        for x in 0..width {
            let bgr = match bpp {
                24 | 32 => {
                    let at = x * bpp / 8;
                    [line[at], line[at + 1], line[at + 2]]
                }
                _ => {
                    let bit = x * bpp;
                    let byte = line[bit / 8];
                    let shift = 8 - bpp - bit % 8;
                    let index = usize::from((byte >> shift) & ((1u16 << bpp) - 1) as u8);
                    let quad = palette.get(index * 4..index * 4 + 3)?;
                    [quad[0], quad[1], quad[2]]
                }
            };
            pixels.extend_from_slice(&[bgr[2], bgr[1], bgr[0], 255]);
        }
    }
    Rgba::new(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_bottom_up_eight_bit() {
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 2;
        dib[8] = 2;
        dib[12] = 1;
        dib[14] = 8;
        dib[32] = 2;
        dib.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]); // red, blue
        dib.extend_from_slice(&[1, 0, 0, 0, 0, 1, 0, 0]); // bottom row, top row
        let image = decode_dib(&dib).unwrap();
        assert_eq!(&image.pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(&image.pixels[4..8], &[0, 0, 255, 255]);
        assert_eq!(&image.pixels[8..12], &[0, 0, 255, 255]);
    }
}

/// `W2_MENU_ART_ROOT=/path/to/worms2 W2_MENU_ART_OUT=/tmp/x cargo test -p
/// w2-client derive_from_installation -- --ignored` writes every derived image
/// as raw RGBA (`<name>.rgba` plus `<name>.size`) for local inspection.
#[cfg(test)]
#[test]
#[ignore = "needs a local Worms 2 installation"]
fn derive_from_installation() {
    let root = std::path::PathBuf::from(std::env::var_os("W2_MENU_ART_ROOT").expect("root"));
    let out = std::path::PathBuf::from(std::env::var_os("W2_MENU_ART_OUT").expect("out"));
    let exe = std::fs::read(root.join("frontend.exe")).expect("frontend.exe");
    let started = std::time::Instant::now();
    let art = derive(&exe).expect("derive");
    eprintln!("{} images in {:?}", art.images.len(), started.elapsed());
    std::fs::create_dir_all(&out).unwrap();
    for (name, image) in &art.images {
        std::fs::write(out.join(format!("{name}.rgba")), &image.pixels).unwrap();
        std::fs::write(
            out.join(format!("{name}.size")),
            format!("{} {}", image.width, image.height),
        )
        .unwrap();
    }
}
