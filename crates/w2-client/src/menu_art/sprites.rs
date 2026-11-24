//! Game sprites for the menu's live battlefield, decoded at startup from the
//! player's `Data/Gfx/Gfx.dir`, a theme's `Data/LEVEL/<THEME>/LEVEL.DIR` and a
//! `Data/Water/<colour>/Water.dir`. Nothing is written to disk.
//!
//! The decode is the plain one documented under *Battlefield sprites* in
//! `docs/MENU_ART_RECIPES.md`: palette applied, index 0 transparent, and every
//! frame of a sheet placed in one shared cell so all frames share an anchor.

use super::recipes::Rgba;
use std::collections::BTreeMap;
use w2_assets::{AssetPath, AssetSource, NativeDirectory};
use w2_formats::archive::Directory;
use w2_formats::image::{ImageDepth, ImageRecord};
use w2_formats::palette::CompactIndexRemap;
use w2_formats::sprite::{SpriteEnvelope, SpriteProfile};
use w2_formats::sprite_decode::SpriteDecoder;
use w2_formats::sprite_layout::SpriteLayout;
use w2_formats::theme_sprite::PlainThemeSprite;

pub const GFX_ARCHIVE: &str = "Data/Gfx/Gfx.dir";

/// Worm animations the battlefield uses: (Gfx.dir stem, name).
pub const WORM_ANIMS: &[(&str, &str)] = &[
    ("wbrth1", "idle-breathe"),
    ("wblink1", "blink"),
    ("wblink2", "blink-2"),
    ("wlazy", "idle-lazy"),
    ("wscrtch", "idle-scratch"),
    ("wtache", "idle-moustache"),
    ("wglnce1", "idle-glance"),
    ("wolook", "look-over"),
    ("wulook", "look-up"),
    ("wpeek", "idle-peek"),
    ("wwalk", "walk"),
    ("wwalku", "walk-up"),
    ("wwalkd", "walk-down"),
    ("wjump", "jump"),
    ("wflydn", "fly-down"),
    ("wland1", "land"),
];

/// Effects the battlefield uses: (Gfx.dir stem, name).
pub const EFFECTS: &[(&str, &str)] = &[
    ("circle50", "explosion-50"),
    ("circle75", "explosion-75"),
    ("smkdrk50", "smoke-dark-50"),
    ("cloudl", "cloud-large"),
    ("cloudm", "cloud-medium"),
];

/// Level archive images that are not planted objects.
const FIXED_LEVEL_IMAGES: [&str; 7] = [
    "soil.img",
    "text.img",
    "grass.img",
    "gradient.img",
    "bridge.img",
    "bridge-l.img",
    "bridge-r.img",
];

/// Known themes: (key, label, water colour). Keys are the kebab-case
/// `Data/LEVEL` folder names; unknown folders get a title-case label and blue.
pub const THEMES: &[(&str, &str, &str)] = &[
    ("cheese", "Cheese", "blue"),
    ("pirate", "Pirate", "blue"),
    ("snow", "Snow", "purple"),
    ("hell", "Hell", "red"),
    ("art", "Art", "purple"),
    ("construction", "Construction", "yellow"),
    ("gulf", "Gulf", "green"),
    ("manhattan", "Manhattan", "blue"),
    ("medieval", "Medieval", "green"),
    ("sports", "Sports", "green"),
    ("time", "Time", "purple"),
    ("forest", "Forest", "green"),
    ("beach", "Beach", "blue"),
    ("desert", "Desert", "yellow"),
    ("farm", "Farm", "green"),
];

/// How an SPR is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SprClass {
    /// Ordinary packed c008 SPR (Gfx.dir, Water.dir objects).
    Packed,
    /// Plain-row 8008 SPR loaded with flag 0x200000 (back.spr, layer.spr).
    Plain,
    /// Ordinary unpacked 8008 SPR (theme debris.spr).
    Unpacked,
}

