//! Palette updates borrow immutable indexed recipients. The whole normal
//! atlas/terrain batch is staged before any existing texture is changed.
use super::*;
use crate::hotseat_match::runtime::presentation::environment::{
    PaletteGroup, PalettePixelView, PalettePixels, PaletteTransform,
};

impl MatchPresentation {
    ///A checked original scene cannot silently bypass its retained outer fade
    ///because one registered resource failed palette preparation. The legacy
    ///unavailable-art preview remains independent of that admitted profile.
    pub(super) fn palette_for_frame(&self, core: &MatchCore) -> Result<PaletteTransform, String> {
        let Ok(art) = core.resources.environment_scene_art.as_ref().as_ref() else {
            return Ok(PaletteTransform::identity());
        };
        art.device_prefix
            .as_ref()
            .map_err(|error| format!("Original device palette preparation failed: {error}"))?;
        let [fade, gain] = self.palette_words(core)?;
        Ok(PaletteTransform::new(fade, comfort_gain(gain)))
    }

    ///The normal painter supplies the actual texture-manager context. Sampler
    ///options belong to each retained texture, not a blanket nearest override.
    pub(super) fn update_palette_with_context(
        &mut self,
        core: &MatchCore,
        palette: PaletteTransform,
        ctx: &ui::Context,
    ) -> Result<(), String> {
        self.update_palette_inner(core, palette, |texture| {
            //Reads the SAME camera cache and releases metadata/data guards
            //before any texture.set. Untracked water keeps its own allocation.
            camera_ui::submitted_texture_options(ctx, texture)
                .ok_or_else(|| "The retained palette texture has no device metadata.".to_owned())
        })
    }

    fn update_palette_inner(
        &mut self,
        core: &MatchCore,
        palette: PaletteTransform,
        mut texture_options: impl FnMut(&TextureHandle) -> Result<ui::TextureOptions, String>,
    ) -> Result<(), String> {
        let palette_changed = self.palette != palette;
        let indexed_pending = self.terrain_indexed.is_some()
            && self.terrain_gpu_image.is_none()
            && self
                .sprites
                .iter()
                .flat_map(|sprite| &sprite.atlases)
                .all(|atlas| atlas.indexed.is_some());
        if !palette_changed && !self.dirty && !indexed_pending {
            return Ok(());
        }
        if self.terrain_indexed.is_some()
            && self
                .sprites
                .iter()
                .flat_map(|sprite| &sprite.atlases)
                .all(|atlas| atlas.indexed.is_some())
        {
            return self.update_indexed_palette(core, palette, &mut texture_options);
        }
        let mut terrain = core
            .resources
            .cluster_terrain
            .as_ref()
            .map(|surface| surface.rgba())
            .unwrap_or_else(|| self.terrain.rgba.clone());
        if core.resources.cluster_terrain.is_none() {
            mask_fallback_rgba(
                &mut terrain,
                [self.terrain.width, self.terrain.height],
                core.resources.terrain.mask(),
            )?;
        }
        let terrain_groups = terrain_groups(core, &terrain)?;
        let terrain_rgba = if palette.is_identity() {
            None
        } else {
            Some(
                palette.rgba(
                    terrain_groups
                        .as_ref()
                        .ok_or_else(|| missing_terrain_group_diagnostic(core))?
                        .view(&terrain)?,
                )?,
            )
        };
        let terrain_options = self
            .terrain_texture
            .as_ref()
            .map(&mut texture_options)
            .transpose()?;
        let mut staged = Vec::new();
        if palette_changed {
            staged.reserve(self.sprites.len());
            for sprite in &self.sprites {
                let mut atlases = Vec::with_capacity(sprite.atlases.len());
                for atlas in &sprite.atlases {
                    let rgba = if palette.is_identity() {
                        None
                    } else {
                        Some(palette.rgba(PalettePixelView {
                            base_rgba: &atlas.frames.image().rgba,
                            groups: atlas.palette_groups.as_deref().ok_or(
                                "Normal sprite atlas has no checked device palette identity.",
                            )?,
                        })?)
                    };
                    let options = atlas
                        .texture
                        .as_ref()
                        .map(&mut texture_options)
                        .transpose()?;
                    atlases.push((rgba, options));
                }
                staged.push(atlases);
            }
        }
        //All changed recipients, masks, buffers and retained texture metadata
        //are checked. No partial install or dirty-state clear precedes this.
        self.terrain.rgba = terrain;
        self.terrain_palette_rgba = terrain_rgba;
        if let (Some(texture), Some(options)) = (&mut self.terrain_texture, terrain_options) {
            texture.set(
                ui::ColorImage::from_rgba_unmultiplied(
                    [
                        usize::from(self.terrain.width),
                        usize::from(self.terrain.height),
                    ],
                    self.terrain_palette_rgba
                        .as_deref()
                        .unwrap_or(&self.terrain.rgba),
                ),
                options,
            );
        }
        for (sprite, updates) in self.sprites.iter_mut().zip(staged) {
            for (atlas, (rgba, options)) in sprite.atlases.iter_mut().zip(updates) {
                atlas.palette_rgba = rgba;
                if let (Some(texture), Some(options)) = (&mut atlas.texture, options) {
                    let image = atlas.frames.image();
                    texture.set(
                        ui::ColorImage::from_rgba_unmultiplied(
                            [usize::from(image.width), usize::from(image.height)],
                            atlas.palette_rgba.as_deref().unwrap_or(&image.rgba),
                        ),
                        options,
                    );
                }
            }
        }
        self.palette = palette;
        self.dirty = false;
        Ok(())
    }
}

