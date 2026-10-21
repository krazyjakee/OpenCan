//! Original immutable scene palette, beginning with448dc0 then448bb0.
//! Borrow Start's parsed Gfx/LND and its selected Level/Water directories;
//! no palette registration, asset discovery or filesystem access occurs in ticks.
use crate::StringErr;
use crate::hotseat_match::runtime::{FontInkStyle, MAX_FONT_STYLE_BYTES};
use w2_formats::{
    archive::Directory, image::ImageRecord, landscape::LandscapeRecord,
    palette_registry::PaletteRegistry, sprite::SpriteEnvelope, theme_sprite::PlainThemeSprite,
};

//448d40+40b820 allocate1..105,106..137,138..249. Font registration
//PRECEDES448bb0, so the nine UI RGBs alone do not identify device indices.
const GROUP_ONE_RANGE: (u8, u8) = (1, 105);
const FONT_ORDER: [&str; 27] = [
    r"data\fnt\smlred1.fnt",
    r"data\fnt\smlblu1.fnt",
    r"data\fnt\smlgrn1.fnt",
    r"data\fnt\smlyel1.fnt",
    r"data\fnt\smlppl1.fnt",
    r"data\fnt\smlcyn1.fnt",
    r"data\fnt\smlwht1.fnt",
    r"data\fnt\stdred1.fnt",
    r"data\fnt\stdblu1.fnt",
    r"data\fnt\stdgrn1.fnt",
    r"data\fnt\stdyel1.fnt",
    r"data\fnt\stdppl1.fnt",
    r"data\fnt\stdcyn1.fnt",
    r"data\fnt\stdwht1.fnt",
    r"data\fnt\smlwht2.fnt",
    r"data\fnt\stdwht2.fnt",
    r"data\fnt\medred1.fnt",
    r"data\fnt\medblu1.fnt",
    r"data\fnt\medgrn1.fnt",
    r"data\fnt\medyel1.fnt",
    r"data\fnt\medppl1.fnt",
    r"data\fnt\medcyn1.fnt",
    r"data\fnt\medwht1.fnt",
    r"data\fnt\lnumred1.fnt",
    r"data\fnt\lnumwht1.fnt",
    r"data\fnt\lnumred2.fnt",
    r"data\fnt\lnumwht2.fnt",
];
const UI_COLORS: [[u8; 3]; 9] = [
    [255, 128, 128],
    [128, 128, 255],
    [128, 255, 128],
    [255, 255, 128],
    [255, 128, 255],
    [128, 255, 255],
    [0, 0, 0],
    [157, 157, 157],
    [255, 255, 255],
];

///Only actually registered slots are exposed. Exact RGB interning cannot
///replace a registered slot. Unused slots retain unknown identity; no fallback
///assigns them black or interprets a raw device byte as a local palette index.
#[derive(Clone, Debug)]
pub(in crate::hotseat_match) struct DevicePalettePrefix {
    colors: [Option<[u8; 3]>; 256],
    groups: [PaletteRegistry; 3],
    resource_groups: Vec<(u32, usize)>,
}