/// Where a frame's pixels sit inside the sheet's shared cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpriteFrame {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// A decoded animation: every frame in a common `cell`, laid out row-major
/// in `atlas` with `columns` cells per row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub frames: Vec<SpriteFrame>,
    pub cell: (u32, u32),
    /// The sprite's centre inside the cell.
    pub anchor: (i32, i32),
    /// Plays forward then back (aggregate flag 2).
    pub ping_pong: bool,
    pub columns: u32,
    pub atlas: Rgba,
}

impl Sheet {
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Top-left of cell `index` in the atlas.
    pub fn cell_origin(&self, index: usize) -> (u32, u32) {
        let index = index as u32 % self.frames.len().max(1) as u32;
        (
            (index % self.columns) * self.cell.0,
            (index / self.columns) * self.cell.1,
        )
    }

    /// Frame shown after `ticks` 50 Hz steps. Ping-pong sheets play forward
    /// then back; others loop or hold their last frame.
    pub fn frame_at(&self, ticks: i64, looped: bool) -> usize {
        let n = self.frames.len().max(1) as i64;
        let ticks = ticks.max(0);
        if !self.ping_pong {
            return if looped { ticks % n } else { ticks.min(n - 1) } as usize;
        }
        let period = (2 * n - 2).max(1);
        let t = ticks % period;
        (if t < n { t } else { period - t }) as usize
    }

    /// Ticks one full play takes (twice the frames for ping-pong).
    pub fn play_ticks(&self) -> i64 {
        self.frames.len() as i64 * if self.ping_pong { 2 } else { 1 }
    }
}

/// One decoded frame before normalisation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawFrame {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A decoded SPR before its frames share a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawSheet {
    pub frames: Vec<RawFrame>,
    /// Aggregate box size; frame left/top are relative to it.
    pub box_size: (i32, i32),
    pub flags: u16,
}

/// Widest atlas row, in pixels, before cells wrap to the next row.
const ATLAS_ROW: u32 = 4096;

impl RawSheet {
    /// Place every frame in the union of all frame rectangles, so frames
    /// share one anchor, and lay the cells out as an atlas.
    pub fn normalise(&self) -> Result<Sheet, String> {
        let drawn = || self.frames.iter().filter(|f| f.width > 0 && f.height > 0);
        let x0 = drawn().map(|f| f.left).min().ok_or("no drawable frames")?;
        let y0 = drawn().map(|f| f.top).min().unwrap_or(0);
        let x1 = drawn().map(|f| f.left + f.width as i32).max().unwrap_or(0);
        let y1 = drawn().map(|f| f.top + f.height as i32).max().unwrap_or(0);
        let cell = ((x1 - x0) as u32, (y1 - y0) as u32);
        let count = self.frames.len() as u32;
        let columns = (ATLAS_ROW / cell.0.max(1)).clamp(1, count);
        let rows = count.div_ceil(columns);
        let (aw, ah) = (columns * cell.0, rows * cell.1);
        let mut pixels = vec![0_u8; (aw * ah * 4) as usize];
        let mut frames = Vec::with_capacity(self.frames.len());
        for (index, frame) in self.frames.iter().enumerate() {
            let index = index as u32;
            let (cx, cy) = ((index % columns) * cell.0, (index / columns) * cell.1);
            let x = (frame.left - x0).max(0) as u32;
            let y = (frame.top - y0).max(0) as u32;
            let len = (frame.width * 4) as usize;
            for row in 0..frame.height {
                let src = (row * frame.width * 4) as usize;
                let dst = (((cy + y + row) * aw + cx + x) * 4) as usize;
                pixels[dst..dst + len].copy_from_slice(&frame.rgba[src..src + len]);
            }
            frames.push(SpriteFrame {
                x,
                y,
                w: frame.width,
                h: frame.height,
            });
        }
        Ok(Sheet {
            frames,
            cell,
            anchor: (self.box_size.0 / 2 - x0, self.box_size.1 / 2 - y0),
            ping_pong: self.flags & 2 != 0,
            columns,
            atlas: Rgba::new(aw as usize, ah as usize, pixels).ok_or("atlas size")?,
        })
    }
}

