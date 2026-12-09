//! One bounded system-font selection shared by layout and native rasterization.
use crate::{FontFamily, FontId};
use ab_glyph::{Font, FontArc, GlyphId, ScaleFont};

pub(crate) mod frontend;
pub(crate) mod menu;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const MAX_FONT_BYTES: u64 = 16 * 1024 * 1024;
/// Directory entries visited across every font folder, at most.
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 4;
const MAX_FALLBACKS: usize = 32;

/// Preferred proportional faces, best first. Matching is case-insensitive.
const PROPORTIONAL: &[&str] = &[
    "dejavusans.ttf",
    "liberationsans-regular.ttf",
    "notosans-regular.ttf",
    "ubuntu-r.ttf",
    "ubuntu-regular.ttf",
    "cantarell-regular.otf",
    "inter-regular.ttf",
    "freesans.ttf",
    "nimbussans-regular.otf",
    "arial.ttf",
    "segoeui.ttf",
    "helvetica.ttf",
    "sfns.ttf",
    "sfprodisplay-regular.otf",
    "roboto-regular.ttf",
    "opensans-regular.ttf",
];

/// Preferred monospace faces, best first. Matching is case-insensitive.
const MONOSPACE: &[&str] = &[
    "dejavusansmono.ttf",
    "liberationmono-regular.ttf",
    "notosansmono-regular.ttf",
    "ubuntumono-r.ttf",
    "ubuntumono-regular.ttf",
    "jetbrainsmono-regular.ttf",
    "hack-regular.ttf",
    "freemono.ttf",
    "nimbusmonops-regular.otf",
    "consola.ttf",
    "cour.ttf",
    "courier new.ttf",
    "cascadiamono.ttf",
    "firacode-regular.ttf",
    "sfnsmono.ttf",
    "andale mono.ttf",
];

/// Preferred italic proportional faces, best first. Matching is case-insensitive.
const ITALIC: &[&str] = &[
    "dejavusans-oblique.ttf",
    "liberationsans-italic.ttf",
    "notosans-italic.ttf",
    "ubuntu-ri.ttf",
    "ubuntu-italic.ttf",
    "cantarell-oblique.otf",
    "inter-italic.ttf",
    "freesansoblique.ttf",
    "nimbussans-italic.otf",
    "ariali.ttf",
    "arial italic.ttf",
    "segoeuii.ttf",
    "roboto-italic.ttf",
    "opensans-italic.ttf",
];

/// Preferred italic monospace faces, best first. Matching is case-insensitive.
const MONO_ITALIC: &[&str] = &[
    "dejavusansmono-oblique.ttf",
    "liberationmono-italic.ttf",
    "notosansmono-italic.ttf",
    "ubuntumono-ri.ttf",
    "ubuntumono-italic.ttf",
    "jetbrainsmono-italic.ttf",
    "hack-italic.ttf",
    "freemonooblique.ttf",
    "nimbusmonops-italic.otf",
    "consolai.ttf",
    "couri.ttf",
    "courier new italic.ttf",
    "inconsolata-italic.ttf",
];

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

struct DiscoveredFonts {
    preferred: Vec<(String, PathBuf)>,
    fallback: Vec<PathBuf>,
}

fn roots() -> Vec<PathBuf> {
    roots_from(
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        std::env::var_os("WINDIR").map(PathBuf::from),
    )
}

fn roots_from(
    home: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
    windir: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = home {
        roots.push(home.join(".local/share/fonts"));
        roots.push(home.join(".fonts"));
        roots.push(home.join("Library/Fonts"));
    }
    if let Some(local) = local_app_data {
        roots.push(local.join("Microsoft/Windows/Fonts"));
    }
    if let Some(windows) = windir {
        roots.push(windows.join("Fonts"));
    }
    roots.extend(
        [
            "/usr/local/share/fonts",
            "/usr/share/fonts",
            "/Library/Fonts",
            "/System/Library/Fonts",
            "C:/Windows/Fonts",
        ]
        .map(PathBuf::from),
    );
    roots
}

fn is_wanted(name: &str) -> bool {
    PROPORTIONAL.contains(&name)
        || MONOSPACE.contains(&name)
        || ITALIC.contains(&name)
        || MONO_ITALIC.contains(&name)
}

fn is_font_file(name: &str) -> bool {
    name.ends_with(".ttf") || name.ends_with(".otf")
}