impl MatchPresentation {
    fn update_indexed_palette(
        &mut self,
        core: &MatchCore,
        palette: PaletteTransform,
        texture_options: &mut impl FnMut(&TextureHandle) -> Result<ui::TextureOptions, String>,
    ) -> Result<(), String> {
        if core.resources.environment_scene_art.as_ref().is_err() && !palette.is_identity() {
            return Err(missing_terrain_group_diagnostic(core));
        }
        // Preflight every recipient and retained sampler before publishing any
        // image. A failed late palette retains the complete previous frame.
        let terrain = if self.dirty {
            prepare_terrain_indexed(core)?
        } else {
            self.terrain_indexed.clone()
        };
        let terrain_image = terrain
            .as_ref()
            .ok_or("Normal indexed terrain lost its checked recipient.")?
            .image(palette)?;
        let terrain_options = self
            .terrain_texture
            .as_ref()
            .map(&mut *texture_options)
            .transpose()?;
        let mut staged = Vec::new();
        if self.palette != palette
            || self
                .sprites
                .iter()
                .flat_map(|sprite| &sprite.atlases)
                .any(|atlas| atlas.gpu_image.is_none())
        {
            for sprite in &self.sprites {
                let mut images = Vec::new();
                for atlas in &sprite.atlases {
                    if let Some(groups) = &atlas.palette_groups {
                        if groups.len().checked_mul(4) != Some(atlas.frames.image().rgba.len()) {
                            return Err("Normal atlas palette extent changed.".into());
                        }
                    } else if core.resources.environment_scene_art.as_ref().is_ok() {
                        return Err(
                            "Normal sprite atlas has no checked device palette identity.".into(),
                        );
                    }
                    let image = atlas
                        .indexed
                        .as_ref()
                        .ok_or("Normal sprite atlas has no checked device palette identity.")?
                        .image(palette)?;
                    let options = atlas
                        .texture
                        .as_ref()
                        .map(&mut *texture_options)
                        .transpose()?;
                    images.push((image, options));
                }
                staged.push(images);
            }
        }
        self.terrain_indexed = terrain;
        self.terrain_gpu_image = Some(terrain_image.clone());
        if let (Some(texture), Some(options)) = (&mut self.terrain_texture, terrain_options) {
            texture.set(terrain_image, options);
        }
        for (sprite, images) in self.sprites.iter_mut().zip(staged) {
            for (atlas, (image, options)) in sprite.atlases.iter_mut().zip(images) {
                atlas.gpu_image = Some(image.clone());
                if let (Some(texture), Some(options)) = (&mut atlas.texture, options) {
                    texture.set(image, options);
                }
            }
        }
        self.palette = palette;
        self.dirty = false;
        Ok(())
    }
}

