//! Checked preparation and lookup of retained action and theme sprite poses.

use super::*;
use crate::StringErr;

impl PreparedMatchResources {
    pub(in crate::hotseat_match) fn prepare_strike_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        settings: super::super::engine::air_strikes::StrikeSettings,
        landscape: Option<&[u8]>,
    ) -> Result<(), String> {
        use super::super::engine::air_strikes::resources::{
            ACTOR_SPRITES, sprite_bindings, static_sprite_bindings,
        };
        if settings.payload.visual().footprint_selector == 5 && self.strike_footprint5.is_none() {
            let gfx = source.read(&selection.sprite_archive_path).string_err()?;
            if gfx.bytes.len() > SHELL_READ_BYTES {
                return Err("Match resources exceed the supported byte limit.".into());
            }
            let checked = self.preparation_archives.parse(&gfx)?;
            let directory = checked.view();
            let masks = directory
                .get(r"data\img\masks.img")
                .ok_or("The sprite archive is missing Masks.IMG.")?;
            //413c40 selector5 ->context214;4403e0/query010 supplies this
            //actual45d1b0 crop/origin, distinct from selector3's7x5 holder.
            self.strike_footprint5 = Some(footprint(masks.data, [371, 9, 472, 27], [418, 3])?);
        }
        self.prepare_weapon_poses(source, selection, ACTOR_SPRITES)?;
        self.prepare_weapon_poses(source, selection, sprite_bindings(settings.id))?;
        self.prepare_theme_poses(
            source,
            selection,
            landscape,
            static_sprite_bindings(settings.id),
            "Strike",
        )?;
        if settings.payload.fire().is_some() {
            self.prepare_fire_masks(source, selection)?;
            self.prepare_weapon_poses(
                source,
                selection,
                &super::super::engine::fire_hazards::resources::FLAME_SPRITES,
            )?;
        }
        Ok(())
    }

    pub(in crate::hotseat_match) fn prepare_petrol_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        //Exact4496e0 metadata: c7 wthrpbm, ca wpbmlnk, flags0 for both.
        self.prepare_weapon_poses(source, selection, PETROL_SPRITES)
    }

    /// Add selected weapon poses from the same checked archive and byte budget.
    /// The caller supplies only recovered registration bindings; unsupported or
    /// missing selected resources fail Start before a runtime is installed.
    pub(in crate::hotseat_match) fn prepare_weapon_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        bindings: &[(u32, &str)],
    ) -> Result<(), String> {
        if self.contains_bindings(bindings) {
            return Ok(());
        }
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let checked = self.preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        self.prepare_pose_directory(&directory, bindings)
    }

    ///4496e0 registers every478ad0 target unconditionally. Admit those whose
    ///table source is already prepared, from the same checked archive. A row
    ///the archive lacks stays absent; idle then goes straight to its base pose.
    pub(in crate::hotseat_match) fn prepare_idle_follow_through(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
    ) -> Result<(), String> {
        let targets = super::super::engine::idle_pose::reachable_targets(|resource| {
            self.sprites
                .iter()
                .any(|sprite| sprite.resource == resource)
        });
        if targets.is_empty() {
            return Ok(());
        }
        let gfx = source.read(&selection.sprite_archive_path).string_err()?;
        if gfx.bytes.len() > SHELL_READ_BYTES {
            return Err("Match resources exceed the supported byte limit.".to_owned());
        }
        let checked = self.preparation_archives.parse(&gfx)?;
        let directory = checked.view();
        let present = targets
            .into_iter()
            .filter(|(_, path)| directory.get(path).is_some())
            .collect::<Vec<_>>();
        self.prepare_pose_directory(&directory, &present)
    }

    ///Load the selected tool's real sprites and bind its ordinary return to
    ///the SAME prepared movement metadata used by41fd10/418f60.
    pub(in crate::hotseat_match) fn prepare_mobility_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        physical: u32,
    ) -> Result<(), String> {
        self.prepare_weapon_poses(source, selection, mobility_sprite_bindings(physical))?;
        let resource = match physical {
            31 => 0x78,
            32 => 0x13b,
            30 => return Ok(()),
            _ => return Err("The selected mobility resource profile is unsupported.".into()),
        };
        if self.movement_metadata.lookup(resource).is_ok() {
            return Ok(());
        }
        let pose = self.pose(resource, 0)?;
        let mut records = self
            .movement_metadata
            .physical_records()
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        records.push(MovementResourceRecord {
            resource: pose.resource_8,
            rate: pose.rate_10,
            loop_word: pose.loop_14,
            divisor: pose.divisor_18,
        });
        self.movement_metadata = MovementResources::new(&records).string_err()?;
        Ok(())
    }

    pub(in crate::hotseat_match) fn prepare_animal_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
    ) -> Result<(), String> {
        self.prepare_weapon_poses(source, selection, ANIMAL_SPRITES)?;
        self.prepare_theme_poses(source, selection, landscape, ANIMAL_WATER_SPRITES, "Animal")
    }

    ///Actual38/48 providers and body variants must be checked at Start. Gfx
    ///and theme-static records are independently decoded with their own profiles.
    pub(in crate::hotseat_match) fn prepare_special_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        physical: u32,
    ) -> Result<(), String> {
        use super::super::engine::special_weapons::resources::{
            sprite_bindings, water_sprite_bindings,
        };
        self.prepare_weapon_poses(source, selection, sprite_bindings(physical))?;
        self.prepare_theme_poses(
            source,
            selection,
            landscape,
            water_sprite_bindings(physical),
            "Special weapon",
        )?;
        for &(resource, _) in sprite_bindings(physical) {
            self.pose(resource, 0).map_err(|error| {
                format!("Special weapon {physical} resource {resource:#x}: {error}")
            })?;
        }
        Ok(())
    }

    pub(in crate::hotseat_match) fn prepare_placed_water_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        physical: u32,
    ) -> Result<(), String> {
        self.prepare_theme_poses(
            source,
            selection,
            landscape,
            placed_water_sprite_bindings(physical),
            "Placed explosive",
        )
    }

    ///Start must retain a complete checked action provider set. Numeric IDs
    ///come from4238f0/420060/420a90; missing registration operands cannot be
    ///replaced with another weapon's poses or deferred until the Fire edge.
    pub(in crate::hotseat_match) fn validate_placed_poses(
        &self,
        physical: u32,
    ) -> Result<(), String> {
        let required: &[u32] = match physical {
            17 => &[0xd9, 0x87],
            18 => &[0xe5, 0x87],
            34 => &[0xd3, 0xd0, 0x87],
            _ => {
                return Err(format!(
                    "The placed action resource profile {physical} is unsupported."
                ));
            }
        };
        for &resource in required {
            self.pose(resource, 0).map_err(|error| {
                format!("Placed weapon {physical} action resource {resource:#x}: {error}")
            })?;
        }
        Ok(())
    }

    pub(in crate::hotseat_match) fn prepare_theme_poses(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        bindings: &[(u32, &str)],
        family: &str,
    ) -> Result<(), String> {
        if self.contains_bindings(bindings) {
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
                        return Err(format!(
                            "{family} landscape exceeds the supported byte limit."
                        ));
                    }
                    &loaded.bytes
                }
            };
            let terrain = TerrainSource::parse(bytes).string_err()?;
            terrain.archive_paths().string_err()?.water
        };
        let asset = source.read(path.as_str()).string_err()?;
        if asset.bytes.len() > SHELL_READ_BYTES {
            return Err(format!(
                "{family} water archive exceeds the supported byte limit."
            ));
        }
        let checked = self
            .preparation_archives
            .parse(&asset)
            .map_err(|error| format!("{family} water archive {}: {error}", path.as_str()))?;
        let directory = checked.view();
        self.prepare_pose_directory(&directory, bindings)
            .map_err(|error| format!("{family} water archive {}: {error}", path.as_str()))
    }

    pub(super) fn prepare_pose_directory(
        &mut self,
        directory: &Directory<'_>,
        bindings: &[(u32, &str)],
    ) -> Result<(), String> {
        let mut prepared: Vec<MatchSprite> = Vec::new();
        let mut total = self
            .sprites
            .iter()
            .map(|sprite| sprite.bytes.len())
            .sum::<usize>();
        for (resource, path) in bindings {
            if self
                .sprites
                .iter()
                .chain(&prepared)
                .any(|sprite| sprite.resource == *resource)
            {
                continue;
            }
            let entry = directory
                .get(path)
                .ok_or_else(|| format!("The sprite archive is missing {path}."))?;
            total = total
                .checked_add(entry.data.len())
                .ok_or("Match sprite size overflow.")?;
            if total > SHELL_READ_BYTES {
                return Err("Match sprites exceed the supported byte limit.".to_owned());
            }
            let profile =
                if super::bindings::sprite_profile(*resource) == SpriteProfile::ThemePacked32 {
                    //This is the same402c90 ordinary reader as common bubbles.
                    //Matching malformed records return their actual checked error;
                    //no metadata-only or marker-only fallback admits a resource.
                    super::common_scene::ordinary_water_profile(entry.data).map_err(|error| {
                        format!("Selected weapon resource {resource:#x} ({path}): {error}")
                    })?
                } else {
                    self.checked_sprite_profile(*resource)
                };
            let envelope =
                SpriteEnvelope::parse_with_profile(entry.data, profile).map_err(|error| {
                    format!("Selected weapon resource {resource:#x} ({path}): {error}")
                })?;
            let aggregate = SpriteLayout::parse_with_profile(&envelope, profile)
                .map_err(|error| {
                    format!("Selected weapon resource {resource:#x} ({path}): {error}")
                })?
                .aggregate();
            if aggregate.frame_count == 0 {
                return Err(format!("The selected weapon sprite {path} has no frames."));
            }
            prepared.push(MatchSprite {
                resource: *resource,
                bytes: entry.data.to_vec(),
            });
        }
        self.sprites.extend(prepared);
        let variants = slope_variant_sprites(directory, &self.sprites, &self.slope_sprites)?;
        self.slope_sprites.extend(variants);
        Ok(())
    }

    ///0x41d150 runs only when every fidget it can append was registered.
    pub fn fidgets_prepared(&self) -> bool {
        w2_sim::worm_movement::FIDGET_RESOURCES
            .iter()
            .all(|resource| {
                self.sprites
                    .iter()
                    .any(|sprite| sprite.resource == *resource)
            })
    }

    pub fn pose(
        &self,
        resource: u32,
        phase: u32,
    ) -> Result<w2_sim::provider_phase::ProviderPhaseEntry, String> {
        let sprite = self
            .sprites
            .iter()
            .find(|sprite| sprite.resource == resource)
            .ok_or_else(|| format!("Match sprite {resource:#x} is unavailable."))?;
        let profile = self.checked_sprite_profile(resource);
        let envelope = SpriteEnvelope::parse_with_profile(&sprite.bytes, profile).string_err()?;
        let aggregate = SpriteLayout::parse_with_profile(&envelope, profile)
            .string_err()?
            .aggregate();
        Ok(
            w2_sim::provider_phase::ProviderPhaseEntry::from_loaded_sprite(
                resource,
                phase,
                aggregate.word,
                aggregate.fields[0],
                aggregate.frame_count,
            ),
        )
    }
}