/// Bounded breadth-first walk of `roots` for preferred names and generic `.ttf`/`.otf` fallbacks.
fn search_in(roots: &[PathBuf]) -> DiscoveredFonts {
    let mut preferred: Vec<(String, PathBuf)> = Vec::new();
    let mut fallback: Vec<PathBuf> = Vec::new();
    let mut visited = 0;
    let mut queue: Vec<(PathBuf, usize)> = roots.iter().cloned().map(|root| (root, 0)).collect();
    let mut next = 0;
    while next < queue.len() && visited < MAX_ENTRIES {
        let (dir, depth) = queue[next].clone();
        next += 1;
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited >= MAX_ENTRIES {
                break;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < MAX_DEPTH {
                    queue.push((path, depth + 1));
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if is_wanted(&name) {
                if !preferred.iter().any(|(seen, _)| *seen == name) {
                    preferred.push((name, path));
                }
            } else if is_font_file(&name) && fallback.len() < MAX_FALLBACKS {
                fallback.push(path);
            }
        }
    }
    DiscoveredFonts {
        preferred,
        fallback,
    }
}

fn pick_preferred(found: &DiscoveredFonts, candidates: &[&str]) -> Option<FontArc> {
    candidates.iter().find_map(|name| {
        let path = found
            .preferred
            .iter()
            .find(|(file, _)| file == name)?
            .1
            .as_path();
        load_font(path)
    })
}

fn load_fonts() -> Option<SystemFonts> {
    let roots = roots();
    load_fonts_from(&roots)
}

fn load_fonts_from(roots: &[PathBuf]) -> Option<SystemFonts> {
    let found = search_in(roots);
    let proportional = pick_preferred(&found, PROPORTIONAL)
        .or_else(|| found.fallback.iter().find_map(|path| load_font(path)))
        .or_else(|| pick_preferred(&found, MONOSPACE))
        .or_else(|| pick_preferred(&found, ITALIC))
        .or_else(|| pick_preferred(&found, MONO_ITALIC))
        .unwrap_or_else(|| menu::bundled_body().clone());
    let monospace = pick_preferred(&found, MONOSPACE).unwrap_or_else(|| proportional.clone());
    let italic = pick_preferred(&found, ITALIC).unwrap_or_else(|| proportional.clone());
    let mono_italic = pick_preferred(&found, MONO_ITALIC).unwrap_or_else(|| monospace.clone());
    Some(SystemFonts {
        proportional,
        monospace,
        italic,
        mono_italic,
    })
}

fn load_font(path: &Path) -> Option<FontArc> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn select_path<'a>(found: &'a DiscoveredFonts, candidates: &[&str]) -> Option<&'a Path> {
        candidates.iter().find_map(|name| {
            found
                .preferred
                .iter()
                .find(|(file, _)| file == name)
                .map(|(_, path)| path.as_path())
        })
    }

    #[test]
    fn roots_include_windir_local_app_data_and_home_folders() {
        let home = PathBuf::from("/home/tester");
        let local = PathBuf::from("D:/Users/tester/AppData/Local");
        let windir = PathBuf::from("D:/Windows");
        let dirs = roots_from(
            Some(home.clone()),
            Some(local.clone()),
            Some(windir.clone()),
        );
        assert!(dirs.contains(&windir.join("Fonts")));
        assert!(dirs.contains(&local.join("Microsoft/Windows/Fonts")));
        assert!(dirs.contains(&home.join(".local/share/fonts")));
        assert!(dirs.contains(&home.join(".fonts")));
        assert!(dirs.contains(&home.join("Library/Fonts")));
        assert!(dirs.contains(&PathBuf::from("/usr/share/fonts")));
        assert!(dirs.contains(&PathBuf::from("C:/Windows/Fonts")));
    }

    #[test]
    fn search_matches_candidates_case_insensitively_and_collects_fallbacks() {
        let dir = std::env::temp_dir().join(format!(
            "opencan-font-discovery-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let nested = dir.join("truetype/custom");
        std::fs::create_dir_all(&nested).unwrap();
        let liberation = nested.join("LiberationSans-Regular.TTF");
        let dejavu = nested.join("DejaVuSans.ttf");
        let mono = nested.join("Consola.TTF");
        let fallback_otf = nested.join("UnknownDisplay.OTF");
        let ignored = nested.join("readme.txt");
        for path in [&liberation, &dejavu, &mono, &fallback_otf, &ignored] {
            std::fs::write(path, b"not-a-real-font").unwrap();
        }

        let found = search_in(std::slice::from_ref(&dir));
        assert_eq!(select_path(&found, PROPORTIONAL), Some(dejavu.as_path()));
        assert_eq!(select_path(&found, MONOSPACE), Some(mono.as_path()));
        assert!(found.fallback.contains(&fallback_otf));
        assert!(!found.fallback.contains(&ignored));

        std::fs::remove_file(&dejavu).unwrap();
        let found = search_in(std::slice::from_ref(&dir));
        assert_eq!(
            select_path(&found, PROPORTIONAL),
            Some(liberation.as_path())
        );

        std::fs::remove_file(&liberation).unwrap();
        std::fs::remove_file(&mono).unwrap();
        let found = search_in(std::slice::from_ref(&dir));
        assert_eq!(select_path(&found, PROPORTIONAL), None);
        assert_eq!(found.fallback, vec![fallback_otf]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_font_roots_fall_back_to_bundled_font() {
        let fonts = load_fonts_from(&[]).expect("bundled fallback font");
        assert_ne!(fonts.proportional.glyph_id('A').0, 0);
        assert_ne!(fonts.monospace.glyph_id('A').0, 0);
    }
}