pub(super) fn prepare_terrain_indexed(
    core: &MatchCore,
) -> Result<Option<crate::hotseat_match::runtime::presentation::environment::PaletteImage>, String>
{
    use crate::hotseat_match::runtime::presentation::environment::{PaletteImage, PalettePixels};
    let Some(surface) = core.resources.cluster_terrain.as_ref() else {
        return Ok(None);
    };
    let prefix = core
        .resources
        .environment_scene_art
        .as_ref()
        .as_ref()
        .ok()
        .and_then(|art| art.device_prefix.as_ref().ok());
    if prefix.is_none() && core.resources.environment_scene_art.as_ref().is_ok() {
        // A checked scene must keep its prefix/registration diagnostic.
        return Ok(None);
    }
    if surface.indexed_stride != 1920 || surface.indexed.len() != 1920 * 696 {
        return Err("Normal terrain requires its checked indexed extent.".into());
    }
    let Some(prefix) = prefix else {
        // Missing optional scene art retains its ordinary identity colours.
        // Dirty fallback terrain must not rebuild a full CPU RGBA plane.
        let colours = surface
            .colors
            .iter()
            .enumerate()
            .map(|(slot, &[r, g, b])| {
                (
                    PaletteGroup::Fixed,
                    [r, g, b, if slot == 0 { 0 } else { 255 }],
                )
            })
            .collect();
        let pixels = ui::IndexedPixels::from_full_u8_palette([1920, 696], &surface.indexed)?;
        return Ok(Some(PaletteImage::indexed(pixels, colours)));
    };
    let source = core
        .resources
        .terrain_palette
        .as_ref()
        .ok_or("Normal terrain has no retained source palette.")?;
    let mut needed = [false; 256];
    let (blocks, tail) = surface.indexed.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in blocks {
        needed[usize::from(a)] = true;
        needed[usize::from(b)] = true;
        needed[usize::from(c)] = true;
        needed[usize::from(d)] = true;
        needed[usize::from(e)] = true;
        needed[usize::from(f)] = true;
        needed[usize::from(g)] = true;
        needed[usize::from(h)] = true;
    }
    for &slot in tail {
        needed[usize::from(slot)] = true;
    }
    let mut slots = [0; 256];
    let mut rgba = Vec::with_capacity(1024);
    for slot in 0..256 {
        let [r, g, b] = surface.colors[slot];
        rgba.extend_from_slice(&[r, g, b, if slot == 0 { 0 } else { 255 }]);
        if slot != 0 && needed[slot] {
            let rgb = source
                .slot_rgb(slot as u8)
                .ok_or_else(|| {
                    format!("Terrain private slot{slot} has no retained source colour.")
                })?
                .map(|word| word as u8);
            slots[slot] = prefix.mapping(3, &rgb).map_err(|error| {
                format!("Terrain private slot{slot}, native group3, RGB{rgb:?}: {error}")
            })?[0];
            if slots[slot] == 0 {
                return Err("A live terrain pixel has no registered group3 colour.".into());
            }
        }
    }
    let groups = PalettePixels::from_device_indices(&slots, &rgba, 256)?;
    let colours = groups
        .view(&rgba)?
        .groups
        .iter()
        .copied()
        .zip(rgba.as_chunks::<4>().0.iter().copied())
        .collect();
    let pixels = ui::IndexedPixels::from_full_u8_palette([1920, 696], &surface.indexed)?;
    Ok(Some(PaletteImage::indexed(pixels, colours)))
}

fn mask_fallback_rgba(
    terrain: &mut [u8],
    size: [u16; 2],
    mask: w2_sim::terrain::MonoMask<'_>,
) -> Result<(), String> {
    //Apply the SAME authoritative clear mask BEFORE recolouring. A later
    //alpha edit would leave transformed transparent texels stale.
    let [width, height] = size.map(usize::from);
    if width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        != Some(terrain.len())
    {
        return Err("Normal fallback terrain has an invalid RGBA extent.".to_owned());
    }
    for y in 0..height {
        for x in 0..width {
            if mask.get(x as i32, y as i32) == 0 {
                terrain[(y * width + x) * 4 + 3] = 0;
            }
        }
    }
    Ok(())
}

