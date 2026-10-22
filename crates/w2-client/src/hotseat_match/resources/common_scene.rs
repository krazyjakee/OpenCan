//! Common scene registrations and checked metadata prepared before normal Start.
//! Resource numbers are original registration facts, never filename guesses.

use super::*;
use crate::StringErr;
use w2_sim::provider_phase::ProviderPhaseEntry;

pub(in crate::hotseat_match) const BODY_SPRITES: &[(u32, &str)] = &[
    (0x1d7, r"data\spr\missile.spr"),
    (0x1e2, r"data\spr\grenade.spr"),
];

//4496e0 rows for the other ordinary bodies (42cde0 +94/+148), prepared
//only for offered weapons. Ordered so each weapon's rows are one slice.
const BODY_ART_SPRITES: &[(u32, &str)] = &[
    (0x1dd, r"data\spr\hmissil2.spr"),
    (0x1e6, r"data\spr\mortar.spr"),
    (0x1e8, r"data\spr\clustlet.spr"),
    (0x1e7, r"data\spr\cluster.spr"),
    (0x1e9, r"data\spr\hcluster.spr"),
    (0x1ea, r"data\spr\hclustlt.spr"),
    (0x1eb, r"data\spr\banana.spr"),
    (0x1ed, r"data\spr\petrolbm.spr"),
    (0x1ce, r"data\spr\pigeonr0.spr"),
    (0x1cf, r"data\spr\pigeonr1.spr"),
    (0x1d0, r"data\spr\pigeonr2.spr"),
    (0x1d1, r"data\spr\pigeonr3.spr"),
];

//44d990 Water rows that 404130 selects for those bodies when wet. Hcluster's
//child (0x1ea) has no Water row and keeps its Gfx record.
pub(in crate::hotseat_match) const BODY_ART_WATER_SPRITES: &[(u32, &str)] = &[
    (0x225, "hmissil2.spr"),
    (0x22e, "mortar.spr"),
    (0x230, "clustlet.spr"),
    (0x22f, "cluster.spr"),
    (0x231, "hcluster.spr"),
    (0x233, "banana.spr"),
    (0x235, "petrolbm.spr"),
    (0x21b, "pigeonr0.spr"),
    (0x21c, "pigeonr1.spr"),
    (0x21d, "pigeonr2.spr"),
    (0x21e, "pigeonr3.spr"),
];

/// The Gfx rows an offered weapon's ordinary bodies draw beyond [`BODY_SPRITES`].
pub(in crate::hotseat_match) fn body_art_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        2 => &BODY_ART_SPRITES[..1],
        3 => &BODY_ART_SPRITES[1..3],
        6 => &BODY_ART_SPRITES[2..4],
        8 => &BODY_ART_SPRITES[4..6],
        7 | 33 => &BODY_ART_SPRITES[6..7],
        37 => &BODY_ART_SPRITES[7..8],
        4 => &BODY_ART_SPRITES[8..],
        _ => &[],
    }
}

/// The Water rows matching [`body_art_sprite_bindings`].
pub(in crate::hotseat_match) fn body_art_water_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        2 => &BODY_ART_WATER_SPRITES[..1],
        3 => &BODY_ART_WATER_SPRITES[1..3],
        6 => &BODY_ART_WATER_SPRITES[2..4],
        8 => &BODY_ART_WATER_SPRITES[4..5],
        7 | 33 => &BODY_ART_WATER_SPRITES[5..6],
        37 => &BODY_ART_WATER_SPRITES[6..7],
        4 => &BODY_ART_WATER_SPRITES[7..],
        _ => &[],
    }
}

//4496e0 rows consumed by45c220/45c470 and their existing410ca0 children.
pub(in crate::hotseat_match) const EFFECT_SPRITES: &[(u32, &str)] = &[
    (0x251, r"data\spr\flame1.spr"),
    (0x275, r"data\spr\hexhaust.spr"),
    (0x27b, r"data\spr\smklt25.spr"),
    (0x27c, r"data\spr\smklt50.spr"),
    (0x27d, r"data\spr\smklt75.spr"),
    (0x27f, r"data\spr\smkdrk20.spr"),
    (0x280, r"data\spr\smkdrk30.spr"),
    (0x281, r"data\spr\smkdrk40.spr"),
    (0x28d, r"data\spr\circle25.spr"),
    (0x28e, r"data\spr\circle50.spr"),
    (0x28f, r"data\spr\circle75.spr"),
    (0x290, r"data\spr\circl100.spr"),
    (0x291, r"data\spr\uzihit.spr"),
    //423b70's ejected cases (FirearmPrelude::puff_resource).
    (0x292, r"data\spr\uzicase.spr"),
    (0x295, r"data\spr\shothit.spr"),
    (0x296, r"data\spr\shotcase.spr"),
    (0x297, r"data\spr\wormhit1.spr"),
    (0x298, r"data\spr\wormhit2.spr"),
    (0x299, r"data\spr\skdsmoke.spr"),
];

