//! One bounded system-font selection shared by layout and native rasterization.
use crate::{FontFamily, FontId};
use ab_glyph::{Font, FontArc, GlyphId, ScaleFont};

pub(crate) mod frontend;
pub(crate) mod menu;
use std::{fs::File, io::Read, sync::OnceLock};

struct SystemFonts {
    proportional: FontArc,
    monospace: FontArc,
    italic: FontArc,
    mono_italic: FontArc,
}
static FONTS: OnceLock<Option<SystemFonts>> = OnceLock::new();

pub(crate) fn font_for(id: &FontId, italic: bool) -> Option<&'static FontArc> {
    if menu::is_menu(id) {
        return menu::font_for(id);
    }
    if matches!(&id.family, FontFamily::Name(_)) {
        return frontend::font_for(id);
    }
    let fonts = FONTS.get_or_init(load_fonts).as_ref()?;
    Some(match (matches!(id.family, FontFamily::Monospace), italic) {
        (false, false) => &fonts.proportional,
        (true, false) => &fonts.monospace,
        (false, true) => &fonts.italic,
        (true, true) => &fonts.mono_italic,
    })
}

pub(crate) fn bitmap_for(id: &FontId, italic: bool) -> Option<frontend::bitmap::Selection> {
    frontend::bitmap::for_id(id, italic)
}

fn load_fonts() -> Option<SystemFonts> {
    let proportional = load_first(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "C:/Windows/Fonts/arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial.ttf",
    ])?;
    let monospace = load_first(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationMono-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "C:/Windows/Fonts/consola.ttf",
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
    ])
    .unwrap_or_else(|| proportional.clone());
    let italic = load_first(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Italic.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
        "C:/Windows/Fonts/ariali.ttf",
        "/System/Library/Fonts/Supplemental/Arial Italic.ttf",
    ])
    .unwrap_or_else(|| proportional.clone());
    let mono_italic = load_first(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationMono-Italic.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Italic.ttf",
        "C:/Windows/Fonts/consolai.ttf",
        "/System/Library/Fonts/Supplemental/Courier New Italic.ttf",
    ])
    .unwrap_or_else(|| monospace.clone());
    Some(SystemFonts {
        proportional,
        monospace,
        italic,
        mono_italic,
    })
}

fn load_first(paths: &[&str]) -> Option<FontArc> {
    const MAX_FONT_BYTES: u64 = 16 * 1024 * 1024;
    paths.iter().find_map(|path| {
        let file = File::open(path).ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > MAX_FONT_BYTES {
            return None;
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_FONT_BYTES {
            return None;
        }
        FontArc::try_from_vec(bytes).ok()
    })
}

/// Shared font-local mapping keeps layout, rasterization and copy identity aligned.
pub(crate) fn glyph_for(id: &FontId, font: &FontArc, character: char) -> GlyphId {
    frontend::glyph_for(id, font, character)
}

/// One provider metric governs wrapped rows, empty paragraphs, selection and raster cells.
pub(crate) fn line_height(id: &FontId, italic: bool) -> f32 {
    if let Some(bitmap) = bitmap_for(id, italic) {
        return bitmap.height();
    }
    font_for(id, italic).map_or(id.size * 1.25, |font| {
        let scaled = font.as_scaled(id.size);
        (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(1.0)
    })
}
