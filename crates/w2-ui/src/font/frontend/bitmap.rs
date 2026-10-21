//! The selected external MS Sans Serif 8pt and System 10pt (96 DPI) bitmap
//! profiles. No font bytes are distributed. Production reads finite OS font
//! locations; private resource tests may supply their own bounded FON bytes.
use super::{FontFamily, FontId, FrontendFontResolution};
use std::{
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_FACES: usize = 16;
const PREFIX: &str = "w2-frontend-bitmap/";
const FIRST: u8 = 32;
const LAST: u8 = 255;
const HEIGHT: usize = 13;
const ASCENT: usize = 11;
const GLYPHS: usize = (LAST - FIRST) as usize + 1;

/// One selected FNT v3 proportional, monochrome ANSI face at 96 DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Profile {
    face: &'static [u8],
    file: &'static str,
    points: u16,
    ascent: usize,
    internal_leading: u16,
    weight: u16,
    height: usize,
    average_width: u16,
    max_width: usize,
}

/// The dialog face: MS Sans Serif 8pt (`sserife.fon`).
const SANS: Profile = Profile {
    face: b"MS Sans Serif\0",
    file: "sserife.fon",
    points: 8,
    ascent: ASCENT,
    internal_leading: 2,
    weight: 400,
    height: HEIGHT,
    average_width: 5,
    max_width: 11,
};

/// The Windows System raster face (`vgasys.fon`): a 16 px cell at weight 700.
/// It is natively bold, so no synthetic emboldening is applied.
const SYSTEM: Profile = Profile {
    face: b"System\0",
    file: "vgasys.fon",
    points: 10,
    ascent: 13,
    internal_leading: 3,
    weight: 700,
    height: 16,
    average_width: 7,
    max_width: 15,
};

#[derive(Clone)]
struct Glyph {
    width: usize,
    /// One source pixel per byte, unpacked from the FNT column-major strips.
    pixels: Vec<u8>,
}

struct Face {
    source: Vec<u8>,
    glyphs: Vec<Glyph>,
    default: usize,
    height: usize,
    ascent: usize,
}

static REGISTRY: Mutex<Vec<Arc<Face>>> = Mutex::new(Vec::new());
static INSTALLED: OnceLock<Option<usize>> = OnceLock::new();
static INSTALLED_SYSTEM: OnceLock<Option<usize>> = OnceLock::new();

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn usize_at(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(bytes, at)?).ok()
}

fn parse_fnt(bytes: &[u8], profile: Profile) -> Option<(Vec<Glyph>, usize)> {
    if bytes.len() < 148 || u16_at(bytes, 0)? != 0x300 {
        return None;
    }
    let size = usize_at(bytes, 2)?;
    let bytes = bytes.get(..size)?;
    // Selected FNT v3 proportional, monochrome ANSI profile only.
    let height = profile.height;
    if u16_at(bytes, 66)? != 0
        || u16_at(bytes, 68)? != profile.points
        || u16_at(bytes, 70)? != 96
        || u16_at(bytes, 72)? != 96
        || usize::from(u16_at(bytes, 74)?) != profile.ascent
        || u16_at(bytes, 76)? != profile.internal_leading
        || u16_at(bytes, 78)? != 0
        || bytes.get(80..83)? != b"\0\0\0"
        || u16_at(bytes, 83)? != profile.weight
        || *bytes.get(85)? != 0
        || u16_at(bytes, 86)? != 0
        || usize::from(u16_at(bytes, 88)?) != height
        || *bytes.get(90)? != 0x21
        || u16_at(bytes, 91)? != profile.average_width
        || usize::from(u16_at(bytes, 93)?) != profile.max_width
        || *bytes.get(95)? != FIRST
        || *bytes.get(96)? != LAST
        || u32_at(bytes, 118)? != 0x12
    {
        return None;
    }
    let face = usize_at(bytes, 105)?;
    if bytes.get(face..face.checked_add(profile.face.len())?)? != profile.face {
        return None;
    }
    let table_end = 148 + (GLYPHS + 1) * 6;
    let bits = usize_at(bytes, 113)?;
    if bits < table_end || bits > bytes.len() {
        return None;
    }
    let default = usize::from(*bytes.get(97)?);
    if default >= GLYPHS || usize::from(*bytes.get(98)?) >= GLYPHS {
        return None;
    }
    let mut glyphs = Vec::with_capacity(GLYPHS);
    for index in 0..GLYPHS {
        let entry = 148 + index * 6;
        let width = usize::from(u16_at(bytes, entry)?);
        let offset = usize_at(bytes, entry + 2)?;
        if width == 0 || width > profile.max_width || offset < bits {
            return None;
        }
        let length = width.div_ceil(8).checked_mul(height)?;
        let strips = bytes.get(offset..offset.checked_add(length)?)?;
        let mut pixels = vec![0; width * height];
        for y in 0..height {
            for x in 0..width {
                pixels[y * width + x] =
                    u8::from(strips[(x / 8) * height + y] & (0x80 >> (x % 8)) != 0);
            }
        }
        glyphs.push(Glyph { width, pixels });
    }
    Some((glyphs, default))
}