pub(in crate::hotseat_match) const WATER_SPRITES: &[(u32, &str)] = &[
    (0x11, "wdrown.spr"),
    (0x221, "missile.spr"),
    (0x22a, "grenade.spr"),
];

//44d990 selected-Water registrations used by existing45c120 scene children.
pub(in crate::hotseat_match) const BUBBLE_SPRITES: &[(u32, &str)] = &[
    (0x29a, "bubble1.spr"),
    (0x29b, "bubble2.spr"),
    (0x29c, "bubble3.spr"),
    (0x29d, "bubble4.spr"),
];

//4496e0 registers every team colour in each of the three42c435 damage bands.
const GRAVE_SPRITES: &[(u32, &str)] = &[
    (0x23f, r"data\spr\crossr1.spr"),
    (0x240, r"data\spr\crossb1.spr"),
    (0x241, r"data\spr\crossg1.spr"),
    (0x242, r"data\spr\crossy1.spr"),
    (0x243, r"data\spr\crossp1.spr"),
    (0x244, r"data\spr\crossc1.spr"),
    (0x245, r"data\spr\crossr2.spr"),
    (0x246, r"data\spr\crossb2.spr"),
    (0x247, r"data\spr\crossg2.spr"),
    (0x248, r"data\spr\crossy2.spr"),
    (0x249, r"data\spr\crossp2.spr"),
    (0x24a, r"data\spr\crossc2.spr"),
    (0x24b, r"data\spr\crossr3.spr"),
    (0x24c, r"data\spr\crossb3.spr"),
    (0x24d, r"data\spr\crossg3.spr"),
    (0x24e, r"data\spr\crossy3.spr"),
    (0x24f, r"data\spr\crossp3.spr"),
    (0x250, r"data\spr\crossc3.spr"),
];

impl PreparedMatchResources {
    /// The caller owns the uninstalled preparation. Every required handle is
    /// validated before constructing MatchCore or installing a runtime. Only
    /// registered grave colours are required; inactive teams need no aliases.
    pub(in crate::hotseat_match) fn prepare_common_scene(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        registered_teams: usize,
    ) -> Result<(), String> {
        if !(2..=w2_sim::hotseat_match::MAX_TEAMS).contains(&registered_teams) {
            return Err("Common scene preparation requires the admitted team count.".to_owned());
        }
        self.prepare_weapon_poses(source, selection, BODY_SPRITES)?;
        self.prepare_weapon_poses(source, selection, EFFECT_SPRITES)?;
        let graves = grave_bindings(registered_teams);
        self.prepare_weapon_poses(source, selection, &graves)?;
        self.prepare_theme_poses(source, selection, landscape, WATER_SPRITES, "Common scene")?;
        self.prepare_common_bubbles(source, selection, landscape)?;
        self.common_drowning_pose = Some(self.pose(0x11, 0)?);
        Ok(())
    }

    /// Resolve the same ordinary classes admitted by the selected scene reader.
    /// Other resource families retain their existing strict binding profiles.
    pub(in crate::hotseat_match) fn checked_sprite_profile(&self, resource: u32) -> SpriteProfile {
        BUBBLE_SPRITES
            .iter()
            .position(|&(id, _)| id == resource)
            .and_then(|index| self.common_bubble_profiles[index])
            .unwrap_or_else(|| {
                self.sprites
                    .iter()
                    .chain(&self.slope_sprites)
                    .find(|sprite| sprite.resource == resource)
                    .map(|sprite| sprite_profile_for_bytes(resource, &sprite.bytes))
                    .unwrap_or_else(|| sprite_profile(resource))
            })
    }