fn missing_terrain_group_diagnostic(core: &MatchCore) -> String {
    let mut message = "Normal terrain has no checked device palette identity.".to_owned();
    if core.resources.cluster_terrain.is_none() {
        message.push_str(" The indexed terrain plane was not prepared.");
    }
    match core.resources.environment_scene_art.as_ref().as_ref() {
        Err(error) => {
            message.push_str(" Environment scene art preparation failed: ");
            message.push_str(error);
        }
        Ok(art) => {
            if let Err(error) = &art.device_prefix {
                message.push_str(" Device palette prefix preparation failed: ");
                message.push_str(error);
            }
        }
    }
    message
}

fn terrain_groups(core: &MatchCore, rgba: &[u8]) -> Result<Option<PalettePixels>, String> {
    let Some(surface) = &core.resources.cluster_terrain else {
        return Ok(None);
    };
    let Some(prefix) = core
        .resources
        .environment_scene_art
        .as_ref()
        .as_ref()
        .ok()
        .and_then(|art| art.device_prefix.as_ref().ok())
    else {
        return Ok(None);
    };
    let source = core
        .resources
        .terrain_palette
        .as_ref()
        .ok_or("Normal terrain has no retained source palette.")?;
    //The admitted terrain is1920 pixels wide and soil256. Their DWORD
    //remaps have no raw row tails. Every nonzero private slot therefore has
    //the original LND/soil/grass group3 registration owner. Resolve within
    //that owner only; equal RGB in a sprite group is unrelated.
    if surface.indexed_stride != 1920 || rgba.len() != surface.indexed.len() * 4 {
        return Err(
            "Normal terrain palette requires its admitted1920-wide indexed plane.".to_owned(),
        );
    }
    //The private colour context also prepares unused tool colours. It is not
    //the native group3 registry. Resolve only the slots this indexed recipient
    //actually references; every nonzero live pixel still needs exact ownership.
    let mut needed = [false; 256];
    let (blocks, tail) = surface.indexed.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in blocks {
        needed[usize::from(a)] = true;
        needed[usize::from(b)] = true;
        needed[usize::from(c)] = true;
        needed[usize::from(d)] = true;
        needed[usize::from(e)] = true;
        needed[usize::from(f)] = true;
        needed[usize::from(g)] = true;
        needed[usize::from(h)] = true;
    }
    for &slot in tail {
        needed[usize::from(slot)] = true;
    }
    let mut slots = [0_u8; 256];
    for (slot, &needed) in needed.iter().enumerate().skip(1) {
        if !needed {
            continue;
        }
        let rgb = source
            .slot_rgb(slot as u8)
            .ok_or_else(|| {
                format!(
                    "Terrain indexed recipient private slot{slot} has no retained source colour."
                )
            })?
            .map(|word| word as u8);
        slots[slot] = prefix.mapping(3, &rgb).map_err(|error| {
            format!(
                "Terrain indexed recipient private slot{slot}, native group3, RGB{rgb:?}: {error}"
            )
        })?[0];
    }
    let indices = surface
        .indexed
        .iter()
        .map(|&index| {
            let mapped = slots[usize::from(index)];
            if index != 0 && mapped == 0 {
                Err("A live terrain pixel has no registered group3 colour.".to_owned())
            } else {
                Ok(mapped)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    PalettePixels::from_device_indices(&indices, rgba, 1920 * 696).map(Some)
}

pub(super) fn font_colours(
    font: &crate::desktop::match_ui::BitmapFont,
    palette: PaletteTransform,
) -> Vec<[u8; 3]> {
    font.colours()
        .iter()
        .copied()
        .map(|rgb| palette.colour(PaletteGroup::One, rgb))
        .collect()
}

/// Reduce flashing (#101) drops the brightening gain (the nuclear whiteout)
/// and keeps the darkening fade, which carries no flash.
fn comfort_gain(gain: i32) -> i32 {
    if crate::comfort_flag::flashing_reduced() {
        0
    } else {
        gain
    }
}
