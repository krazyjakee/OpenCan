//! Selected Level/Water records for the normal scene, prepared before ticks.
//!
//! `4403e0` uses two different SPR readers: Back and Layer use the alternate
//! plain-row class; Debris uses the ordinary theme profile. Keep their checked
//! source records rather than interpreting either as a worm sprite.

use super::colors::SceneColors;
use crate::StringErr;
use crate::terrain_source::TerrainArchivePaths;
use sha2::{Digest, Sha256};
use std::{fmt, sync::Arc};
use w2_assets::theme_catalog::{MAX_THEME_ARCHIVE_BYTES, MAX_THEME_ENTRIES};
use w2_assets::{AssetData, AssetPath, AssetSource};
use w2_formats::archive::Directory;
use w2_formats::image::{ImageDepth, ImageRecord};
use w2_formats::landscape::LandscapeRecord;
use w2_formats::ordinary_theme_sprite::OrdinaryThemeSprite;
use w2_formats::sprite::{SpriteEnvelope, SpriteProfile};
use w2_formats::sprite_layout::SpriteLayout;
use w2_formats::theme_sprite::PlainThemeSprite;

///Complete44d990/query232 registers these in group2 with empty prefix,
///from the selected Water archive. They are not4496e0's Gfx registrations.
pub(in crate::hotseat_match) const EMISSION_SPRITES: [(u32, &str); 4] = [
    (0x29a, "bubble1.spr"),
    (0x29b, "bubble2.spr"),
    (0x29c, "bubble3.spr"),
    (0x29d, "bubble4.spr"),
];

#[derive(Clone)]
pub(in crate::hotseat_match) struct SceneEffectSprite {
    pub(in crate::hotseat_match) resource: u32,
    pub(in crate::hotseat_match) bytes: Arc<[u8]>,
    pub(in crate::hotseat_match) profile: SpriteProfile,
}

#[derive(Clone)]
pub(in crate::hotseat_match) struct ThemeSceneRecords {
    pub(super) gradient: Arc<[u8]>,
    pub(super) background: Arc<[u8]>,
    pub(super) debris: Arc<[u8]>,
    pub(super) debris_profile: SpriteProfile,
    pub(super) layer: Arc<[u8]>,
    pub(super) fill: Arc<[u8]>,
    pub(super) colors: SceneColors,
    pub(in crate::hotseat_match) device_prefix:
        Result<super::palette_prefix::DevicePalettePrefix, String>,
    pub(super) archive_digests: [[u8; 32]; 2],
    pub(in crate::hotseat_match) effects: Vec<SceneEffectSprite>,
}

impl fmt::Debug for ThemeSceneRecords {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Diagnostics retain bounded metadata, never original resource bytes.
        formatter
            .debug_struct("ThemeSceneRecords")
            .field("gradient_bytes", &self.gradient.len())
            .field("background_bytes", &self.background.len())
            .field("debris_bytes", &self.debris.len())
            .field("debris_profile", &self.debris_profile)
            .field("layer_bytes", &self.layer.len())
            .field("fill_bytes", &self.fill.len())
            .field("gradient_colors", &self.colors.gradient.len())
            .field("effect_count", &self.effects.len())
            .field(
                "fill_color_is_global",
                &matches!(
                    self.colors.fill,
                    super::colors::ScenePixelColor::GlobalIndex(_)
                ),
            )
            .field("outside_color", &SceneColors::OUTSIDE)
            .field("archive_digests", &self.archive_digests())
            .finish_non_exhaustive()
    }
}

impl ThemeSceneRecords {
    ///The actual normal Start supplies its SAME already-parsed Gfx directory.
    ///Prefix failure does not invent device indices: raw positive pixels keep
    ///their diagnostic while independent compact RGB records stay available.
    pub(in crate::hotseat_match) fn prepare_with_graphics(
        source: &dyn AssetSource,
        paths: &TerrainArchivePaths,
        graphics: &Directory<'_>,
        landscape: &LandscapeRecord<'_>,
        archives: &mut crate::hotseat_match::resources::archives::Archives,
    ) -> Result<Self, String> {
        Self::prepare_inner(source, paths, Some((graphics, landscape)), archives)
    }

    pub(in crate::hotseat_match) fn archive_digests(&self) -> [[u8; 32]; 2] {
        self.archive_digests
    }

