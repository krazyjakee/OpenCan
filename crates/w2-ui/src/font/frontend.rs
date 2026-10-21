//! Checked system faces for the original frontend and decoded RTF font records.
//!
//! The finite provider list reads only known OS font locations. No font bytes
//! are shipped, no filesystem is walked, and Wine/Proton installations are not
//! runtime font providers. Family and weight/slant are checked in each loaded
//! sfnt before its FontArc joins the existing layout/rasterization engine.
//! The selected external bitmap profile uses its checked NE/FNT reader and
//! the same layout/raster identity rather than converting pixels to outlines.
//!
//! Choosing a real provider does not establish original GDI control metrics.
//! Platform/reference metric comparisons remain a separate acceptance gate.
use crate::{FontFamily, FontId};
use ab_glyph::{Font, FontArc, GlyphId};
use std::{
    fmt,
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

const MAX_FONT_BYTES: usize = 16 * 1024 * 1024;
const MAX_REGISTRY_BYTES: usize = 64 * 1024 * 1024;
const KEY_PREFIX: &str = "w2-frontend/";
const PROVIDERS: usize = 12;
const STYLES: usize = 4;

pub(crate) mod bitmap;

#[derive(Clone, Copy, Debug)]
pub struct FontRequest<'a> {
    pub name: &'a str,
    pub bold: bool,
    pub italic: bool,
    /// Metadata for text already decoded to Unicode. This is not a request to
    /// re-encode UTF-8 or reinterpret CP1252 globally.
    pub charset: u8,
    /// RTF fs units: one half of a typographic point.
    pub half_points: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrontendFontResolution {
    /// Outline height is normalized to the requested em; a selected bitmap
    /// retains its source cell height. Both identify shared layout/raster data.
    pub font_id: FontId,
    /// Retain this on TextFormat; the named family already binds the real face.
    pub italics: bool,
    pub diagnostic: Option<String>,
    pub provider_family: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontResolutionError {
    InvalidName,
    UnsupportedFamily(String),
    UnsupportedCharset(u8),
    CharsetMismatch {
        name: String,
        expected: u8,
        actual: u8,
    },
    InvalidSize(u16),
    FontUnavailable {
        name: String,
        bold: bool,
        italic: bool,
    },
    InvalidMetrics,
}

impl fmt::Display for FontResolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => {
                f.write_str("Frontend font name is empty, non-ASCII or longer than 128 bytes.")
            }
            Self::UnsupportedFamily(name) => write!(f, "Unsupported frontend font family: {name}."),
            Self::UnsupportedCharset(charset) => {
                write!(f, "Unsupported frontend font charset: {charset}.")
            }
            Self::CharsetMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "Font alias {name} requires charset {expected}, received {actual}."
            ),
            Self::InvalidSize(size) => {
                write!(f, "Unsupported frontend font size: {size} half-points.")
            }
            Self::FontUnavailable { name, bold, italic } => write!(
                f,
                "No checked installed face is available for {name} (bold={bold}, italic={italic})."
            ),
            Self::InvalidMetrics => {
                f.write_str("Installed frontend font has invalid em or height metrics.")
            }
        }
    }
}

impl std::error::Error for FontResolutionError {}

/// RTF half-points at the 96-DPI reference: half_points / 2 * 96 / 72.
/// The upper bound keeps a malformed RTF size out of unbounded font work.
pub fn frontend_half_points_to_pixels(half_points: u16) -> Result<f32, FontResolutionError> {
    if !(1..=1024).contains(&half_points) {
        return Err(FontResolutionError::InvalidSize(half_points));
    }
    Ok(f32::from(half_points) * (2.0 / 3.0))
}

/// At the same reference DPI, one twip is 1/20 point = 1/15 pixel.
/// Signed values preserve RTF indents rather than silently clamping them.
pub fn frontend_twips_to_pixels(twips: i32) -> f32 {
    twips as f32 / 15.0
}