impl DevicePalettePrefix {
    fn group_one_prefix(directory: &Directory<'_>) -> Result<PaletteRegistry, String> {
        let mut registry = PaletteRegistry::new(GROUP_ONE_RANGE.0, GROUP_ONE_RANGE.1)
            .expect("proved ascending group1 range");
        for path in FONT_ORDER {
            let source = directory
                .get(path)
                .ok_or_else(|| format!("Palette prefix requires {path}."))?;
            if source.data.len() > MAX_FONT_STYLE_BYTES {
                return Err(format!(
                    "Palette prefix font {path} exceeds its bounded reader."
                ));
            }
            //Reuse42b150's existing full validation and transactional palette.
            //Each transient decoded style is dropped before reading the next.
            FontInkStyle::parse(source.data, &mut registry)
                .map_err(|error| format!("Palette prefix {path}: {error}"))?;
        }
        //Complete448dc0's final two449120 rows have flags0 and this prefix.
        for path in [r"data\spr\cdrom.spr", r"data\spr\phone.spr"] {
            let source = directory
                .get(path)
                .ok_or_else(|| format!("Palette prefix requires {path}."))?;
            let sprite = [
                w2_formats::sprite::SpriteProfile::Packed80,
                w2_formats::sprite::SpriteProfile::ThemeUnpacked80,
                w2_formats::sprite::SpriteProfile::ThemePacked32,
            ]
            .into_iter()
            .find_map(|profile| SpriteEnvelope::parse_with_profile(source.data, profile).ok())
            .ok_or_else(|| format!("Palette prefix {path} has no checked ordinary envelope."))?;
            for rgb in sprite.palette_triplets.as_chunks::<3>().0 {
                registry
                    .register(rgb.map(u16::from))
                    .ok_or("The checked group1 palette prefix is exhausted.")?;
            }
        }
        for rgb in UI_COLORS {
            registry
                .register(rgb.map(u16::from))
                .ok_or("The checked UI palette prefix is exhausted.")?;
        }
        Ok(registry)
    }

    fn from_groups(groups: [PaletteRegistry; 3]) -> Self {
        let mut colors = [None; 256];
        colors[0] = Some([0; 3]); //Complete40b280 clears device slot0.
        for registry in &groups {
            for &slot in registry.used_slots() {
                colors[usize::from(slot)] = registry
                    .slot_rgb(slot)
                    .map(|rgb| rgb.map(|word| word as u8));
            }
        }
        Self {
            colors,
            groups,
            resource_groups: Vec::new(),
        }
    }

    ///4403e0/4166a0/459920 use these exact streams. A resource which449120
    ///does not find contributes no palette entries. No archive filename sort,
    ///resource-ID sort, compact-index alias or rendering-time registration.
    pub(super) fn prepare_scene(
        graphics: &Directory<'_>,
        level: &Directory<'_>,
        water: &Directory<'_>,
        landscape: &LandscapeRecord<'_>,
        graphics_rows: &[(u32, &str, u32)],
    ) -> Result<Self, String> {
        let mut groups = [
            Self::group_one_prefix(graphics)?,
            PaletteRegistry::new(106, 137).expect("proved group2 range"),
            PaletteRegistry::new(138, 249).expect("proved group3 range"),
        ];
        //4166a0 lends group3 to459920's four consecutive IMG readers, then
        //loads soil and grass through that same retained group before return.
        for image in &landscape.images {
            register_image(&mut groups[2], image)?;
        }
        for name in ["soil.img", "grass.img"] {
            let bytes = level
                .get(name)
                .ok_or_else(|| format!("Scene palette requires {name}."))?
                .data;
            let image = ImageRecord::parse(bytes).map_err(|error| format!("{name}: {error}"))?;
            register_image(&mut groups[2], &image)?;
        }
        let mut resource_groups = Vec::new();
        for &(resource, name, flags) in super::registration::WATER {
            if let Some(entry) = water.get(name) {
                resource_groups.push((resource, 2));
                register_water_sprite(&mut groups[1], entry.data, flags)
                    .map_err(|error| format!("Water palette {name}: {error}"))?;
            }
        }
        for &(resource, name, flags) in graphics_rows {
            let path = format!(r"data\spr\{name}");
            if let Some(entry) = graphics.get(&path) {
                resource_groups.push((resource, 1));
                register_sprite(&mut groups[0], entry.data, flags)
                    .map_err(|error| format!("Gfx palette {path}: {error}"))?;
            }
        }
        let gradient = level
            .get("gradient.img")
            .ok_or("Scene palette requires gradient.img.")?;
        register_image(
            &mut groups[2],
            &ImageRecord::parse(gradient.data).string_err()?,
        )?;
        for (group, directory, name, flags, resource) in [
            (2, level, "back.spr", 0x200000, 2),
            (0, level, "debris.spr", 0, 6),
            (1, water, r"layer\layer.spr", 0x200000, 1),
        ] {
            let bytes = directory
                .get(name)
                .ok_or_else(|| format!("Scene palette requires {name}."))?
                .data;
            register_sprite(&mut groups[group], bytes, flags)
                .map_err(|error| format!("Scene palette {name}: {error}"))?;
            resource_groups.push((resource, group + 1));
        }
        let fill = water
            .get("fill.img")
            .ok_or("Scene palette requires fill.img.")?;
        register_image(&mut groups[1], &ImageRecord::parse(fill.data).string_err()?)?;
        let mut result = Self::from_groups(groups);
        result.resource_groups = resource_groups;
        Ok(result)
    }

