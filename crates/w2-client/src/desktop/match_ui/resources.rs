//! Actual42c830 icon registrations, not labels converted to guessed filenames.
//! The existing archive/IMG/palette/zero-skip readers own decoding. Preparation
//! borrows the SAME bounded archive used by normal Start and rematch.
use crate::StringErr;
use crate::indexed_preview::decode_indexed_preview;
use crate::preview::PreviewImage;
use crate::sprite_preview::{SpritePreview, SpritePreviewError, decode_sprite_preview};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use w2_formats::{archive::Directory, game_weapon_dispatch::GameWeaponId, image::ImageRecord};

mod clock_fonts;
mod replay_animation;

const MAX_ICON_SIDE: u16 = 128;
const MAX_ICON_BYTES: usize = 64 * 1024;
//Two retained images for each of48 registrations; neither variant may evade
//the cumulative decoded cache bound. The previous48-image budget was4MiB.
const MAX_ALL_ICON_BYTES: usize = 8 * 1024 * 1024;

/// Original42c830 stores lo/hi images under physical ID, including selectors
/// with no ordinary normal-client stock. Loading art never admits a weapon.
const ICONS: [(u32, &str); 48] = [
    (41, "cow.img"),
    (4, "pigeon.img"),
    (33, "sbanana.img"),
    (21, "airstrke.img"),
    (22, "homestrk.img"),
    (7, "banana.img"),
    (14, "dragball.img"),
    (8, "hcluster.img"),
    (18, "mine.img"),
    (12, "minigun.img"),
    (39, "shpstrke.img"),
    (36, "mbbomb.img"),
    (47, "nuke.img"),
    (35, "tamborin.img"),
    (27, "girder.img"),
    (38, "mingvase.img"),
    (43, "clone.img"),
    (40, "carpet.img"),
    (48, "bullet.img"),
    (34, "hgrenade.img"),
    (44, "donkey.img"),
    (42, "oldwoman.img"),
    (24, "postal.img"),
    (23, "firestrk.img"),
    (3, "mortar.img"),
    (20, "sprsheep.img"),
    (17, "dynamite.img"),
    (30, "bungee.img"),
    (16, "prod.img"),
    (31, "parachut.img"),
    (10, "handgun.img"),
    (45, "skipgo.img"),
    (46, "surender.img"),
    (28, "baseball.img"),
    (1, "bazooka.img"),
    (6, "cluster.img"),
    (26, "drill.img"),
    (13, "firepnch.img"),
    (5, "grenade.img"),
    (2, "hmissile.img"),
    (15, "kamikaze.img"),
    (37, "petrolbm.img"),
    (29, "rope.img"),
    (9, "shotgun.img"),
    (32, "teleport.img"),
    (11, "uzi.img"),
    (25, "blwtorch.img"),
    (19, "sheep.img"),
];

pub(super) const REPLAY_BORDERS: [(u32, &str); 4] = [
    (9, r"data\spr\tvtop.spr"),
    (10, r"data\spr\tvbottom.spr"),
    (11, r"data\spr\tvleft.spr"),
    (12, r"data\spr\tvright.spr"),
];
//Cached4496e0 registration at stack+30/+34/+38 is exactly13/tvhigh/0.
pub(super) const REPLAY_HIGHLIGHT: (u32, &str) = (13, r"data\spr\tvhigh.spr");
//Complete4496e0 row79:602/replay.spr/flags0, original group1.
pub(super) const REPLAY_ANIMATION: (u32, &str) = (602, r"data\spr\replay.spr");

struct ReplayBorder {
    sprite: SpritePreview,
    digest: [u8; 32],
}

struct Icon {
    image: PreviewImage,
    digest: [u8; 32],
}

/// Optional original LO/HI icon data. Missing/corrupt art cannot
/// replace the normal owner's inventory, make stock available or fail a match.
pub(crate) struct MatchUiArt {
    clock_fonts: clock_fonts::ClockFonts,
    icons: [Option<Icon>; 49],
    diagnostics: [Option<String>; 49],
    icons_lo: [Option<Icon>; 49],
    lo_diagnostics: [Option<String>; 49],
    wind: [Option<Icon>; 2],
    wind_diagnostics: [Option<String>; 2],
    replay_borders: [Option<ReplayBorder>; 5],
    replay_border_diagnostics: [Option<String>; 5],
    replay_animation: Option<replay_animation::ReplayAnimation>,
    replay_animation_diagnostic: Option<String>,
}

