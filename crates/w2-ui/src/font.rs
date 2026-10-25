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

/// The advance of whitespace `font` has no glyph for, such as the thin and
/// hair spaces the menu letter-spaces with: Windows' Arial Rounded MT Bold and
/// Arial Black map neither, and their missing-glyph box showed between the
/// logo's letters (#69). Such a space takes its typographic width and draws
/// nothing; `None` when the face maps the character or it is not a space.
pub(crate) fn unmapped_space(id: &FontId, font: &FontArc, character: char) -> Option<f32> {
    if character.is_control() || !character.is_whitespace() || glyph_for(id, font, character).0 != 0
    {
        return None;
    }
    let scaled = font.as_scaled(id.size);
    let em = font.units_per_em().unwrap_or(font.height_unscaled()) * scaled.h_scale_factor();
    let space = || scaled.h_advance(glyph_for(id, font, ' '));
    Some(match character {
        '\u{2000}' | '\u{2002}' => em / 2.0,
        '\u{2001}' | '\u{2003}' | '\u{3000}' => em,
        '\u{2004}' => em / 3.0,
        '\u{2005}' => em / 4.0,
        '\u{2006}' => em / 6.0,
        '\u{2009}' | '\u{202f}' => em / 5.0,
        '\u{200a}' => em / 10.0,
        '\u{205f}' => em * 4.0 / 18.0,
        _ => space(),
    })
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