    fn prepare_common_bubbles(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
    ) -> Result<(), String> {
        if self.common_bubble_profiles.iter().all(Option::is_some)
            && self.contains_bindings(BUBBLE_SPRITES)
        {
            return Ok(());
        }
        let path = if self.normal_preparation {
            self.theme_archive_paths.clone()?.water
        } else {
            let loaded;
            let bytes = match landscape {
                Some(bytes) => bytes,
                None => {
                    loaded = source.read(&selection.landscape_path).string_err()?;
                    if loaded.bytes.len() > SHELL_READ_BYTES {
                        return Err(
                            "Common bubbles landscape exceeds the supported byte limit.".to_owned()
                        );
                    }
                    &loaded.bytes
                }
            };
            let terrain = TerrainSource::parse(bytes).string_err()?;
            terrain.archive_paths().string_err()?.water
        };
        let asset = source.read(path.as_str()).string_err()?;
        if asset.bytes.len() > SHELL_READ_BYTES {
            return Err(
                "Common bubbles water archive exceeds the supported byte limit.".to_owned(),
            );
        }
        let checked = self
            .preparation_archives
            .parse(&asset)
            .map_err(|error| format!("Common bubbles water archive {}: {error}", path.as_str()))?;
        let directory = checked.view();
        let mut prepared = Vec::with_capacity(BUBBLE_SPRITES.len());
        let mut profiles = [None; 4];
        let mut total = self
            .sprites
            .iter()
            .map(|sprite| sprite.bytes.len())
            .sum::<usize>();
        for (index, &(resource, name)) in BUBBLE_SPRITES.iter().enumerate() {
            let entry = directory.get(name).ok_or_else(|| {
                format!(
                    "Common bubbles water archive {} is missing {name}.",
                    path.as_str()
                )
            })?;
            let profile = ordinary_water_profile(entry.data)
                .map_err(|error| format!("Common bubbles {name}: {error}"))?;
            let envelope = SpriteEnvelope::parse_with_profile(entry.data, profile)
                .map_err(|error| format!("Common bubbles {name}: {error}"))?;
            let aggregate = SpriteLayout::parse_with_profile(&envelope, profile)
                .map_err(|error| format!("Common bubbles {name}: {error}"))?
                .aggregate();
            if aggregate.frame_count == 0 {
                return Err(format!("Common bubbles {name} has no frames."));
            }
            if let Some(existing) = self
                .sprites
                .iter()
                .find(|sprite| sprite.resource == resource)
            {
                if existing.bytes != entry.data {
                    return Err(format!(
                        "Common bubbles {name} conflicts with an existing registration."
                    ));
                }
            } else {
                total = total
                    .checked_add(entry.data.len())
                    .ok_or("Match sprite size overflow.")?;
                if total > SHELL_READ_BYTES {
                    return Err("Match sprites exceed the supported byte limit.".to_owned());
                }
                prepared.push(MatchSprite {
                    resource,
                    bytes: entry.data.to_vec(),
                });
            }
            profiles[index] = Some(profile);
        }
        // Install bytes and their checked profiles together only after all four succeed.
        self.sprites.extend(prepared);
        self.common_bubble_profiles = profiles;
        Ok(())
    }

    /// Already checked metadata only: no I/O, lookup guessing or sprite decode
    /// during the drowning entry. Provider advancement keeps its existing owner.
    pub(in crate::hotseat_match) fn common_drowning_pose(
        &self,
    ) -> Result<ProviderPhaseEntry, String> {
        self.common_drowning_pose.ok_or_else(|| {
            "The required Water wdrown.spr provider was not prepared before Start.".to_owned()
        })
    }
}

// Selected ordinary Water records keep their exact marker/count class.
pub(super) fn ordinary_water_profile(bytes: &[u8]) -> Result<SpriteProfile, String> {
    //Actual selected Yellow records retain8008/count32. Admit this explicit
    //ordinary class only here, with the same full checked frame layout.
    if SpriteEnvelope::parse_with_profile(bytes, SpriteProfile::ThemeUnpacked32).is_ok() {
        w2_formats::ordinary_theme_sprite::OrdinaryThemeSprite::parse_with_profile(
            bytes,
            SpriteProfile::ThemeUnpacked32,
        )
        .string_err()?;
        return Ok(SpriteProfile::ThemeUnpacked32);
    }
    ordinary_bubble_profile(bytes)
}

fn ordinary_bubble_profile(bytes: &[u8]) -> Result<SpriteProfile, String> {
    for profile in [SpriteProfile::Packed80, SpriteProfile::ThemePacked32] {
        if let Ok(envelope) = SpriteEnvelope::parse_with_profile(bytes, profile) {
            SpriteLayout::parse_with_profile(&envelope, profile).string_err()?;
            return Ok(profile);
        }
    }
    w2_formats::ordinary_theme_sprite::OrdinaryThemeSprite::parse(bytes).string_err()?;
    Ok(SpriteProfile::ThemeUnpacked80)
}

fn grave_bindings(registered_teams: usize) -> Vec<(u32, &'static str)> {
    GRAVE_SPRITES
        .iter()
        .copied()
        .filter(|(resource, _)| {
            ((resource - 0x23f) % w2_sim::hotseat_match::MAX_TEAMS as u32) < registered_teams as u32
        })
        .collect()
}