/// Resolve a finite known family and an actual installed weight/slant.
/// Missing bold or italic files never silently become the regular face.
pub fn resolve_frontend_font(
    request: FontRequest<'_>,
) -> Result<FrontendFontResolution, FontResolutionError> {
    let em_pixels = frontend_half_points_to_pixels(request.half_points)?;
    if !matches!(request.charset, 0 | 2 | 161 | 162 | 186 | 204 | 238) {
        return Err(FontResolutionError::UnsupportedCharset(request.charset));
    }
    let family = requested_family(request.name, request.charset)?;
    // Only this observed source profile has a bitmap size/charset/style
    // contract. Other requests retain their checked outline substitution.
    if family == RequestedFamily::MsSansSerif
        && bitmap::supports_request(request)
        && let Some(bitmap) = bitmap::resolve(request.bold)
    {
        return Ok(bitmap);
    }
    // The Windows System raster face, as the original drew it (#165).
    if family == RequestedFamily::System
        && bitmap::supports_system_request(request)
        && let Some(bitmap) = bitmap::resolve_system()
    {
        return Ok(bitmap);
    }
    let style = Style::new(request.bold, request.italic);
    let (provider, face) = family
        .candidates()
        .iter()
        .copied()
        .find_map(|provider| face_for(provider, style).map(|face| (provider, face)))
        .ok_or_else(|| FontResolutionError::FontUnavailable {
            name: request.name.to_owned(),
            bold: request.bold,
            italic: request.italic,
        })?;
    // ab_glyph::Font::pt_to_px_scale documents this exact conversion. Its
    // PxScale is ascent-minus-descent height, not conventional pixels per em.
    let units_per_em = face
        .font
        .units_per_em()
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or(FontResolutionError::InvalidMetrics)?;
    let height = face.font.height_unscaled();
    let size = em_pixels * height / units_per_em;
    if !height.is_finite() || !size.is_finite() {
        return Err(FontResolutionError::InvalidMetrics);
    }
    if size < 1.0 {
        return Err(FontResolutionError::InvalidSize(request.half_points));
    }
    let diagnostic = if provider != family.exact_provider() {
        let note = if request.charset == 2 {
            " Only Symbol byte 0xB7 is supported by the Unicode U+2022 fallback; other Symbol bytes need an actual Symbol face."
        } else if matches!(
            provider,
            Provider::LiberationSans | Provider::LiberationSerif | Provider::LiberationMono
        ) {
            " Liberation is a metrically targeted substitute; original control metrics remain unverified."
        } else {
            " Original control metrics remain unverified."
        };
        Some(format!(
            "Requested {} {} is unavailable; using checked {} {}.{note}",
            request.name,
            style.label(),
            provider.family(),
            style.label()
        ))
    } else if family == RequestedFamily::MsSansSerif {
        Some("MS Sans Serif is a bitmap family; using checked Microsoft Sans Serif outline. Original control metrics remain unverified.".to_owned())
    } else if family == RequestedFamily::System {
        Some(format!(
            "System is a bitmap family and vgasys.fon is not installed; using checked {} {}. Original System metrics remain unverified.",
            provider.family(),
            style.label()
        ))
    } else {
        None
    };
    Ok(FrontendFontResolution {
        font_id: FontId {
            size,
            family: FontFamily::Name(
                format!(
                    "{KEY_PREFIX}{}/{}/{}",
                    provider.index(),
                    style.0,
                    request.charset
                )
                .into(),
            ),
        },
        italics: request.italic,
        diagnostic,
        provider_family: provider.family().to_owned(),
    })
}

/// Diagnose missing glyphs before presenting decoded text. Unsupported Symbol
/// bytes are explicit gaps; the original string and its copy identity stay intact.
pub fn frontend_text_diagnostic(id: &FontId, text: &str) -> Option<String> {
    if let Some(bitmap) = bitmap::for_id(id, false) {
        return text.chars().filter(|character| !character.is_control())
            .find(|character| !bitmap.supports(*character))
            .map(|character| format!("Checked frontend bitmap font cannot map U+{:04X}; decoded text is retained unchanged.", u32::from(character)));
    }
    let font = match font_for(id) {
        Some(font) => font,
        None => return Some("Frontend text has no checked installed font face.".to_owned()),
    };
    text.chars()
        .filter(|character| !matches!(character, '\n' | '\r' | '\t'))
        .find(|&character| glyph_for(id, font, character).0 == 0)
        .map(|character| {
            format!(
                "Checked frontend font cannot map U+{:04X}; decoded text is retained unchanged.",
                u32::from(character)
            )
        })
}

/// Parent font_for dispatches named frontend IDs here. The finite key binds
/// provider/style/charset in both the layout and raster caches.
pub(crate) fn font_for(id: &FontId) -> Option<&'static FontArc> {
    let (provider, style, _) = parse_key(id)?;
    Some(&face_for(provider, style)?.font)
}