    fn prepare_inner(
        source: &dyn AssetSource,
        paths: &TerrainArchivePaths,
        context: Option<(&Directory<'_>, &LandscapeRecord<'_>)>,
        archives: &mut crate::hotseat_match::resources::archives::Archives,
    ) -> Result<Self, String> {
        let level = read_archive(source, &paths.level)?;
        let water = read_archive(source, &paths.water)?;
        let level_checked = archives
            .parse(&level)
            .map_err(|e| format!("{}: {e}", level.info.path))?;
        let water_checked = archives
            .parse(&water)
            .map_err(|e| format!("{}: {e}", water.info.path))?;
        let level_directory = level_checked.view();
        let water_directory = water_checked.view();
        for (directory, asset) in [(&level_directory, &level), (&water_directory, &water)] {
            if directory.entries().len() > MAX_THEME_ENTRIES {
                return Err(format!(
                    "{} exceeds the bounded theme entry count.",
                    asset.info.path
                ));
            }
        }
        let gradient = entry(&level_directory, &paths.level, "gradient.img")?;
        let background = entry(&level_directory, &paths.level, "back.spr")?;
        let debris = entry(&level_directory, &paths.level, "debris.spr")?;
        let layer = entry(&water_directory, &paths.water, r"layer\layer.spr")?;
        let fill = entry(&water_directory, &paths.water, "fill.img")?;
        let mut effects = Vec::with_capacity(EMISSION_SPRITES.len());
        for (resource, name) in EMISSION_SPRITES {
            //449120 registers only an entry actually present in this archive.
            //A missing theme handle is not a Gfx alias or a guessed filename.
            let Some(entry) = water_directory.get(name) else {
                continue;
            };
            let profile =
                ordinary_profile(entry.data).map_err(|error| format!("{name}: {error}"))?;
            effects.push(SceneEffectSprite {
                resource,
                bytes: Arc::from(entry.data),
                profile,
            });
        }

        let gradient_image =
            ImageRecord::parse(gradient).map_err(|error| format!("gradient.img: {error}"))?;
        let fill_image = ImageRecord::parse(fill).map_err(|error| format!("fill.img: {error}"))?;
        for (image, name) in [(&gradient_image, "gradient.img"), (&fill_image, "fill.img")] {
            if image.depth != ImageDepth::Indexed8 || image.width == 0 || image.height == 0 {
                return Err(format!("{name} requires a nonempty indexed theme image."));
            }
        }
        let colors = SceneColors::prepare(&fill_image, &gradient_image)?;
        for (bytes, name) in [(background, "back.spr"), (layer, r"layer\layer.spr")] {
            let sprite =
                PlainThemeSprite::parse(bytes).map_err(|error| format!("{name}: {error}"))?;
            if sprite.aggregate().frame_count == 0 {
                return Err(format!("{name} has no plain theme frames."));
            }
        }
        // The existing catalogue admits strict ordinary packed80 and the
        // separately recovered ordinary unpacked80 profile for Level debris.
        // Keep that choice explicit for the renderer's matching decoder.
        let (debris_profile, debris_frames) = match SpriteEnvelope::parse(debris) {
            Ok(envelope) => {
                let layout = SpriteLayout::parse(&envelope)
                    .map_err(|error| format!("debris.spr: {error}"))?;
                (SpriteProfile::Packed80, layout.aggregate().frame_count)
            }
            Err(_) => {
                let sprite = OrdinaryThemeSprite::parse(debris)
                    .map_err(|error| format!("debris.spr: {error}"))?;
                (
                    SpriteProfile::ThemeUnpacked80,
                    sprite.layout().aggregate().frame_count,
                )
            }
        };
        if debris_frames == 0 {
            return Err("debris.spr has no ordinary theme frames.".to_owned());
        }
        let device_prefix = match context {
            Some((graphics, landscape)) => {
                super::palette_prefix::DevicePalettePrefix::prepare_scene(
                    graphics,
                    &level_directory,
                    &water_directory,
                    landscape,
                    super::registration::GRAPHICS,
                )
            }
            None => Err("The original scene registration context is unavailable.".to_owned()),
        };
        Ok(Self {
            gradient: Arc::from(gradient),
            background: Arc::from(background),
            debris: Arc::from(debris),
            debris_profile,
            layer: Arc::from(layer),
            fill: Arc::from(fill),
            colors,
            device_prefix,
            effects,
            archive_digests: [
                Sha256::digest(&level.bytes).into(),
                Sha256::digest(&water.bytes).into(),
            ],
        })
    }
}

fn ordinary_profile(bytes: &[u8]) -> Result<SpriteProfile, String> {
    if SpriteEnvelope::parse_with_profile(bytes, SpriteProfile::ThemeUnpacked32).is_ok() {
        OrdinaryThemeSprite::parse_with_profile(bytes, SpriteProfile::ThemeUnpacked32)
            .string_err()?;
        return Ok(SpriteProfile::ThemeUnpacked32);
    }
    for profile in [SpriteProfile::Packed80, SpriteProfile::ThemePacked32] {
        if let Ok(envelope) = SpriteEnvelope::parse_with_profile(bytes, profile) {
            SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
            return Ok(profile);
        }
    }
    OrdinaryThemeSprite::parse(bytes).string_err()?;
    Ok(SpriteProfile::ThemeUnpacked80)
}

fn read_archive(source: &dyn AssetSource, path: &AssetPath) -> Result<AssetData, String> {
    let asset = source.read(path.as_str()).string_err()?;
    if asset.bytes.len() > MAX_THEME_ARCHIVE_BYTES
        || asset.info.bytes > MAX_THEME_ARCHIVE_BYTES as u64
    {
        return Err(format!(
            "{} exceeds the bounded theme archive size.",
            path.as_str()
        ));
    }
    let actual = AssetPath::parse(&asset.info.path).string_err()?;
    if actual.case_key() != path.case_key() || asset.info.bytes != asset.bytes.len() as u64 {
        return Err(format!(
            "{} changed during theme preparation.",
            path.as_str()
        ));
    }
    Ok(asset)
}

fn entry<'a>(
    directory: &Directory<'a>,
    archive: &AssetPath,
    name: &str,
) -> Result<&'a [u8], String> {
    directory
        .get(name)
        .map(|entry| entry.data)
        .ok_or_else(|| format!("{} is missing {name}.", archive.as_str()))
}

#[cfg(test)]
pub(super) mod tests;