fn parse(bytes: &[u8], profile: Profile) -> Option<Face> {
    if bytes.len() > MAX_FILE_BYTES || bytes.get(..2)? != b"MZ" {
        return None;
    }
    let ne = usize_at(bytes, 0x3c)?;
    if bytes.get(ne..ne.checked_add(2)?)? != b"NE" {
        return None;
    }
    let table = ne.checked_add(usize::from(u16_at(bytes, ne.checked_add(0x24)?)?))?;
    let shift = u32::from(u16_at(bytes, table)?);
    if shift > 16 {
        return None;
    }
    let mut at = table.checked_add(2)?;
    let mut resources = 0_usize;
    let mut selected = None;
    for _ in 0..64 {
        let kind = u16_at(bytes, at)?;
        if kind == 0 {
            return selected.map(|(glyphs, default)| Face {
                source: bytes.to_vec(),
                glyphs,
                default,
                height: profile.height,
                ascent: profile.ascent,
            });
        }
        let count = usize::from(u16_at(bytes, at.checked_add(2)?)?);
        bytes.get(at..at.checked_add(8)?)?;
        resources = resources.checked_add(count)?;
        if resources > 256 {
            return None;
        }
        at = at.checked_add(8)?;
        for _ in 0..count {
            bytes.get(at..at.checked_add(12)?)?;
            let offset = usize::from(u16_at(bytes, at)?).checked_shl(shift)?;
            let length = usize::from(u16_at(bytes, at.checked_add(2)?)?).checked_shl(shift)?;
            let resource = bytes.get(offset..offset.checked_add(length)?)?;
            if kind == 0x8008
                && let Some(face) = parse_fnt(resource, profile)
            {
                if selected.is_some() {
                    return None;
                }
                selected = Some(face);
            }
            at = at.checked_add(12)?;
        }
    }
    None
}

fn register(bytes: &[u8], profile: Profile) -> Option<usize> {
    let face = parse(bytes, profile)?;
    let mut registry = REGISTRY.lock().ok()?;
    if let Some(index) = registry.iter().position(|old| old.source == bytes) {
        return Some(index);
    }
    if registry.len() >= MAX_FACES {
        return None;
    }
    let index = registry.len();
    registry.push(Arc::new(face));
    Some(index)
}

fn known_paths(file: &str) -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let windows = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:/Windows"));
        vec![windows.join("Fonts").join(file)]
    }
    #[cfg(target_os = "linux")]
    {
        linux_paths(
            std::env::var_os("HOME").map(PathBuf::from),
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
            file,
        )
    }
    #[cfg(target_os = "macos")]
    {
        ["/Library/Fonts", "/System/Library/Fonts/Supplemental"]
            .into_iter()
            .map(|directory| PathBuf::from(directory).join(file))
            .collect()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    Vec::new()
}

/// The user's own font directories (XDG data home, else ~/.local/share, then
/// the legacy ~/.fonts) precede the system ones, in fontconfig's order.
/// Relative environment values are ignored rather than resolved.
#[cfg(any(target_os = "linux", test))]
fn linux_paths(home: Option<PathBuf>, data_home: Option<PathBuf>, file: &str) -> Vec<PathBuf> {
    let home = home.filter(|path| path.is_absolute());
    let data_home = data_home
        .filter(|path| path.is_absolute())
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    data_home
        .map(|data| data.join("fonts"))
        .into_iter()
        .chain(home.map(|home| home.join(".fonts")))
        .chain(
            [
                "/usr/local/share/fonts",
                "/usr/share/fonts",
                "/usr/share/fonts/bitmap",
                "/usr/share/fonts/X11/misc",
            ]
            .into_iter()
            .map(PathBuf::from),
        )
        .map(|directory| directory.join(file))
        .collect()
}

fn read_font(path: &std::path::Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_FILE_BYTES).then_some(bytes)
}

fn resolution(index: usize, bold: bool, profile: Profile) -> FrontendFontResolution {
    let family = &profile.face[..profile.face.len() - 1];
    FrontendFontResolution {
        font_id: FontId {
            size: profile.height as f32,
            family: FontFamily::Name(format!("{PREFIX}{index}/{}", u8::from(bold)).into()),
        },
        italics: false,
        diagnostic: None,
        provider_family: String::from_utf8_lossy(family).into_owned(),
    }
}