/// Font-local glyph selection, called by BOTH layout and GPU rasterization.
/// It never changes LayoutJob.text, PlacedGlyph.character or clipboard text.
pub(crate) fn glyph_for(id: &FontId, font: &FontArc, character: char) -> GlyphId {
    let Some((provider, style, charset)) = parse_key(id) else {
        return font.glyph_id(character);
    };
    if charset != 2 {
        return font.glyph_id(character);
    }
    let symbol = face_for(provider, style).and_then(|face| face.symbol.as_deref());
    symbol_glyph(provider == Provider::Symbol, character, |character| {
        let id = font.glyph_id(character);
        let byte = u32::from(character)
            .checked_sub(0xf000)
            .and_then(|byte| usize::try_from(byte).ok());
        match (symbol, byte) {
            (Some(glyphs), Some(byte)) if id.0 == 0 && byte < glyphs.len() => GlyphId(glyphs[byte]),
            _ => id,
        }
    })
}

fn symbol_glyph(actual_symbol: bool, character: char, glyph: impl Fn(char) -> GlyphId) -> GlyphId {
    if actual_symbol && u32::from(character) <= 255 {
        // Windows symbol cmap convention: legacy byte b becomes U+F000+b.
        let private = char::from_u32(0xf000 + u32::from(character)).expect("bounded symbol byte");
        let id = glyph(private);
        if id.0 != 0 {
            return id;
        }
    }
    // Adobe/Microsoft Symbol encoding byte B7 denotes bullet. The RTF parser
    // retains the decoded U+00B7 character; only this font-local lookup selects
    // U+2022. No extra bullet or global CP1252 rewrite is inserted.
    if character == '\u{00b7}' {
        return glyph('\u{2022}');
    }
    if actual_symbol || character == ' ' {
        glyph(character)
    } else {
        GlyphId(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style(u8);

impl Style {
    fn new(bold: bool, italic: bool) -> Self {
        Self(u8::from(bold) | (u8::from(italic) << 1))
    }
    fn bold(self) -> bool {
        self.0 & 1 != 0
    }
    fn italic(self) -> bool {
        self.0 & 2 != 0
    }
    fn label(self) -> &'static str {
        match self.0 {
            0 => "regular",
            1 => "bold",
            2 => "italic",
            _ => "bold italic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
    MicrosoftSansSerif,
    Tahoma,
    Arial,
    TimesNewRoman,
    CourierNew,
    Symbol,
    LiberationSans,
    LiberationSerif,
    LiberationMono,
    DejaVuSans,
    DejaVuSerif,
    DejaVuMono,
}

impl Provider {
    fn index(self) -> usize {
        self as usize
    }
    fn from_index(index: usize) -> Option<Self> {
        [
            Self::MicrosoftSansSerif,
            Self::Tahoma,
            Self::Arial,
            Self::TimesNewRoman,
            Self::CourierNew,
            Self::Symbol,
            Self::LiberationSans,
            Self::LiberationSerif,
            Self::LiberationMono,
            Self::DejaVuSans,
            Self::DejaVuSerif,
            Self::DejaVuMono,
        ]
        .get(index)
        .copied()
    }
    fn family(self) -> &'static str {
        match self {
            Self::MicrosoftSansSerif => "Microsoft Sans Serif",
            Self::Tahoma => "Tahoma",
            Self::Arial => "Arial",
            Self::TimesNewRoman => "Times New Roman",
            Self::CourierNew => "Courier New",
            Self::Symbol => "Symbol",
            Self::LiberationSans => "Liberation Sans",
            Self::LiberationSerif => "Liberation Serif",
            Self::LiberationMono => "Liberation Mono",
            Self::DejaVuSans => "DejaVu Sans",
            Self::DejaVuSerif => "DejaVu Serif",
            Self::DejaVuMono => "DejaVu Sans Mono",
        }
    }
    fn file(self, style: Style) -> Option<&'static str> {
        let index = usize::from(style.0);
        match self {
            Self::MicrosoftSansSerif => (style.0 == 0).then_some("micross.ttf"),
            Self::Tahoma => [Some("tahoma.ttf"), Some("tahomabd.ttf"), None, None][index],
            Self::Arial => Some(["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"][index]),
            Self::TimesNewRoman => {
                Some(["times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"][index])
            }
            Self::CourierNew => Some(["cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"][index]),
            Self::Symbol => (style.0 == 0).then_some("symbol.ttf"),
            Self::LiberationSans => Some(
                [
                    "LiberationSans-Regular.ttf",
                    "LiberationSans-Bold.ttf",
                    "LiberationSans-Italic.ttf",
                    "LiberationSans-BoldItalic.ttf",
                ][index],
            ),
            Self::LiberationSerif => Some(
                [
                    "LiberationSerif-Regular.ttf",
                    "LiberationSerif-Bold.ttf",
                    "LiberationSerif-Italic.ttf",
                    "LiberationSerif-BoldItalic.ttf",
                ][index],
            ),
            Self::LiberationMono => Some(
                [
                    "LiberationMono-Regular.ttf",
                    "LiberationMono-Bold.ttf",
                    "LiberationMono-Italic.ttf",
                    "LiberationMono-BoldItalic.ttf",
                ][index],
            ),
            Self::DejaVuSans => Some(
                [
                    "DejaVuSans.ttf",
                    "DejaVuSans-Bold.ttf",
                    "DejaVuSans-Oblique.ttf",
                    "DejaVuSans-BoldOblique.ttf",
                ][index],
            ),
            Self::DejaVuSerif => Some(
                [
                    "DejaVuSerif.ttf",
                    "DejaVuSerif-Bold.ttf",
                    "DejaVuSerif-Italic.ttf",
                    "DejaVuSerif-BoldItalic.ttf",
                ][index],
            ),
            Self::DejaVuMono => Some(
                [
                    "DejaVuSansMono.ttf",
                    "DejaVuSansMono-Bold.ttf",
                    "DejaVuSansMono-Oblique.ttf",
                    "DejaVuSansMono-BoldOblique.ttf",
                ][index],
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestedFamily {
    MsSansSerif,
    /// The Windows System raster face; without it, an outline substitute.
    System,
    Provider(Provider),
}

impl RequestedFamily {
    fn exact_provider(self) -> Provider {
        match self {
            Self::MsSansSerif | Self::System => Provider::MicrosoftSansSerif,
            Self::Provider(provider) => provider,
        }
    }
    fn candidates(self) -> &'static [Provider] {
        use Provider::*;
        match self {
            Self::MsSansSerif | Self::System | Self::Provider(MicrosoftSansSerif) => &[
                MicrosoftSansSerif,
                Tahoma,
                LiberationSans,
                Arial,
                DejaVuSans,
            ],
            Self::Provider(Tahoma) => &[
                Tahoma,
                MicrosoftSansSerif,
                LiberationSans,
                Arial,
                DejaVuSans,
            ],
            Self::Provider(Arial) => &[Arial, LiberationSans, DejaVuSans],
            Self::Provider(TimesNewRoman) => &[TimesNewRoman, LiberationSerif, DejaVuSerif],
            Self::Provider(CourierNew) => &[CourierNew, LiberationMono, DejaVuMono],
            Self::Provider(Symbol) => &[Symbol, DejaVuSans],
            Self::Provider(LiberationSans) => &[LiberationSans, DejaVuSans],
            Self::Provider(LiberationSerif) => &[LiberationSerif, DejaVuSerif],
            Self::Provider(LiberationMono) => &[LiberationMono, DejaVuMono],
            Self::Provider(DejaVuSans) => &[DejaVuSans],
            Self::Provider(DejaVuSerif) => &[DejaVuSerif],
            Self::Provider(DejaVuMono) => &[DejaVuMono],
        }
    }
}

fn name_key(name: &str) -> String {
    name.bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .map(|byte| char::from(byte.to_ascii_lowercase()))
        .collect()
}

fn requested_family(name: &str, charset: u8) -> Result<RequestedFamily, FontResolutionError> {
    if name.trim().is_empty()
        || !name.is_ascii()
        || name.len() > 128
        || name.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(FontResolutionError::InvalidName);
    }
    let key = name_key(name);
    let alias_charset = match key.as_str() {
        "tahomace" => Some(238),
        "tahomacyr" => Some(204),
        "tahomagreek" => Some(161),
        "tahomatur" => Some(162),
        "tahomabaltic" => Some(186),
        _ => None,
    };
    if let Some(expected) = alias_charset {
        if charset != expected {
            return Err(FontResolutionError::CharsetMismatch {
                name: name.to_owned(),
                expected,
                actual: charset,
            });
        }
        return Ok(RequestedFamily::Provider(Provider::Tahoma));
    }
    let family = match key.as_str() {
        "mssansserif" => RequestedFamily::MsSansSerif,
        "system" => RequestedFamily::System,
        "microsoftsansserif" => RequestedFamily::Provider(Provider::MicrosoftSansSerif),
        "tahoma" => RequestedFamily::Provider(Provider::Tahoma),
        "arial" => RequestedFamily::Provider(Provider::Arial),
        "timesnewroman" => RequestedFamily::Provider(Provider::TimesNewRoman),
        "couriernew" => RequestedFamily::Provider(Provider::CourierNew),
        "symbol" => RequestedFamily::Provider(Provider::Symbol),
        "liberationsans" => RequestedFamily::Provider(Provider::LiberationSans),
        "liberationserif" => RequestedFamily::Provider(Provider::LiberationSerif),
        "liberationmono" => RequestedFamily::Provider(Provider::LiberationMono),
        "dejavusans" => RequestedFamily::Provider(Provider::DejaVuSans),
        "dejavuserif" => RequestedFamily::Provider(Provider::DejaVuSerif),
        "dejavusansmono" => RequestedFamily::Provider(Provider::DejaVuMono),
        _ => return Err(FontResolutionError::UnsupportedFamily(name.to_owned())),
    };
    let expected = if family == RequestedFamily::Provider(Provider::Symbol) {
        2
    } else {
        0
    };
    if (expected == 2) != (charset == 2) {
        return Err(FontResolutionError::CharsetMismatch {
            name: name.to_owned(),
            expected,
            actual: charset,
        });
    }
    Ok(family)
}

struct Face {
    font: FontArc,
    /// Glyphs for Symbol bytes 0..=255 from a Windows symbol (3,0) cmap,
    /// which ab_glyph's Unicode-only lookup does not read.
    symbol: Option<Box<[u16; 256]>>,
}

static FACES: [OnceLock<Option<Face>>; PROVIDERS * STYLES] =
    [const { OnceLock::new() }; PROVIDERS * STYLES];
static REGISTRY_BYTES: AtomicUsize = AtomicUsize::new(0);

fn face_for(provider: Provider, style: Style) -> Option<&'static Face> {
    FACES[provider.index() * STYLES + usize::from(style.0)]
        .get_or_init(|| load_face(provider, style))
        .as_ref()
}

fn parse_key(id: &FontId) -> Option<(Provider, Style, u8)> {
    let FontFamily::Name(name) = &id.family else {
        return None;
    };
    let mut pieces = name.strip_prefix(KEY_PREFIX)?.split('/');
    let provider = Provider::from_index(pieces.next()?.parse().ok()?)?;
    let style = pieces
        .next()?
        .parse::<u8>()
        .ok()
        .filter(|style| *style < 4)?;
    let charset = pieces
        .next()?
        .parse::<u8>()
        .ok()
        .filter(|charset| matches!(*charset, 0 | 2 | 161 | 162 | 186 | 204 | 238))?;
    if pieces.next().is_some() {
        return None;
    }
    if provider == Provider::Symbol && charset != 2 {
        return None;
    }
    if charset == 2 && !matches!(provider, Provider::Symbol | Provider::DejaVuSans) {
        return None;
    }
    Some((provider, Style(style), charset))
}

/// Every candidate is a bounded direct file lookup, never a directory walk.
fn known_paths(provider: Provider, style: Style) -> Vec<PathBuf> {
    let Some(file) = provider.file(style) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let roots: &[&str] = match provider {
            Provider::LiberationSans | Provider::LiberationSerif | Provider::LiberationMono => &[
                "/usr/share/fonts/truetype/liberation2",
                "/usr/share/fonts/truetype/liberation",
                "/usr/share/fonts/liberation-sans",
                "/usr/share/fonts/liberation-serif",
                "/usr/share/fonts/liberation-mono",
            ],
            Provider::DejaVuSans | Provider::DejaVuSerif | Provider::DejaVuMono => &[
                "/usr/share/fonts/truetype/dejavu",
                "/usr/share/fonts/TTF",
                "/usr/share/fonts/dejavu-sans-fonts",
                "/usr/share/fonts/dejavu-serif-fonts",
            ],
            _ => &[
                "/usr/share/fonts/truetype/msttcorefonts",
                "/usr/share/fonts/truetype/msttcore",
                "/usr/local/share/fonts",
                "/usr/share/fonts/truetype/msttcorefonts/tahoma",
            ],
        };
        paths.extend(roots.iter().map(|root| PathBuf::from(root).join(file)));
        // Some distributions retain official family casing on installed MS
        // files. These are explicit aliases, not a case-insensitive tree scan.
        let alias = match provider {
            Provider::Arial => Some(
                [
                    "Arial.ttf",
                    "Arial_Bold.ttf",
                    "Arial_Italic.ttf",
                    "Arial_Bold_Italic.ttf",
                ][usize::from(style.0)],
            ),
            Provider::TimesNewRoman => Some(
                [
                    "Times_New_Roman.ttf",
                    "Times_New_Roman_Bold.ttf",
                    "Times_New_Roman_Italic.ttf",
                    "Times_New_Roman_Bold_Italic.ttf",
                ][usize::from(style.0)],
            ),
            Provider::CourierNew => Some(
                [
                    "Courier_New.ttf",
                    "Courier_New_Bold.ttf",
                    "Courier_New_Italic.ttf",
                    "Courier_New_Bold_Italic.ttf",
                ][usize::from(style.0)],
            ),
            _ => None,
        };
        if let Some(alias) = alias {
            paths.extend(roots.iter().map(|root| PathBuf::from(root).join(alias)));
        }
    }
    #[cfg(target_os = "windows")]
    {
        let windows = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:/Windows"));
        paths.push(windows.join("Fonts").join(file));
    }
    #[cfg(target_os = "macos")]
    {
        let suffix = ["", " Bold", " Italic", " Bold Italic"][usize::from(style.0)];
        let mac_file = match provider {
            Provider::MicrosoftSansSerif
            | Provider::Tahoma
            | Provider::Arial
            | Provider::TimesNewRoman
            | Provider::CourierNew
            | Provider::Symbol => format!("{}{suffix}.ttf", provider.family()),
            _ => file.to_owned(),
        };
        for root in [
            "/System/Library/Fonts/Supplemental",
            "/System/Library/Fonts",
            "/Library/Fonts",
        ] {
            paths.push(PathBuf::from(root).join(&mac_file));
        }
    }
    let _ = file;
    paths
}

struct Reservation(usize);

impl Drop for Reservation {
    fn drop(&mut self) {
        REGISTRY_BYTES.fetch_sub(self.0, Ordering::Relaxed);
    }
}

fn load_face(provider: Provider, style: Style) -> Option<Face> {
    known_paths(provider, style).iter().find_map(|path| {
        let file = File::open(path).ok()?;
        let metadata = file.metadata().ok()?;
        let size = usize::try_from(metadata.len()).ok()?;
        if !metadata.is_file() || size == 0 || size > MAX_FONT_BYTES {
            return None;
        }
        REGISTRY_BYTES
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(size)
                    .filter(|total| *total <= MAX_REGISTRY_BYTES)
            })
            .ok()?;
        let reservation = Reservation(size);
        let mut bytes = Vec::with_capacity(size);
        file.take(size as u64 + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() != size || !checked_profile(&bytes, provider, style) {
            return None;
        }
        let symbol = if provider == Provider::Symbol {
            symbol_cmap(&bytes)
        } else {
            None
        };
        let font = FontArc::try_from_vec(bytes).ok()?;
        // The reservation remains charged for this process-lifetime FontArc.
        std::mem::forget(reservation);
        Some(Face { font, symbol })
    })
}

/// Reads the format 4 Windows symbol (3,0) subtable, which maps legacy byte b
/// at U+F000+b. Windows' own symbol.ttf has only this subtable.
fn symbol_cmap(bytes: &[u8]) -> Option<Box<[u16; 256]>> {
    let cmap = table(bytes, b"cmap")?;
    let records = usize::from(be_u16(cmap, 2)?).min(64);
    let offset = (0..records).find_map(|index| {
        let record = 4 + index * 8;
        let symbol = be_u16(cmap, record)? == 3 && be_u16(cmap, record + 2)? == 0;
        symbol.then(|| usize::try_from(be_u32(cmap, record + 4)?).ok())?
    })?;
    let subtable = cmap.get(offset..)?;
    if be_u16(subtable, 0)? != 4 {
        return None;
    }
    let segments = usize::from(be_u16(subtable, 6)? / 2);
    let ends = 14;
    let starts = ends + segments * 2 + 2;
    let deltas = starts + segments * 2;
    let ranges = deltas + segments * 2;
    let mut glyphs = Box::new([0; 256]);
    for (byte, glyph) in (0u16..).zip(glyphs.iter_mut()) {
        let code = 0xf000 + byte;
        // End codes ascend, so the first segment ending at or after the code
        // is the only one that can contain it.
        let Some(segment) =
            (0..segments).find(|segment| be_u16(subtable, ends + segment * 2) >= Some(code))
        else {
            continue;
        };
        let start = be_u16(subtable, starts + segment * 2)?;
        if start > code {
            continue;
        }
        let delta = be_u16(subtable, deltas + segment * 2)?;
        let range_at = ranges + segment * 2;
        let range = usize::from(be_u16(subtable, range_at)?);
        *glyph = if range == 0 {
            code.wrapping_add(delta)
        } else {
            match be_u16(subtable, range_at + range + usize::from(code - start) * 2)? {
                0 => 0,
                id => id.wrapping_add(delta),
            }
        };
    }
    glyphs.iter().any(|glyph| *glyph != 0).then_some(glyphs)
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn table<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    if !matches!(bytes.get(..4)?, b"\0\x01\0\0" | b"OTTO" | b"true") {
        return None;
    }
    let count = usize::from(be_u16(bytes, 4)?);
    if count == 0 || count > 256 {
        return None;
    }
    for index in 0..count {
        let record = bytes.get(12 + index * 16..28 + index * 16)?;
        if record.get(..4)? != tag {
            continue;
        }
        let offset = usize::try_from(be_u32(record, 8)?).ok()?;
        let length = usize::try_from(be_u32(record, 12)?).ok()?;
        return bytes.get(offset..offset.checked_add(length)?);
    }
    None
}

fn checked_profile(bytes: &[u8], provider: Provider, style: Style) -> bool {
    let Some(names) = table(bytes, b"name") else {
        return false;
    };
    let Some(count) = be_u16(names, 2)
        .map(usize::from)
        .filter(|count| *count <= 1024)
    else {
        return false;
    };
    let Some(storage) = be_u16(names, 4).map(usize::from) else {
        return false;
    };
    let family_key = name_key(provider.family());
    let family_matches = (0..count).any(|index| {
        let Some(record) = names.get(6 + index * 12..18 + index * 12) else {
            return false;
        };
        let Some(id) = be_u16(record, 6) else {
            return false;
        };
        if !matches!(id, 1 | 16) {
            return false;
        }
        let Some(platform) = be_u16(record, 0) else {
            return false;
        };
        let Some(length) = be_u16(record, 8)
            .map(usize::from)
            .filter(|length| *length <= 512)
        else {
            return false;
        };
        let Some(offset) = be_u16(record, 10)
            .map(usize::from)
            .and_then(|value| storage.checked_add(value))
        else {
            return false;
        };
        let Some(value) = offset
            .checked_add(length)
            .and_then(|end| names.get(offset..end))
        else {
            return false;
        };
        let decoded = match platform {
            0 | 3 if value.len().is_multiple_of(2) => String::from_utf16(
                &value
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                    .collect::<Vec<_>>(),
            )
            .ok(),
            1 if value.is_ascii() => std::str::from_utf8(value).ok().map(str::to_owned),
            _ => None,
        };
        decoded.is_some_and(|name| name.is_ascii() && name_key(&name) == family_key)
    });
    let Some(os2) = table(bytes, b"OS/2") else {
        return false;
    };
    let Some(weight) = be_u16(os2, 4) else {
        return false;
    };
    let Some(selection) = be_u16(os2, 62) else {
        return false;
    };
    let Some(mac_style) = table(bytes, b"head").and_then(|head| be_u16(head, 44)) else {
        return false;
    };
    let italic = selection & 1 != 0 || mac_style & 2 != 0;
    let bold = selection & 32 != 0 || mac_style & 1 != 0;
    let expected_weight = if style.bold() { 700 } else { 400 };
    family_matches && weight == expected_weight && bold == style.bold() && italic == style.italic()
}

#[cfg(test)]
mod tests;