    ///The actual group's completed registration, used when an eager ordinary
    ///span is remapped more than once. Global output bytes then retain their
    ///device identity instead of being decoded through a temporary local RGB.
    pub(in crate::hotseat_match) fn mapping(
        &self,
        group: usize,
        triplets: &[u8],
    ) -> Result<Vec<u8>, String> {
        let registry = self
            .groups
            .get(group.checked_sub(1).ok_or("Invalid scene palette group.")?)
            .ok_or("Invalid scene palette group.")?;
        triplets.as_chunks::<3>().0.iter().enumerate().map(|(index, rgb)| {
            let rgb = rgb.map(u16::from);
            registry.used_slots().iter().copied()
                .find(|&slot| registry.slot_rgb(slot) == Some(rgb))
                .ok_or_else(|| format!(
                    "The selected color was not registered in its original palette group. Native group{group}, compact index{}, RGB{rgb:?}.",
                    index + 1))
        }).collect()
    }

    pub(super) fn resource_group(&self, resource: u32) -> Option<usize> {
        //449120 replaces an existing resource handle on each present row.
        self.resource_groups
            .iter()
            .rev()
            .find_map(|&(id, group)| (id == resource).then_some(group))
    }

    pub(in crate::hotseat_match) fn color(&self, slot: u8) -> Option<[u8; 3]> {
        self.colors[usize::from(slot)]
    }
}

fn register_image(registry: &mut PaletteRegistry, image: &ImageRecord<'_>) -> Result<(), String> {
    if let Some(palette) = &image.palette {
        register_triplets(registry, palette.rgb_triplets)?;
    }
    Ok(())
}

fn register_triplets(registry: &mut PaletteRegistry, triplets: &[u8]) -> Result<(), String> {
    for rgb in triplets.as_chunks::<3>().0 {
        registry
            .register(rgb.map(u16::from))
            .ok_or("The original scene palette group is exhausted.")?;
    }
    Ok(())
}

fn register_water_sprite(
    registry: &mut PaletteRegistry,
    bytes: &[u8],
    flags: u32,
) -> Result<(), String> {
    use w2_formats::sprite::SpriteProfile;
    if flags & 0x200000 == 0
        && SpriteEnvelope::parse_with_profile(bytes, SpriteProfile::ThemeUnpacked32).is_ok()
    {
        let sprite = w2_formats::ordinary_theme_sprite::OrdinaryThemeSprite::parse_with_profile(
            bytes,
            SpriteProfile::ThemeUnpacked32,
        )
        .string_err()?;
        register_triplets(registry, sprite.envelope().palette_triplets)
    } else {
        register_sprite(registry, bytes, flags)
    }
}

fn register_sprite(registry: &mut PaletteRegistry, bytes: &[u8], flags: u32) -> Result<(), String> {
    if flags & 0x200000 != 0 {
        let plain = PlainThemeSprite::parse(bytes).string_err()?;
        register_triplets(registry, plain.palette().rgb_triplets)
    } else {
        let sprite = [
            w2_formats::sprite::SpriteProfile::Packed80,
            w2_formats::sprite::SpriteProfile::Packed16,
            w2_formats::sprite::SpriteProfile::ThemeUnpacked80,
            w2_formats::sprite::SpriteProfile::ThemePacked32,
        ]
        .into_iter()
        .find_map(|profile| SpriteEnvelope::parse_with_profile(bytes, profile).ok())
        .ok_or("The registered ordinary scene sprite has no checked envelope.")?;
        register_triplets(registry, sprite.palette_triplets)
    }
}

#[cfg(test)]
pub(super) mod tests;