impl MatchUiArt {
    pub(crate) fn prepare(directory: &Directory<'_>) -> Arc<Self> {
        let mut result = Self {
            clock_fonts: clock_fonts::ClockFonts::prepare(directory),
            icons: core::array::from_fn(|_| None),
            diagnostics: core::array::from_fn(|_| None),
            icons_lo: core::array::from_fn(|_| None),
            lo_diagnostics: core::array::from_fn(|_| None),
            wind: core::array::from_fn(|_| None),
            wind_diagnostics: core::array::from_fn(|_| None),
            replay_borders: core::array::from_fn(|_| None),
            replay_border_diagnostics: core::array::from_fn(|_| None),
            replay_animation: None,
            replay_animation_diagnostic: None,
        };
        let mut bytes = 0usize;
        //Keep legacy HI admission/diagnostics independent of optional LO art.
        //Complete42c830 storesLO at+28+physical*8 andHI at+2c+physical*8.
        for (highlighted, variant) in [(true, "hi"), (false, "lo")] {
            for (raw, name) in ICONS {
                let path = format!(r"data\icons\{variant}\{name}");
                let loaded = (|| {
                    let entry = directory.get(&path).ok_or("missing original icon")?;
                    if entry.data.len() > MAX_ICON_BYTES {
                        return Err("oversized original icon".to_owned());
                    }
                    let image = ImageRecord::parse(entry.data).string_err()?;
                    if image.width > MAX_ICON_SIDE || image.height > MAX_ICON_SIDE {
                        return Err("original icon exceeds128-pixel bounds".to_owned());
                    }
                    let image = decode_indexed_preview(&image).string_err()?;
                    if bytes + image.rgba.len() > MAX_ALL_ICON_BYTES {
                        return Err("original icons exceed eight MiB".to_owned());
                    }
                    let digest = Sha256::digest(entry.data).into();
                    Ok(Icon { image, digest })
                })();
                match loaded {
                    Ok(icon) => {
                        bytes += icon.image.rgba.len();
                        if highlighted {
                            result.icons[raw as usize] = Some(icon);
                        } else {
                            result.icons_lo[raw as usize] = Some(icon);
                        }
                    }
                    Err(error) => {
                        let diagnostic = Some(format!("{path}: {error}"));
                        if highlighted {
                            result.diagnostics[raw as usize] = diagnostic;
                        } else {
                            result.lo_diagnostics[raw as usize] = diagnostic;
                        }
                    }
                }
            }
        }
        //42c830 binds these exact names to1b0/1b4 and allocates the151x17
        //gauge canvas. Reuse this already-parsed normal archive, not a loader.
        for (index, name) in [r"data\img\windl.img", r"data\img\windr.img"]
            .into_iter()
            .enumerate()
        {
            let loaded = (|| {
                let entry = directory.get(name).ok_or("missing original wind artwork")?;
                if entry.data.len() > MAX_ICON_BYTES {
                    return Err("oversized original wind artwork".to_owned());
                }
                let image = ImageRecord::parse(entry.data).string_err()?;
                if image.width > 256 || image.height > 64 {
                    return Err("original wind artwork exceeds bounded256x64 extent".to_owned());
                }
                let image = decode_indexed_preview(&image).string_err()?;
                Ok(Icon {
                    image,
                    digest: Sha256::digest(entry.data).into(),
                })
            })();
            match loaded {
                Ok(image) => result.wind[index] = Some(image),
                Err(error) => result.wind_diagnostics[index] = Some(format!("{name}: {error}")),
            }
        }
        //Exact cached4496e0 head(96B) binds these four rows and flags0;
        //same saved string inventory resolves their names.428220 draws phase0.
        //Completecached546 also binds13/tvhigh/flags0. The independent
        //complete4496e0 row79 binds602 below, never a602/8 alias.
        let mut border_bytes = 0usize;
        for (index, (_, name)) in REPLAY_BORDERS
            .into_iter()
            .chain([REPLAY_HIGHLIGHT])
            .enumerate()
        {
            let loaded = (|| {
                let entry = directory
                    .get(name)
                    .ok_or("missing original replay border")?;
                if entry.data.len() > 4 * 1024 * 1024 {
                    return Err("original replay border exceeds four MiB".to_owned());
                }
                let sprite = match decode_sprite_preview(entry.data) {
                    Ok(sprite) => sprite,
                    //40cac5 returns without drawing a nonpositive source frame.
                    Err(
                        SpritePreviewError::NonPositiveDimensions { .. }
                        | SpritePreviewError::EmptyDraw,
                    ) => return Ok(None),
                    Err(error) => return Err(error.to_string()),
                };
                if sprite.image.width > 1024
                    || sprite.image.height > 768
                    || border_bytes + sprite.image.rgba.len() > 8 * 1024 * 1024
                {
                    return Err(
                        "original replay border exceeds the bounded presentation cache".to_owned(),
                    );
                }
                Ok(Some(ReplayBorder {
                    sprite,
                    digest: Sha256::digest(entry.data).into(),
                }))
            })();
            match loaded {
                Ok(Some(border)) => {
                    border_bytes += border.sprite.image.rgba.len();
                    result.replay_borders[index] = Some(border);
                }
                Ok(None) => {}
                Err(error) => {
                    result.replay_border_diagnostics[index] = Some(format!("{name}: {error}"))
                }
            }
        }
        match directory.get(REPLAY_ANIMATION.1) {
            Some(entry) => match replay_animation::ReplayAnimation::prepare(entry.data) {
                Ok(animation) => result.replay_animation = Some(animation),
                Err(error) => {
                    result.replay_animation_diagnostic =
                        Some(format!("{}: {error}", REPLAY_ANIMATION.1))
                }
            },
            None => {
                result.replay_animation_diagnostic = Some(format!(
                    "{}: missing original animated replay artwork",
                    REPLAY_ANIMATION.1
                ))
            }
        }
        Arc::new(result)
    }