pub fn decode_sprite(bytes: &[u8], class: SprClass) -> Result<Sheet, String> {
    decode_raw_sprite(bytes, class)?.normalise()
}

pub fn decode_raw_sprite(bytes: &[u8], class: SprClass) -> Result<RawSheet, String> {
    match class {
        SprClass::Packed => decode_packed(bytes),
        SprClass::Plain => decode_plain(bytes),
        SprClass::Unpacked => decode_unpacked(bytes),
    }
}

/// Compact SPR/IMG index k (1-based) is stored triplet k-1; zero is clear.
pub fn compact_rgba(indices: &[u8], triplets: &[u8]) -> Result<Vec<u8>, String> {
    let mut rgba = Vec::with_capacity(indices.len() * 4);
    for &index in indices {
        if index == 0 {
            rgba.extend_from_slice(&[0; 4]);
        } else {
            let at = usize::from(index - 1) * 3;
            let rgb = triplets
                .get(at..at + 3)
                .ok_or_else(|| format!("index {index} outside its palette"))?;
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    Ok(rgba)
}

fn decode_packed(bytes: &[u8]) -> Result<RawSheet, String> {
    let (envelope, profile) = [
        SpriteProfile::Packed80,
        SpriteProfile::Packed16,
        SpriteProfile::ThemePacked32,
    ]
    .into_iter()
    .find_map(|profile| {
        SpriteEnvelope::parse_with_profile(bytes, profile)
            .ok()
            .map(|envelope| (envelope, profile))
    })
    .ok_or("not a supported packed SPR profile")?;
    let layout = SpriteLayout::parse_with_profile(&envelope, profile).map_err(|e| e.to_string())?;
    // Identity slots keep decoded bytes as compact indices into this palette.
    let slots: Vec<u8> = (1..=profile.palette_count()).map(|i| i as u8).collect();
    let remap = CompactIndexRemap::new(&slots).map_err(|e| e.to_string())?;
    let mut decoder = SpriteDecoder::new(&layout, remap).map_err(|e| e.to_string())?;
    let aggregate = layout.aggregate();
    let mut frames = Vec::new();
    for record in layout.frames() {
        let (width, height) = record.extent();
        if width <= 0 || height <= 0 {
            frames.push(empty_frame(record.left, record.top));
            continue;
        }
        let group = usize::try_from((record.word as i32) >> 24).map_err(|_| "negative group")?;
        let offset = (record.word & 0x00ff_ffff) as usize;
        let count = (width * height) as usize;
        let decoded = decoder.group(group).map_err(|e| e.to_string())?;
        let indices = decoded
            .bytes
            .get(offset..offset + count)
            .ok_or("frame outside its decoded group")?;
        frames.push(RawFrame {
            left: i32::from(record.left),
            top: i32::from(record.top),
            width: width as u32,
            height: height as u32,
            rgba: compact_rgba(indices, envelope.palette_triplets)?,
        });
    }
    Ok(RawSheet {
        frames,
        box_size: (
            i32::from(aggregate.fields[1]),
            i32::from(aggregate.fields[2]),
        ),
        flags: aggregate.fields[0],
    })
}

fn decode_plain(bytes: &[u8]) -> Result<RawSheet, String> {
    let sprite = PlainThemeSprite::parse(bytes).map_err(|e| e.to_string())?;
    let aggregate = sprite.aggregate();
    let triplets = sprite.palette().rgb_triplets;
    let frames = sprite
        .frames()
        .map(|frame| {
            let record = frame.record();
            Ok(RawFrame {
                left: i32::from(record.left),
                top: i32::from(record.top),
                width: u32::from(frame.width()),
                height: u32::from(frame.height()),
                // Tail columns are interpreted as compact indices too; the
                // original only remaps whole dwords, but the art is authored
                // against the sprite's own palette.
                rgba: compact_rgba(frame.rows(), triplets)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(RawSheet {
        frames,
        box_size: (
            i32::from(aggregate.width as i16),
            i32::from(aggregate.height as i16),
        ),
        flags: aggregate.flags,
    })
}

fn decode_unpacked(bytes: &[u8]) -> Result<RawSheet, String> {
    let (envelope, profile) = [
        SpriteProfile::ThemeUnpacked80,
        SpriteProfile::ThemeUnpacked32,
    ]
    .into_iter()
    .find_map(|profile| {
        SpriteEnvelope::parse_with_profile(bytes, profile)
            .ok()
            .map(|envelope| (envelope, profile))
    })
    .ok_or("not a supported unpacked SPR profile")?;
    let layout = SpriteLayout::parse_with_profile(&envelope, profile).map_err(|e| e.to_string())?;
    let aggregate = layout.aggregate();
    let mut frames = Vec::new();
    for record in layout.frames() {
        let (width, height) = record.extent();
        if width <= 0 || height <= 0 {
            frames.push(empty_frame(record.left, record.top));
            continue;
        }
        let start = record.word as usize;
        let indices = layout
            .blob()
            .get(start..start + (width * height) as usize)
            .ok_or("frame outside its blob")?;
        frames.push(RawFrame {
            left: i32::from(record.left),
            top: i32::from(record.top),
            width: width as u32,
            height: height as u32,
            rgba: compact_rgba(indices, envelope.palette_triplets)?,
        });
    }
    Ok(RawSheet {
        frames,
        box_size: (
            i32::from(aggregate.fields[1]),
            i32::from(aggregate.fields[2]),
        ),
        flags: aggregate.fields[0],
    })
}

fn empty_frame(left: i16, top: i16) -> RawFrame {
    RawFrame {
        left: i32::from(left),
        top: i32::from(top),
        width: 0,
        height: 0,
        rgba: Vec::new(),
    }
}

/// An IMG record as RGBA: 8-bit images through their embedded palette
/// (index 0 clear), 1-bit images as white on clear.
pub fn decode_image(bytes: &[u8]) -> Result<Rgba, String> {
    let image = ImageRecord::parse(bytes).map_err(|e| e.to_string())?;
    let (width, height) = (usize::from(image.width), usize::from(image.height));
    let mut rgba = Vec::with_capacity(width * height * 4);
    match image.depth {
        ImageDepth::Indexed8 => {
            let palette = image
                .palette
                .as_ref()
                .ok_or("8-bit IMG without an embedded palette needs the global palette")?;
            for y in 0..image.height {
                let row = image.row_at(y).ok_or("bad IMG row")?;
                rgba.extend(compact_rgba(&row[..width], palette.rgb_triplets)?);
            }
        }
        ImageDepth::Mono1 => {
            for y in 0..image.height {
                for x in 0..image.width {
                    let set = image.bit_at(x, y).ok_or("bad IMG bit")?;
                    rgba.extend_from_slice(if set { &[255; 4] } else { &[0; 4] });
                }
            }
        }
    }
    Rgba::new(width, height, rgba).ok_or_else(|| "IMG size".to_owned())
}

/// A level theme the battlefield can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeChoice {
    /// Kebab-case folder name, e.g. `cheese` for `Data/LEVEL/CHEESE`.
    pub key: String,
    pub label: String,
    /// Water colour key, e.g. `blue` for `Data/Water/Blue`.
    pub water: String,
    /// The folder's own spelling under `Data/LEVEL`.
    pub folder: String,
    /// The water folder's own spelling under `Data/Water`.
    pub water_folder: String,
}

/// Every enabled theme in the source: a `Data/LEVEL/<folder>/LEVEL.DIR`
/// whose folder does not start with `-`, paired with its water colour.
pub fn list_themes(source: &NativeDirectory) -> Vec<ThemeChoice> {
    themes_from_paths(source.files().map(|file| file.path.as_str()))
}

/// [`list_themes`] over plain relative paths.
pub fn themes_from_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<ThemeChoice> {
    let mut levels: BTreeMap<String, String> = BTreeMap::new();
    let mut waters: BTreeMap<String, String> = BTreeMap::new();
    for path in paths {
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        let [data, kind, folder, archive] = parts[..] else {
            continue;
        };
        if !data.eq_ignore_ascii_case("data") || folder.is_empty() {
            continue;
        }
        if kind.eq_ignore_ascii_case("level") && archive.eq_ignore_ascii_case("level.dir") {
            if !folder.starts_with('-') {
                levels
                    .entry(kebab(folder))
                    .or_insert_with(|| folder.to_owned());
            }
        } else if kind.eq_ignore_ascii_case("water") && archive.eq_ignore_ascii_case("water.dir") {
            waters
                .entry(kebab(folder))
                .or_insert_with(|| folder.to_owned());
        }
    }
    levels
        .into_iter()
        .filter(|(key, _)| !key.is_empty())
        .map(|(key, folder)| {
            let known = THEMES.iter().find(|t| t.0 == key);
            let label = known.map_or_else(|| title_case(&folder), |t| t.1.to_owned());
            let wanted = water_for(&key);
            let (water, water_folder) = waters
                .get_key_value(wanted)
                .or_else(|| waters.get_key_value("blue"))
                .or_else(|| waters.iter().next())
                .map_or_else(
                    || (wanted.to_owned(), wanted.to_owned()),
                    |(k, f)| (k.clone(), f.clone()),
                );
            ThemeChoice {
                key,
                label,
                water,
                folder,
                water_folder,
            }
        })
        .collect()
}

/// The water colour a theme key uses; blue when the theme is unknown.
pub fn water_for(key: &str) -> &'static str {
    THEMES.iter().find(|t| t.0 == key).map_or("blue", |t| t.2)
}

pub fn kebab(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if c != '\'' && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn title_case(folder: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in folder.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(if start {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            });
            start = false;
        } else {
            out.push(' ');
            start = true;
        }
    }
    out.trim().to_owned()
}

fn read_archive(source: &dyn AssetSource, path: &str) -> Result<Vec<u8>, String> {
    let path = AssetPath::parse(path).map_err(|e| e.to_string())?;
    source
        .read(path.as_str())
        .map(|data| data.bytes)
        .map_err(|e| e.to_string())
}

fn sprite_entry(dir: &Directory<'_>, name: &str, class: SprClass) -> Result<Sheet, String> {
    let entry = dir.get(name).ok_or_else(|| format!("{name} not found"))?;
    decode_sprite(entry.data, class).map_err(|e| format!("{name}: {e}"))
}

fn image_entry(dir: &Directory<'_>, name: &str) -> Result<Rgba, String> {
    let entry = dir.get(name).ok_or_else(|| format!("{name} not found"))?;
    decode_image(entry.data).map_err(|e| format!("{name}: {e}"))
}

/// Worm animations and effects from `Gfx.dir`, shared by every theme.
#[derive(Clone, Debug, Default)]
pub struct GfxArt {
    /// By [`WORM_ANIMS`] name.
    pub anims: BTreeMap<&'static str, Sheet>,
    /// By [`EFFECTS`] name.
    pub fx: BTreeMap<&'static str, Sheet>,
    /// Entries that were missing or failed to decode.
    pub skipped: Vec<String>,
}

impl GfxArt {
    pub fn load(source: &dyn AssetSource) -> Result<Self, String> {
        let bytes = read_archive(source, GFX_ARCHIVE)?;
        let dir = Directory::parse(&bytes).map_err(|e| format!("Gfx.dir: {e}"))?;
        let mut art = Self::default();
        for (list, out) in [(WORM_ANIMS, &mut art.anims), (EFFECTS, &mut art.fx)] {
            for &(stem, name) in list {
                match sprite_entry(&dir, &format!(r"data\spr\{stem}.spr"), SprClass::Packed) {
                    Ok(sheet) => {
                        out.insert(name, sheet);
                    }
                    Err(error) => art.skipped.push(error),
                }
            }
        }
        Ok(art)
    }
}

/// One level theme and its water.
#[derive(Clone, Debug)]
pub struct ThemeArt {
    pub key: String,
    /// Land texture, tiled.
    pub soil: Rgba,
    /// Grass strip; its left 64 columns are the land's top edge.
    pub grass: Option<Rgba>,
    /// Vertical sky gradient strip.
    pub sky: Option<Rgba>,
    /// Distant scenery, one wide frame.
    pub back: Option<Sheet>,
    /// Falling particles (leaves, snow, sparks).
    pub debris: Option<Sheet>,
    /// Wave strip animation.
    pub waves: Option<Sheet>,
    /// Water fill tile.
    pub fill: Option<Rgba>,
    /// Every planted object image, by lowercase stem.
    pub objects: Vec<(String, Rgba)>,
    pub skipped: Vec<String>,
}

impl ThemeArt {
    /// `folder` and `water_folder` are matched case-insensitively by
    /// [`NativeDirectory`]; theme keys work as folder names.
    pub fn load(
        source: &dyn AssetSource,
        folder: &str,
        water_folder: &str,
    ) -> Result<Self, String> {
        let bytes = read_archive(source, &format!("Data/LEVEL/{folder}/LEVEL.DIR"))?;
        let dir = Directory::parse(&bytes).map_err(|e| format!("{folder} LEVEL.DIR: {e}"))?;
        let mut skipped = Vec::new();
        fn keep<T>(skipped: &mut Vec<String>, result: Result<T, String>) -> Option<T> {
            result.map_err(|e| skipped.push(e)).ok()
        }
        let soil = image_entry(&dir, "soil.img")?;
        let grass = keep(&mut skipped, image_entry(&dir, "grass.img"));
        let sky = keep(&mut skipped, image_entry(&dir, "gradient.img"));
        let back = keep(
            &mut skipped,
            sprite_entry(&dir, "back.spr", SprClass::Plain),
        );
        let debris = keep(
            &mut skipped,
            sprite_entry(&dir, "debris.spr", SprClass::Unpacked),
        );
        let mut objects = Vec::new();
        for entry in dir.entries() {
            let lower = entry.name.to_ascii_lowercase();
            if !lower.ends_with(".img") || FIXED_LEVEL_IMAGES.contains(&lower.as_str()) {
                continue;
            }
            if let Some(image) = keep(
                &mut skipped,
                decode_image(entry.data).map_err(|e| format!("{}: {e}", entry.name)),
            ) {
                objects.push((lower.trim_end_matches(".img").to_owned(), image));
            }
        }
        objects.sort_by(|a, b| a.0.cmp(&b.0));
        let (waves, fill) =
            match read_archive(source, &format!("Data/Water/{water_folder}/Water.dir")).and_then(
                |bytes| {
                    let dir = Directory::parse(&bytes).map_err(|e| format!("Water.dir: {e}"))?;
                    Ok((
                        sprite_entry(&dir, r"layer\layer.spr", SprClass::Plain),
                        image_entry(&dir, "fill.img"),
                    ))
                },
            ) {
                Ok((waves, fill)) => (keep(&mut skipped, waves), keep(&mut skipped, fill)),
                Err(error) => {
                    skipped.push(error);
                    (None, None)
                }
            };
        Ok(Self {
            key: kebab(folder),
            soil,
            grass,
            sky,
            back,
            debris,
            waves,
            fill,
            objects,
            skipped,
        })
    }
}

/// Everything the battlefield draws for one theme.
#[derive(Clone, Debug)]
pub struct DioramaArt {
    pub gfx: std::sync::Arc<GfxArt>,
    pub theme: ThemeArt,
}

impl DioramaArt {
    /// Load `Gfx.dir` and the theme whose key or `Data/LEVEL` folder is
    /// `theme`, with the water colour [`water_for`] gives it.
    pub fn load(source: &dyn AssetSource, theme: &str) -> Result<Self, String> {
        let gfx = std::sync::Arc::new(GfxArt::load(source)?);
        let theme = ThemeArt::load(source, theme, water_for(&kebab(theme)))?;
        Ok(Self { gfx, theme })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(left: i32, top: i32, width: u32, height: u32, value: u8) -> RawFrame {
        RawFrame {
            left,
            top,
            width,
            height,
            rgba: vec![value; (width * height * 4) as usize],
        }
    }

    #[test]
    fn compact_indices_are_one_based_and_zero_is_clear() {
        let triplets = [10, 20, 30, 40, 50, 60];
        assert_eq!(
            compact_rgba(&[0, 1, 2], &triplets).unwrap(),
            vec![0, 0, 0, 0, 10, 20, 30, 255, 40, 50, 60, 255]
        );
        assert!(compact_rgba(&[3], &triplets).is_err());
    }

    #[test]
    fn frames_share_the_union_cell_and_anchor() {
        let raw = RawSheet {
            frames: vec![
                frame(-4, -6, 4, 3, 7),
                empty_frame(0, 0),
                frame(-2, -5, 4, 6, 9),
            ],
            box_size: (8, 12),
            flags: 2,
        };
        let sheet = raw.normalise().unwrap();
        assert_eq!(sheet.cell, (6, 7));
        assert_eq!(sheet.anchor, (8, 12));
        assert!(sheet.ping_pong);
        assert_eq!(sheet.columns, 3);
        assert_eq!((sheet.atlas.width, sheet.atlas.height), (18, 7));
        assert_eq!(
            sheet.frames[0],
            SpriteFrame {
                x: 0,
                y: 0,
                w: 4,
                h: 3
            }
        );
        assert_eq!(sheet.frames[1].w, 0);
        assert_eq!(
            sheet.frames[2],
            SpriteFrame {
                x: 2,
                y: 1,
                w: 4,
                h: 6
            }
        );
        // Frame 2's first pixel sits at cell 2 + (2, 1).
        let at = (18 + 12 + 2) * 4;
        assert_eq!(sheet.atlas.pixels[at], 9);
        assert_eq!(sheet.atlas.pixels[at - 4], 0);
        assert_eq!(sheet.cell_origin(2), (12, 0));
    }

    #[test]
    fn wide_sheets_wrap_into_rows() {
        let raw = RawSheet {
            frames: (0..5).map(|_| frame(0, 0, 1500, 2, 1)).collect(),
            box_size: (0, 0),
            flags: 0,
        };
        let sheet = raw.normalise().unwrap();
        assert_eq!(sheet.columns, 2);
        assert_eq!((sheet.atlas.width, sheet.atlas.height), (3000, 6));
        assert_eq!(sheet.cell_origin(3), (1500, 2));
        assert!(
            RawSheet {
                frames: vec![empty_frame(0, 0)],
                box_size: (0, 0),
                flags: 0
            }
            .normalise()
            .is_err()
        );
    }

    #[test]
    fn frame_timing_loops_holds_and_ping_pongs() {
        let mut sheet = RawSheet {
            frames: (0..4).map(|_| frame(0, 0, 1, 1, 1)).collect(),
            box_size: (0, 0),
            flags: 0,
        }
        .normalise()
        .unwrap();
        assert_eq!(sheet.frame_at(5, true), 1);
        assert_eq!(sheet.frame_at(5, false), 3);
        assert_eq!(sheet.play_ticks(), 4);
        sheet.ping_pong = true;
        let played: Vec<_> = (0..8).map(|t| sheet.frame_at(t, true)).collect();
        assert_eq!(played, [0, 1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(sheet.play_ticks(), 8);
    }

    #[test]
    fn themes_skip_disabled_folders_and_pair_water() {
        let themes = themes_from_paths([
            "Data/LEVEL/CHEESE/LEVEL.DIR",
            "Data/LEVEL/-HELL/LEVEL.DIR",
            "Data/LEVEL/HELL/LEVEL.DIR",
            "Data/LEVEL/NEW WORLD/LEVEL.DIR",
            "Data/LEVEL/SNOW/FRICTION.TXT",
            "Data/Water/Blue/Water.dir",
            "Data/Water/Red/Water.dir",
            "Data/Gfx/Gfx.dir",
        ]);
        let summary: Vec<_> = themes
            .iter()
            .map(|t| {
                (
                    t.key.as_str(),
                    t.label.as_str(),
                    t.folder.as_str(),
                    t.water_folder.as_str(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("cheese", "Cheese", "CHEESE", "Blue"),
                ("hell", "Hell", "HELL", "Red"),
                ("new-world", "New World", "NEW WORLD", "Blue"),
            ]
        );
        // Snow wants purple; with no purple water it falls back to blue.
        let snow = themes_from_paths(["data/level/Snow/level.dir", "data/water/Blue/water.dir"]);
        assert_eq!(
            (snow[0].water.as_str(), snow[0].water_folder.as_str()),
            ("blue", "Blue")
        );
        assert_eq!(water_for("snow"), "purple");
        assert_eq!(water_for("mystery"), "blue");
    }

    /// `W2_MENU_ART_ROOT=/path/to/game cargo test --profile ci -p w2-client
    /// --lib menu_art::sprites -- --ignored --nocapture`
    #[test]
    #[ignore = "needs an original install in W2_MENU_ART_ROOT"]
    fn loads_every_theme_from_an_install() {
        let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
        let source = NativeDirectory::open(root).unwrap();
        let started = std::time::Instant::now();
        let gfx = GfxArt::load(&source).unwrap();
        println!("Gfx.dir: {:?}", started.elapsed());
        for (name, sheet) in gfx.anims.iter().chain(&gfx.fx) {
            println!(
                "  {name}: {} frames, cell {:?}, anchor {:?}, ping-pong {}",
                sheet.frame_count(),
                sheet.cell,
                sheet.anchor,
                sheet.ping_pong
            );
        }
        assert!(gfx.skipped.is_empty(), "{:?}", gfx.skipped);
        assert_eq!(gfx.anims.len(), WORM_ANIMS.len());
        let themes = list_themes(&source);
        assert!(!themes.is_empty());
        for theme in &themes {
            let started = std::time::Instant::now();
            let art = ThemeArt::load(&source, &theme.folder, &theme.water_folder).unwrap();
            let size = |image: &Option<Rgba>| image.as_ref().map(|i| (i.width, i.height));
            let cell = |sheet: &Option<Sheet>| sheet.as_ref().map(|s| (s.frame_count(), s.cell));
            println!(
                "{} ({}, {} water) {:?}: soil {:?} grass {:?} sky {:?} back {:?} debris {:?} waves {:?} fill {:?}, {} objects, skipped {:?}",
                theme.key,
                theme.folder,
                theme.water_folder,
                started.elapsed(),
                (art.soil.width, art.soil.height),
                size(&art.grass),
                size(&art.sky),
                cell(&art.back),
                cell(&art.debris),
                cell(&art.waves),
                size(&art.fill),
                art.objects.len(),
                art.skipped
            );
        }
        let started = std::time::Instant::now();
        let art = DioramaArt::load(&source, "cheese").unwrap();
        println!("DioramaArt cheese: {:?}", started.elapsed());
        assert_eq!(art.theme.waves.as_ref().map(Sheet::frame_count), Some(12));
    }
}
