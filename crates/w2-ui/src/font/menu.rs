//! The two faces the modern menu asks for by role: a heavy rounded display
//! face for titles and a sturdy body face for everything else.
//!
//! No font bytes are shipped. The preferred families (Lilita One, Nunito)
//! are used when the player has them installed; otherwise a bounded search
//! of the usual OS font folders picks the heaviest common fallback.
use crate::{FontFamily, FontId};
use ab_glyph::FontArc;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const PREFIX: &str = "menu:";
const MAX_FONT_BYTES: u64 = 16 * 1024 * 1024;
/// Directory entries visited across every font folder, at most.
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 4;

/// What a piece of menu text is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MenuFont {
    /// Titles, buttons and big numbers.
    Display,
    /// Labels, values and running text.
    Body,
}

impl MenuFont {
    const fn key(self) -> &'static str {
        match self {
            Self::Display => "menu:display",
            Self::Body => "menu:body",
        }
    }

    /// File names, best first. Matching is case-insensitive.
    const fn candidates(self) -> &'static [&'static str] {
        match self {
            Self::Display => &[
                "lilitaone-regular.ttf",
                "lilitaone.ttf",
                "arlrdbd.ttf",
                "arial rounded mt bold.ttf",
                "ariblk.ttf",
                "arial black.ttf",
                "notosans-black.ttf",
                "dejavusans-bold.ttf",
                "liberationsans-bold.ttf",
                "freesansbold.ttf",
                "arialbd.ttf",
                "arial bold.ttf",
            ],
            Self::Body => &[
                "nunito-extrabold.ttf",
                "nunito-black.ttf",
                "nunito-bold.ttf",
                "nunitosans-extrabold.ttf",
                "manrope-extrabold.ttf",
                "dejavusans-bold.ttf",
                "liberationsans-bold.ttf",
                "freesansbold.ttf",
                "arialbd.ttf",
                "arial bold.ttf",
            ],
        }
    }

    /// A font id for this role at `size` points.
    pub fn id(self, size: f32) -> FontId {
        FontId {
            size,
            family: FontFamily::Name(self.key().into()),
        }
    }
}

struct Faces {
    display: Option<(String, FontArc)>,
    body: Option<(String, FontArc)>,
}

static FACES: OnceLock<Faces> = OnceLock::new();

fn faces() -> &'static Faces {
    FACES.get_or_init(|| {
        let mut wanted: Vec<&str> = MenuFont::Display.candidates().to_vec();
        wanted.extend(MenuFont::Body.candidates());
        let found = search(&wanted);
        let pick = |role: MenuFont| {
            role.candidates().iter().find_map(|name| {
                let path = found.iter().find(|(file, _)| file == name)?.1.as_path();
                Some((name.to_string(), load(path)?))
            })
        };
        Faces {
            display: pick(MenuFont::Display),
            body: pick(MenuFont::Body),
        }
    })
}

pub(crate) fn font_for(id: &FontId) -> Option<&'static FontArc> {
    let FontFamily::Name(name) = &id.family else {
        return None;
    };
    let faces = faces();
    match name.strip_prefix(PREFIX)? {
        "display" => faces.display.as_ref().or(faces.body.as_ref()),
        "body" => faces.body.as_ref().or(faces.display.as_ref()),
        _ => None,
    }
    .map(|(_, font)| font)
}

/// Whether `id` names a menu role.
pub(crate) fn is_menu(id: &FontId) -> bool {
    matches!(&id.family, FontFamily::Name(name) if name.starts_with(PREFIX))
}

/// The file chosen for each role, for diagnostics.
pub fn menu_font_files() -> (Option<String>, Option<String>) {
    let faces = faces();
    (
        faces.display.as_ref().map(|(name, _)| name.clone()),
        faces.body.as_ref().map(|(name, _)| name.clone()),
    )
}

fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".local/share/fonts"));
        roots.push(home.join(".fonts"));
        roots.push(home.join("Library/Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        roots.push(local.join("Microsoft/Windows/Fonts"));
    }
    if let Some(windows) = std::env::var_os("WINDIR").map(PathBuf::from) {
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

/// Bounded breadth-first walk of the font folders for the wanted file names.
fn search(wanted: &[&str]) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut visited = 0;
    let mut queue: Vec<(PathBuf, usize)> = roots().into_iter().map(|root| (root, 0)).collect();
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
            if wanted.contains(&name.as_str()) && !found.iter().any(|(seen, _)| *seen == name) {
                found.push((name, path));
            }
        }
    }
    found
}

fn load(path: &Path) -> Option<FontArc> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FONT_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).ok()?;
    FontArc::try_from_vec(bytes).ok()
}