fn installed(cell: &OnceLock<Option<usize>>, profile: Profile) -> Option<usize> {
    *cell.get_or_init(|| {
        known_paths(profile.file)
            .iter()
            .find_map(|path| register(&read_font(path)?, profile))
    })
}

pub(super) fn resolve(bold: bool) -> Option<FrontendFontResolution> {
    Some(resolution(installed(&INSTALLED, SANS)?, bold, SANS))
}

pub(super) fn supports_request(request: super::FontRequest<'_>) -> bool {
    request.half_points == 16 && request.charset == 0 && !request.italic
}

/// The installed System raster face, natively weight 700.
pub(super) fn resolve_system() -> Option<FrontendFontResolution> {
    Some(resolution(
        installed(&INSTALLED_SYSTEM, SYSTEM)?,
        false,
        SYSTEM,
    ))
}

/// Only the observed System 10pt (16 px cell) weight-700 ANSI request.
pub(super) fn supports_system_request(request: super::FontRequest<'_>) -> bool {
    request.half_points == 20 && request.bold && request.charset == 0 && !request.italic
}

#[derive(Clone)]
pub(crate) struct Selection {
    face: Arc<Face>,
    bold: bool,
    scale: f32,
}

pub(crate) fn for_id(id: &FontId, italic: bool) -> Option<Selection> {
    if italic || !id.size.is_finite() || !(1.0..=512.0).contains(&id.size) {
        return None;
    }
    let FontFamily::Name(name) = &id.family else {
        return None;
    };
    let mut pieces = name.strip_prefix(PREFIX)?.split('/');
    let index = pieces.next()?.parse::<usize>().ok()?;
    let bold = match pieces.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    if pieces.next().is_some() {
        return None;
    }
    let face = REGISTRY.lock().ok()?.get(index)?.clone();
    let scale = id.size / face.height as f32;
    Some(Selection { face, bold, scale })
}

fn ansi_byte(character: char) -> Option<u8> {
    match u32::from(character) {
        0x20..=0x7f | 0xa0..=0xff => Some(character as u8),
        _ => [
            0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160,
            0x2039, 0x0152, 0, 0x017d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013,
            0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178,
        ]
        .iter()
        .position(|code| *code != 0 && *code == u32::from(character))
        .map(|index| 0x80 + index as u8),
    }
}

impl Selection {
    fn glyph(&self, character: char) -> &Glyph {
        let index =
            ansi_byte(character).map_or(self.face.default, |byte| usize::from(byte - FIRST));
        &self.face.glyphs[index]
    }
    pub(crate) fn supports(&self, character: char) -> bool {
        ansi_byte(character).is_some()
    }
    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }
    pub(crate) fn ascent(&self) -> f32 {
        self.face.ascent as f32 * self.scale
    }
    pub(crate) fn height(&self) -> f32 {
        self.face.height as f32 * self.scale
    }
    pub(crate) fn source_size(&self, character: char) -> [usize; 2] {
        [
            self.glyph(character).width + usize::from(self.bold),
            self.face.height,
        ]
    }
    pub(crate) fn advance(&self, character: char) -> f32 {
        if character == '\t' {
            self.advance(' ') * 4.0
        } else {
            self.source_size(character)[0] as f32 * self.scale
        }
    }
    pub(crate) fn pixel(&self, character: char, x: usize, y: usize) -> bool {
        let glyph = self.glyph(character);
        if y >= self.face.height {
            return false;
        }
        let source = |x: usize| x < glyph.width && glyph.pixels[y * glyph.width + x] != 0;
        source(x) || (self.bold && x > 0 && source(x - 1))
    }
    pub(crate) fn ink_bounds(&self, character: char) -> Option<[usize; 4]> {
        let [width, height] = self.source_size(character);
        let mut bounds = [width, height, 0, 0];
        for y in 0..height {
            for x in 0..width {
                if self.pixel(character, x, y) {
                    bounds[0] = bounds[0].min(x);
                    bounds[1] = bounds[1].min(y);
                    bounds[2] = bounds[2].max(x + 1);
                    bounds[3] = bounds[3].max(y + 1);
                }
            }
        }
        (bounds[0] < bounds[2]).then_some(bounds)
    }
}

#[cfg(test)]
pub(crate) fn test_font(bytes: &[u8], bold: bool) -> Option<FontId> {
    Some(resolution(register(bytes, SANS)?, bold, SANS).font_id)
}

#[cfg(test)]
pub(crate) fn test_system_font(bytes: &[u8]) -> Option<FontId> {
    Some(resolution(register(bytes, SYSTEM)?, false, SYSTEM).font_id)
}

#[cfg(test)]
pub(crate) mod tests;