    pub(crate) fn icon(&self, weapon: GameWeaponId) -> Option<(&PreviewImage, [u8; 32])> {
        let icon = self.icons[weapon.index()].as_ref()?;
        Some((&icon.image, icon.digest))
    }

    ///453db0 uses variant0=LO orvariant1=HI after the command owner supplies
    ///its actual hover state; nonzero delay forcesvariant0 at the consumer.
    ///The legacy icon() getter intentionally retains its existing HI behavior.
    pub(crate) fn icon_variant(
        &self,
        weapon: GameWeaponId,
        highlighted: bool,
    ) -> Option<(&PreviewImage, [u8; 32])> {
        let icon = if highlighted {
            self.icons[weapon.index()].as_ref()
        } else {
            self.icons_lo[weapon.index()].as_ref()
        }?;
        Some((&icon.image, icon.digest))
    }

    pub(crate) fn clock_font(&self, selector: u8) -> Option<&super::BitmapFont> {
        self.clock_fonts.font(selector)
    }

    pub(crate) fn clock_font_diagnostic(&self, selector: u8) -> Option<&str> {
        self.clock_fonts.diagnostic(selector)
    }

    pub(super) fn wind(&self, right: bool) -> Option<(&PreviewImage, [u8; 32])> {
        let icon = self.wind[usize::from(right)].as_ref()?;
        Some((&icon.image, icon.digest))
    }

    pub(super) fn wind_diagnostic(&self, right: bool) -> Option<&str> {
        self.wind_diagnostics[usize::from(right)].as_deref()
    }

    pub(super) fn replay_border(&self, index: usize) -> Option<(&SpritePreview, [u8; 32])> {
        let border = self.replay_borders.get(index)?.as_ref()?;
        Some((&border.sprite, border.digest))
    }

    pub(super) fn replay_border_diagnostic(&self, index: usize) -> Option<&str> {
        self.replay_border_diagnostics.get(index)?.as_deref()
    }

    pub(super) fn replay_animation(
        &self,
        phase: u32,
    ) -> Result<Option<(&SpritePreview, [u8; 32])>, String> {
        self.replay_animation
            .as_ref()
            .map_or(Ok(None), |animation| animation.frame(phase))
    }

    pub(super) fn replay_animation_diagnostic(&self) -> Option<&str> {
        self.replay_animation_diagnostic.as_deref()
    }

    pub(crate) fn diagnostic(&self, weapon: GameWeaponId) -> Option<&str> {
        self.diagnostics[weapon.index()].as_deref()
    }
}
