//! Retained normal scene composition. Known original pixel recipients are
//! drawn from the same prepared theme through their distinct plain/ordinary
//! resource classes, on the same normal world painter.

use super::{
    assets::ThemeSceneRecords,
    bitmap::{BitmapCopy, PixelRect, bitmap_copy, expand_gradient_rows},
    colors::{SceneColors, ScenePixelColor, index_color},
    composition::{SceneColor, SceneDrawInputs, compose},
    detail::{self, DetailInstance, SceneRandom},
    motion::SceneMotion,
    projection::SceneView,
};
use crate::StringErr;
use crate::hotseat_match::MatchCore;
use w2_formats::image::ImageRecord;
use w2_ui::{self as ui, Color32, Painter, Pos2, Rect, TextureHandle};

const MAX_SCENE_SIDE: i32 = 4096;

#[derive(Clone, Copy)]
pub(in crate::hotseat_match) enum ScenePass {
    BeforeTerrain,
    AfterTerrain,
    AfterActors,
}

impl ScenePass {
    fn contains(self, order: u32) -> bool {
        match self {
            Self::BeforeTerrain => order > 0x140000,
            //The lower/full water fill130000 precedes the ordinary world
            //actor orders. Upper fill20001 and front layers follow them.
            Self::AfterTerrain => order == 0x130000,
            Self::AfterActors => order < 0x130000,
        }
    }
}

struct Gradient {
    rgba: Vec<u8>,
    palette_pixels: Option<super::palette_pixels::PalettePixels>,
    height: u16,
    palette_cache: super::palette_transform::PaletteCache,
    texture: Option<TextureHandle>,
}

impl Gradient {
    fn prepare(records: &ThemeSceneRecords) -> Result<Self, String> {
        let image = ImageRecord::parse(&records.gradient).string_err()?;
        if image.width != 8 {
            return Err(
                "The original gradient recipient requires eight-byte source rows.".to_owned(),
            );
        }
        let mut indices = vec![0; usize::from(image.height) * 64];
        expand_gradient_rows(image.rows, &mut indices, 64, usize::from(image.height))?;
        let mut rgba = Vec::with_capacity(indices.len() * 4);
        for &index in &indices {
            //Use the actual expanded bytes. Device zero is opaque black
            //from40b280; positive raw slots still need their actual context.
            let color = index_color(&image, index)?;
            let [r, g, b] = rgb(color, records.device_prefix.as_ref().ok())?;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
        let palette_pixels = if let Ok(prefix) = records.device_prefix.as_ref() {
            Some(if let Some(palette) = &image.palette {
                let slots = prefix.mapping(3, palette.rgb_triplets)?;
                let remap = w2_formats::palette::CompactIndexRemap::new(&slots).string_err()?;
                super::palette_pixels::PalettePixels::from_compact_rows(
                    &indices,
                    64,
                    remap,
                    &rgba,
                    64 * u16::MAX as usize,
                )?
            } else {
                super::palette_pixels::PalettePixels::from_device_indices(
                    &indices,
                    &rgba,
                    64 * u16::MAX as usize,
                )?
            })
        } else {
            None
        };
        let palette_cache = super::palette_transform::PaletteCache::prepared(
            [64, usize::from(image.height)],
            palette_pixels.as_ref(),
            &rgba,
        )?;
        Ok(Self {
            rgba,
            palette_pixels,
            height: image.height,
            palette_cache,
            texture: None,
        })
    }
}

fn rgb(
    color: ScenePixelColor,
    prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
) -> Result<[u8; 3], String> {
    color.rgb_with(prefix)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Fill {
        order: u32,
        rect: PixelRect,
        color: [u8; 3],
        palette_group: Option<super::palette_pixels::PaletteGroup>,
    },
    Gradient {
        order: u32,
        y: i32,
    },
    Debris {
        order: u32,
        position: [i32; 2],
        phase: u32,
    },
    Plain {
        order: u32,
        background: bool,
        index: usize,
        copies: Vec<BitmapCopy>,
    },
    Emission {
        order: u32,
        position: [i32; 2],
        resource: u32,
        phase: u32,
    },
}

impl Command {
    fn order(&self) -> u32 {
        match self {
            Self::Fill { order, .. }
            | Self::Gradient { order, .. }
            | Self::Debris { order, .. }
            | Self::Plain { order, .. }
            | Self::Emission { order, .. } => *order,
        }
    }
}

///An original submitted pointer survives clipping and missing-handle no-ops.
///Only `Packet` has prepared scene pixels; Terrain borrows the normal texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum SceneDraw {
    Terrain,
    Packet(usize, usize),
    Empty(usize),
}

impl SceneDraw {
    /// Byte reservation of the original submitted record survives clipping.
    /// This is arena accounting, not the size of a host enum or texture.
    pub(in crate::hotseat_match) fn record_bytes(self) -> usize {
        match self {
            Self::Terrain => 36, //40f2a0 tag9
            Self::Packet(_, bytes) | Self::Empty(bytes) => bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneAdmission {
    pub order: u32,
    pub draw: SceneDraw,
}

pub(in crate::hotseat_match) struct EnvironmentScene {
    ///Read-only rendering choice, initially the actual supplied GAME byte.
    ///Comfort redraw changes never select the authoritative private updater:
    ///that profile remains in the immutable checked match configuration.
    detail: Option<i32>,
    palette: super::palette_transform::PaletteTransform,
    gradient: Result<Gradient, String>,
    debris: Result<super::debris::SceneDebris, String>,
    background: Result<super::plain::ScenePlain, String>,
    layer: Result<super::plain::ScenePlain, String>,
    random: SceneRandom,
    instances: Vec<DetailInstance>,
    last_emission: Option<detail::SceneEmission>,
    clouds: Result<super::clouds::Clouds, String>,
    commands: Vec<Command>,
    root_admissions: Vec<SceneAdmission>,
    child_admissions: Vec<(usize, u64, SceneAdmission)>,
    pending_layers: Vec<([u32; 9], [u32; 4])>,
    diagnostic: Option<String>,
    frame: Option<Frame>,
    terrain: Option<BitmapCopy>,
    world_view: Option<SceneWorldView>,
    ///#184: non-canonical aim words for weapons the canonical owner leaves unset.
    aim: super::aim::AimShadow,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct Frame {
    pub(super) size: [i32; 2],
    pub(super) origin: Pos2,
    pub(super) scale: f32,
}

///The common immutable view used by normal world and scene packets. Original
///40f330 forwards projected positions, not its discarded scale, to bitmap
///recipients; source bitmap extents stay unchanged before host display scale.
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(in crate::hotseat_match) struct SceneWorldView {
    view: SceneView,
    frame: Frame,
}

impl SceneWorldView {
    pub(in crate::hotseat_match) fn origin(self) -> Pos2 {
        self.frame.origin
            + ui::vec2(
                (self.frame.size[0] / 2) as f32,
                (self.frame.size[1] / 2) as f32,
            ) * self.frame.scale
    }

    pub(in crate::hotseat_match) fn position(self, point: [i32; 2]) -> Result<[i32; 2], String> {
        self.line_position([point[0] & !0xffff, point[1] & !0xffff])
    }

    ///Readonly host line geometry retains its supplied fixed endpoints;
    ///it does not acquire a sprite writer's coordinate snap or bitmap size.
    pub(in crate::hotseat_match) fn line_position(
        self,
        point: [i32; 2],
    ) -> Result<[i32; 2], String> {
        self.view
            .point(point[0], point[1], 0)
            .string_err()?
            .ok_or("The normal world view plane is ineligible.".to_owned())
    }

    pub(in crate::hotseat_match) fn pointer(self, point: Pos2) -> Option<[i32; 2]> {
        let logical = (point - self.origin()) / self.frame.scale;
        if !logical.x.is_finite() || !logical.y.is_finite() {
            return None;
        }
        let fixed = [logical.x, logical.y].map(|value| f64::from(value) * 65536.0);
        if fixed
            .iter()
            .any(|word| *word < f64::from(i32::MIN) || *word > f64::from(i32::MAX))
        {
            return None;
        }
        self.view
            .world_point(fixed.map(|word| word.floor() as i32))
            .ok()
            .flatten()
    }
}

///An immutable draw request borrowing the normal prepared sprite cache. It
///owns no sprite loader, base cadence, task lifetime or random stream.
#[derive(Clone, Copy)]
pub(in crate::hotseat_match) struct SceneSprite {
    pub origin: Pos2,
    pub scale: f32,
    pub position: [i32; 2],
    pub resource: u32,
    pub phase: u32,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::hotseat_match) struct SceneBaseCheckpoint {
    random: SceneRandom,
    instances: Vec<DetailInstance>,
    last_emission: Option<detail::SceneEmission>,
}

impl EnvironmentScene {
    pub(in crate::hotseat_match) fn base_checkpoint(&self) -> SceneBaseCheckpoint {
        SceneBaseCheckpoint {
            random: self.random,
            instances: self.instances.clone(),
            last_emission: self.last_emission,
        }
    }

    pub(in crate::hotseat_match) fn restore_base_checkpoint(
        &mut self,
        checkpoint: SceneBaseCheckpoint,
    ) {
        self.random = checkpoint.random;
        self.instances = checkpoint.instances;
        self.last_emission = checkpoint.last_emission;
    }
    pub(in crate::hotseat_match) fn new(core: &MatchCore) -> Self {
        let gradient = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)
            .and_then(Gradient::prepare);
        let debris = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)
            .and_then(super::debris::SceneDebris::prepare);
        let background = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|records| {
                super::plain::ScenePlain::prepare_in_group(
                    &records.background,
                    records.device_prefix.as_ref().ok(),
                    Some(3),
                )
            });
        let layer = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|records| {
                super::plain::ScenePlain::prepare_in_group(
                    &records.layer,
                    records.device_prefix.as_ref().ok(),
                    Some(2),
                )
            });
        let mut random = SceneRandom::default();
        let bounds = core.environment_controller;
        let right = (1920_i32 << 16).wrapping_sub(bounds.left_fixed);
        let initialized = detail::initialize(
            &mut random,
            bounds.left_fixed >= 0,
            bounds.left_fixed,
            right,
            core.movement().environment().waterline,
        );
        let (instances, diagnostic) = match initialized {
            Ok(instances) => (instances, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        Self {
            detail: core.configuration.scene_detail.map(i32::from),
            palette: super::palette_transform::PaletteTransform::identity(),
            gradient,
            debris,
            background,
            layer,
            random,
            instances,
            last_emission: None,
            clouds: super::clouds::Clouds::new(
                core.configuration.force_borders,
                bounds.left_fixed,
                right,
            ),
            commands: Vec::new(),
            root_admissions: Vec::new(),
            child_admissions: Vec::new(),
            pending_layers: Vec::new(),
            diagnostic,
            frame: None,
            terrain: None,
            world_view: None,
            aim: super::aim::AimShadow::default(),
        }
    }

    /// Validate every selected recipient before changing any cached texture.
    /// Palette changes are presentation state and never advance the scene RNG.
    pub(in crate::hotseat_match) fn set_palette(
        &mut self,
        palette: super::palette_transform::PaletteTransform,
    ) -> Result<(), String> {
        let mut gradient_selected = false;
        let mut plain_indices = Vec::new();
        let mut debris_indices = Vec::new();
        for command in &self.commands {
            match command {
                Command::Fill {
                    palette_group: None,
                    ..
                } if !palette.is_identity() => {
                    return Err(
                        "Selected scene fill has no registered device palette group.".to_owned(),
                    );
                }
                Command::Gradient { .. } => gradient_selected = true,
                Command::Plain {
                    background, index, ..
                } => {
                    let key = (*background, *index);
                    if !plain_indices.contains(&key) {
                        plain_indices.push(key);
                    }
                }
                Command::Debris { phase, .. } => {
                    let debris = self.debris.as_ref().map_err(Clone::clone)?;
                    let index = debris.palette_index(*phase)?;
                    if !debris_indices.contains(&index) {
                        debris_indices.push(index);
                    }
                }
                _ => {}
            }
        }
        let gradient_update = if gradient_selected {
            let gradient = self.gradient.as_ref().map_err(Clone::clone)?;
            gradient.palette_cache.stage_sized(
                palette,
                gradient.palette_pixels.as_ref(),
                &gradient.rgba,
                [64, usize::from(gradient.height)],
            )?
        } else {
            None
        };
        let mut plain_updates = Vec::new();
        for (background, index) in plain_indices {
            let plain = if background {
                &self.background
            } else {
                &self.layer
            };
            if let Some(update) = plain
                .as_ref()
                .map_err(Clone::clone)?
                .stage_palette(index, palette)?
            {
                plain_updates.push((background, index, update));
            }
        }
        let mut debris_updates = Vec::new();
        for index in debris_indices {
            if let Some(update) = self
                .debris
                .as_ref()
                .map_err(Clone::clone)?
                .stage_palette(index, palette)?
            {
                debris_updates.push((index, update));
            }
        }
        //All fallible masks, indices and bounded buffers are checked above.
        if let (Ok(gradient), Some(update)) = (&mut self.gradient, gradient_update) {
            gradient.palette_cache.install(
                update,
                &gradient.rgba,
                [64, usize::from(gradient.height)],
                &mut gradient.texture,
            );
        }
        for (background, index, update) in plain_updates {
            let plain = if background {
                &mut self.background
            } else {
                &mut self.layer
            };
            if let Ok(plain) = plain {
                plain.install_palette(index, update);
            }
        }
        if let Ok(debris) = &mut self.debris {
            for (index, update) in debris_updates {
                debris.install_palette(index, update);
            }
        }
        self.palette = palette;
        Ok(())
    }

    pub(in crate::hotseat_match) fn controls(
        &mut self,
        ui: &mut ui::Ui,
        source_detail: Option<u8>,
    ) {
        ui.label("Visual detail");
        ui::ComboBox::from_id_salt("normal-environment-detail")
            .selected_text(self.detail.map_or_else(
                || "Minimal visuals".to_owned(),
                |detail| format!("Detail {}", detail + 1),
            ))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.detail, None, "Minimal visuals");
                for detail in 0..6 {
                    ui.selectable_value(
                        &mut self.detail,
                        Some(detail),
                        format!("Detail {}", detail + 1),
                    );
                }
                if let Some(detail) = source_detail {
                    ui.selectable_value(&mut self.detail, Some(i32::from(detail)), "Match default");
                }
            })
            .response
            .on_hover_text("Changes visuals only; match timing and physics stay the same.");
        if let Some(diagnostic) = &self.diagnostic {
            ui.label(diagnostic);
        }
    }

    ///444642 increments shared8fb8 and resets any value outside0..=5 to0.
    ///It changes rendering only; minimal visuals have no original value to
    ///advance, so they stay unchanged instead of inventing one.
    pub(in crate::hotseat_match) fn cycle_detail(&mut self) -> Result<(), String> {
        let detail = self
            .detail
            .as_mut()
            .ok_or("Minimal visuals have no original detail level to cycle.")?;
        *detail = match *detail + 1 {
            next @ 0..=5 => next,
            _ => 0,
        };
        Ok(())
    }

    pub(in crate::hotseat_match) fn exceeds_texture_limit(&self, side: usize) -> bool {
        self.detail.is_some_and(|detail| {
            (detail >= 3
                && self
                    .gradient
                    .as_ref()
                    .is_ok_and(|gradient| 64 > side || usize::from(gradient.height) > side))
                || (detail > 3
                    && self
                        .debris
                        .as_ref()
                        .is_ok_and(|debris| debris.exceeds_texture_limit(side)))
                || self
                    .layer
                    .as_ref()
                    .is_ok_and(|layer| layer.exceeds_texture_limit(side))
                || (detail >= 5
                    && self
                        .background
                        .as_ref()
                        .is_ok_and(|background| background.exceeds_texture_limit(side)))
        })
    }

    ///45b1b0's base event puts optional detail motion between its phase and
    ///drift suffixes. This is the existing private scene RNG, never1138/113c.
    pub(in crate::hotseat_match) fn next_emission(
        &self,
        core: &MatchCore,
        motion: &SceneMotion,
    ) -> Option<[i32; 2]> {
        //Without a supplied GAME byte the optional original updater branch
        //is unknown. No render selection may invent its emission chronology.
        core.configuration.scene_detail?;
        let mut random = self.random;
        detail::begin_emission(
            &mut random,
            motion.base_visits,
            core.environment_controller.removal_y,
        )
        .map(|emission| [emission.words[0], emission.words[4]])
    }

    pub(in crate::hotseat_match) fn base_visit(
        &mut self,
        core: &mut MatchCore,
        motion: &SceneMotion,
        recorded_emission: Option<[i32; 2]>,
        outer_9dd8: Option<u32>,
    ) -> Result<crate::hotseat_match::engine::BaseEventReceipt, String> {
        let source_detail = core.configuration.scene_detail;
        if source_detail.is_none() && recorded_emission.is_some() {
            return Err(
                "The original scene emission profile has no supplied GAME detail byte.".to_owned(),
            );
        }
        let mut random = self.random;
        let emission = source_detail.and_then(|_| {
            detail::begin_emission(
                &mut random,
                motion.base_visits,
                core.environment_controller.removal_y,
            )
        });
        let instances = if source_detail.is_some_and(|detail| detail > 3) {
            let mut instances = self.instances.clone();
            let bounds = core.environment_controller;
            detail::advance(
                &mut instances,
                &mut random,
                motion.current_wind,
                bounds.left_fixed,
                (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
                core.movement().environment().waterline,
            );
            Some(instances)
        } else {
            None
        };
        //The explicit replay record carries only the caller's X/kind. Y is
        //the SAME authoritative removal plane and both velocities are zero.
        //This preserves30c8 even if playback chooses different visual detail.
        //Optional45b050 always reads the supplied original byte above, never
        //the current draw override. No new private seed/clock is introduced.
        let removal = core.environment_controller.removal_y.wrapping_shl(16);
        let receipt = core.environment_base_event(
            recorded_emission.map(|[x, kind]| [x, removal, 0, 0, kind]),
            outer_9dd8,
        )?;
        self.last_emission = emission;
        self.random = random;
        if let Some(instances) = instances {
            self.instances = instances;
        }
        Ok(receipt)
    }

    ///Prepare the actual normal draw's commands, after camera input and before
    ///any scene stores. The accepted ViewerCamera supplies its immutable view;
    ///UI scaling follows integer original packet projection and clipping.
    ///One committed work visit of the aim shadow (#184), never a draw.
    pub(in crate::hotseat_match) fn aim_work_visit(&mut self, core: &MatchCore) {
        self.aim.work_visit(core);
    }

    pub(in crate::hotseat_match) fn clouds_work_visit(&mut self, core: &MatchCore) {
        if let Ok(clouds) = &mut self.clouds {
            clouds.work_visit(core.movement().environment().force_x);
        }
    }

    pub(in crate::hotseat_match) fn set_aim_reduced_motion(&mut self, reduced: bool) {
        self.aim.set_reduced_motion(reduced);
    }

    pub(in crate::hotseat_match) fn aim_words(
        &self,
        core: &MatchCore,
        slot: usize,
    ) -> super::aim::AimWords {
        self.aim.words(core, slot)
    }

    pub(in crate::hotseat_match) fn prepare_frame(
        &mut self,
        core: &MatchCore,
        motion: &SceneMotion,
        viewport: Rect,
        source_center: [f64; 2],
        scale: f32,
    ) -> Result<bool, String> {
        let Some(detail) = self.detail else {
            self.frame = None;
            self.commands.clear();
            self.root_admissions.clear();
            self.child_admissions.clear();
            self.pending_layers.clear();
            self.terrain = None;
            self.world_view = None;
            self.diagnostic = None;
            return Ok(false);
        };
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid scene scale.".to_owned());
        }
        let size = [viewport.width(), viewport.height()].map(|side| (side / scale).ceil() as i32);
        if size.iter().any(|side| !(1..=MAX_SCENE_SIDE).contains(side)) {
            return Err("The logical scene viewport exceeds its bounded pixel extent.".to_owned());
        }
        let records = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)?;
        let bounds = core.environment_controller;
        let gradient_ids: Vec<_> = (0..records.colors.gradient.len() as u32).collect();
        let calls = compose(
            SceneDrawInputs {
                detail,
                world: [
                    bounds.left_fixed,
                    bounds.top_fixed,
                    (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
                ],
                waterline: core.movement().environment().waterline,
                scene_position: [0, 0],
                surface_phase: motion.surface_phase,
            },
            &gradient_ids,
        )?;
        let mut view = SceneView::default();
        let position = source_center.map(|value| (value * 65536.0) as i32);
        view.set_position([position[0], position[1], 0]);
        //ViewerCamera already clamps this center against the same world
        //bounds and owns the complete host zoom/DPI transform. Original
        //packet recipients project bitmap origins but keep source extents.
        //A second410380 fit on a large host viewport would therefore scale
        //positions without scaling terrain/sprites, detaching their feet and
        //water. Keep the ordinary raster plane at depth0; the exact legacy
        //fit remains available to its original follow/contract consumers.
        let offset = size.map(|side| side / 2);
        let clip = PixelRect([0, 0, size[0], size[1]]);
        let mut commands = Vec::with_capacity(calls.regions.len() + 1);
        let mut region_admissions = Vec::with_capacity(calls.regions.len());
        for &region in &calls.regions {
            let before = commands.len();
            let (color, source_group) = match region.color {
                SceneColor::Lookup(8) => (SceneColors::OUTSIDE, 1),
                SceneColor::Lookup(10) => (records.colors.fill, 2),
                SceneColor::Gradient(index) => (
                    *records
                        .colors
                        .gradient
                        .get(index as usize)
                        .ok_or("The scene gradient identity is unavailable.")?,
                    3,
                ),
                SceneColor::Lookup(_) => return Err("Unbound shared scene color.".to_owned()),
            };
            let palette_group =
                color.palette_group(records.device_prefix.as_ref().ok(), source_group)?;
            let color = rgb(color, records.device_prefix.as_ref().ok())?;
            if let Some([left, top, right, bottom, _]) =
                view.region(region.packet(0)).string_err()?
                && let Some(rect) =
                    PixelRect([left as i32, top as i32, right as i32, bottom as i32])
                        .fill(offset, clip)
            {
                commands.push(Command::Fill {
                    order: region.order as u32,
                    rect,
                    color,
                    palette_group,
                });
            }
            region_admissions.push(SceneAdmission {
                order: region.order as u32,
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 32)
                } else {
                    SceneDraw::Empty(32)
                },
            });
        }
        let gradient_admission = if let Some(packet) = calls.gradient_packet(0) {
            let before = commands.len();
            if let Some([y, _]) = view.gradient(packet).string_err()? {
                self.gradient.as_ref().map_err(Clone::clone)?;
                commands.push(Command::Gradient {
                    order: packet[1],
                    y: (y as i32).wrapping_add(offset[1]),
                });
            }
            Some(SceneAdmission {
                order: packet[1],
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 20)
                } else {
                    SceneDraw::Empty(20)
                },
            })
        } else {
            None
        };
        let mut debris_admissions = Vec::new();
        if detail > 3 {
            self.debris.as_ref().map_err(Clone::clone)?;
            for (ordinal, instance) in self.instances.iter().enumerate() {
                //Complete cached45b1b0 case3eb: order16ffff-ordinal,
                //word144/148 position, zero depth, resource6, word158 phase.
                let packet = [
                    4,
                    0x16ffff_u32.wrapping_sub(ordinal as u32),
                    0,
                    instance.words[0] as u32 & 0xffff_0000,
                    instance.words[1] as u32 & 0xffff_0000,
                    0,
                    0,
                    6,
                    instance.words[5] as u32,
                ];
                let before = commands.len();
                if let Some([x, y, _, phase]) = view.layer(packet).string_err()? {
                    commands.push(Command::Debris {
                        order: packet[1],
                        position: [
                            (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                            (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                        ],
                        phase,
                    });
                }
                debris_admissions.push(SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                });
            }
        }
        let mut cloud_admissions = Vec::new();
        if detail == 5 {
            for packet in self.clouds.as_ref().map_err(Clone::clone)?.packets() {
                let before = commands.len();
                if let Some([x, y, resource, phase]) = view.layer(packet).string_err()? {
                    commands.push(Command::Emission {
                        order: packet[1],
                        position: [
                            (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                            (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                        ],
                        resource,
                        phase,
                    });
                }
                cloud_admissions.push(SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                });
            }
        }
        let mut child_admissions = Vec::new();
        for (slot, child) in core
            .environment_scene_tasks
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, child)| child.as_ref().map(|child| (slot, child)))
        {
            //4047b0 owns a text cache; the common world queue submits its
            //typed text draw at this child's traversal position instead.
            if matches!(
                child.kind,
                crate::hotseat_match::engine::environment_rules::SceneTaskKind::MovingText { .. }
            ) {
                continue;
            }
            let before = commands.len();
            let packet = child.draw_packet();
            if let Some([x, y, resource, phase]) = view.layer(packet).string_err()? {
                commands.push(Command::Emission {
                    order: packet[1],
                    position: [
                        (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                        (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                    ],
                    resource,
                    phase,
                });
            }
            child_admissions.push((
                slot,
                child.order,
                SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                },
            ));
        }
        let mut pending_layers = Vec::with_capacity(6);
        let mut layer_admissions = Vec::with_capacity(6);
        for call in calls.layers.into_iter().flatten() {
            let packet = call.packet();
            let before = commands.len();
            if let Some(projected) = view.layer(packet).string_err()? {
                let [x, y, resource, phase] = projected;
                let background = match resource & 0xffff {
                    1 => false,
                    2 => true,
                    _ => return Err("Unbound selected plain scene resource.".to_owned()),
                };
                let sprite = if background {
                    &self.background
                } else {
                    &self.layer
                };
                let (index, copies) = sprite.as_ref().map_err(Clone::clone)?.copies(
                    [
                        (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                        (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                    ],
                    phase,
                    resource,
                    clip,
                )?;
                commands.push(Command::Plain {
                    order: packet[1],
                    background,
                    index,
                    copies,
                });
                pending_layers.push((packet, projected));
            }
            layer_admissions.push(SceneAdmission {
                order: packet[1],
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 36)
                } else {
                    SceneDraw::Empty(36)
                },
            });
        }
        //45ab20 emits terrain, then layer loop, gradient, regions.45b1b0
        //appends Debris before broadcasting its children. Projection rejects
        //only painting; every original pointer remains in the common sort.
        let mut root_admissions = vec![SceneAdmission {
            order: calls.terrain[0],
            draw: SceneDraw::Terrain,
        }];
        root_admissions.extend(layer_admissions);
        root_admissions.extend(gradient_admission);
        root_admissions.extend(region_admissions);
        root_admissions.extend(debris_admissions);
        root_admissions.extend(cloud_admissions);
        let terrain = view
            .terrain(calls.terrain)
            .string_err()?
            .and_then(|[x, y, rows, flags]| {
                if rows <= 0 || !(1..=3).contains(&(flags & 0xffff)) {
                    return None;
                }
                bitmap_copy(
                    [x.wrapping_add(offset[0]), y.wrapping_add(offset[1])],
                    [1920, rows.min(696)],
                    [0, 0],
                    flags & 0x400000 == 0,
                    clip,
                )
            });
        self.diagnostic = None;
        self.pending_layers = pending_layers;
        self.commands = commands;
        self.root_admissions = root_admissions;
        self.child_admissions = child_admissions;
        self.terrain = terrain;
        let frame = Frame {
            size,
            origin: viewport.center() - ui::vec2(offset[0] as f32, offset[1] as f32) * scale,
            scale,
        };
        self.frame = Some(frame);
        self.world_view = Some(SceneWorldView { view, frame });
        Ok(true)
    }

    pub(in crate::hotseat_match) fn world_view(&self) -> Option<SceneWorldView> {
        self.world_view
    }

    ///Borrow the SAME terrain texture through the original positive/capped
    ///line-count clip. There is no second terrain bitmap, mask or water plane.
    pub(in crate::hotseat_match) fn terrain_painter(&self, painter: &Painter) -> Painter {
        let rect = match (self.frame, self.terrain) {
            (Some(frame), Some(copy)) => {
                let [left, top, right, bottom] = copy.destination.0;
                Rect::from_min_max(
                    frame.origin + ui::vec2(left as f32, top as f32) * frame.scale,
                    frame.origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                )
            }
            _ => Rect::NOTHING,
        };
        let clipped = painter.with_clip_rect(painter.clip_rect().intersect(rect));
        if self.terrain.is_some_and(|copy| !copy.source_color_key) {
            //The existing RGBA terrain has binary source-zero alpha. When
            //40ddb0 clears SRCCOLORKEY, original device0 is opaque black
            //(40b280 initialization); backing the same clipped texture with
            //black implements that exact operation without a second image.
            clipped.rect_filled(rect, 0.0, Color32::BLACK);
        }
        clipped
    }

    ///Keep the three recovered scene boundaries on the SAME normal painter.
    ///Lower water is behind actors; upper water is in front. Neither belongs
    ///after the peer-owned HUD or to a second full-screen overlay.
    pub(in crate::hotseat_match) fn paint(&mut self, painter: &Painter, pass: ScenePass) {
        let mut order: Vec<_> = (0..self.commands.len()).collect();
        super::queue::draw_order(&mut order, |&index| self.commands[index].order());
        for index in order {
            if pass.contains(self.commands[index].order()) {
                let bytes = match self.commands[index] {
                    Command::Fill { .. } => 32,
                    Command::Gradient { .. } => 20,
                    Command::Debris { .. } | Command::Plain { .. } | Command::Emission { .. } => 36,
                };
                let _ = self.paint_submission(painter, SceneDraw::Packet(index, bytes));
            }
        }
    }

    ///The off-world actor recipient reads these SAME original9dc0/4/8
    ///bounds, independently of the human camera's current pan/zoom.
    pub(in crate::hotseat_match) fn world_bounds(core: &MatchCore) -> [i32; 3] {
        let bounds = core.environment_controller;
        [
            bounds.left_fixed,
            (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
            bounds.top_fixed,
        ]
    }

    pub(in crate::hotseat_match) fn root_admissions(&self) -> &[SceneAdmission] {
        &self.root_admissions
    }

    pub(in crate::hotseat_match) fn child_admission(
        &self,
        slot: usize,
        order: u64,
    ) -> Result<SceneAdmission, String> {
        self.child_admissions
            .iter()
            .find(|(index, sequence, _)| *index == slot && *sequence == order)
            .map(|(_, _, packet)| *packet)
            .ok_or_else(|| {
                "The retained scene child has no matching prepared draw admission.".to_owned()
            })
    }

    ///Use the existing exact pointer permutation for one complete normal
    ///admission union. Empty/offscreen packets participate in this same sort.
    pub(in crate::hotseat_match) fn sort_submissions<T>(
        submissions: &mut [T],
        order: impl Fn(&T) -> u32,
    ) {
        super::queue::draw_order(submissions, order);
    }

    pub(in crate::hotseat_match) fn paint_submission(
        &mut self,
        painter: &Painter,
        draw: SceneDraw,
    ) -> Option<SceneSprite> {
        let frame = self.frame?;
        let SceneDraw::Packet(index, _) = draw else {
            return None;
        };
        match self.commands.get(index)? {
            Command::Fill {
                rect,
                color,
                palette_group,
                ..
            } => {
                let color =
                    palette_group.map_or(*color, |group| self.palette.colour(group, *color));
                let [left, top, right, bottom] = rect.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        frame.origin + ui::vec2(left as f32, top as f32) * frame.scale,
                        frame.origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                    ),
                    0.0,
                    Color32::from_rgb(color[0], color[1], color[2]),
                );
            }
            Command::Gradient { y, .. } => {
                if let Ok(gradient) = &mut self.gradient {
                    paint_gradient(painter, frame, *y, gradient);
                }
            }
            Command::Debris {
                position, phase, ..
            } => {
                if let Ok(debris) = &mut self.debris {
                    debris.paint(painter, frame, *position, *phase);
                }
            }
            Command::Plain {
                background,
                index,
                copies,
                ..
            } => {
                let sprite = if *background {
                    &mut self.background
                } else {
                    &mut self.layer
                };
                if let Ok(sprite) = sprite {
                    sprite.paint(painter, frame, *index, copies);
                }
            }
            Command::Emission {
                position,
                resource,
                phase,
                ..
            } => {
                return Some(SceneSprite {
                    origin: frame.origin,
                    scale: frame.scale,
                    position: *position,
                    resource: *resource,
                    phase: *phase,
                });
            }
        }
        None
    }

    pub(in crate::hotseat_match) fn emitted_sprites(
        &self,
    ) -> impl Iterator<Item = SceneSprite> + '_ {
        self.frame.into_iter().flat_map(move |frame| {
            self.commands.iter().filter_map(move |command| {
                if let Command::Emission {
                    position,
                    resource,
                    phase,
                    ..
                } = command
                {
                    Some(SceneSprite {
                        origin: frame.origin,
                        scale: frame.scale,
                        position: *position,
                        resource: *resource,
                        phase: *phase,
                    })
                } else {
                    None
                }
            })
        })
    }

    pub(in crate::hotseat_match) fn apply_video_detail(
        &mut self,
        choice: crate::scene_detail::Selection,
    ) {
        self.detail = Some(i32::from(choice.detail()));
    }
}

fn paint_gradient(painter: &Painter, frame: Frame, y: i32, gradient: &mut Gradient) {
    let texture = gradient.texture.get_or_insert_with(|| {
        painter.ctx().load_texture(
            "normal-selected-gradient",
            gradient
                .palette_cache
                .image([64, usize::from(gradient.height)], &gradient.rgba),
            ui::TextureOptions::NEAREST,
        )
    });
    let block = 32.min(i32::from(gradient.height)).min(frame.size[1]);
    let clip = PixelRect([0, 0, frame.size[0], frame.size[1]]);
    for row in (0..i32::from(gradient.height)).step_by(block as usize) {
        let rows = block.min(i32::from(gradient.height) - row);
        if y.wrapping_add(row) >= frame.size[1] || y.wrapping_add(row).wrapping_add(block) <= 0 {
            continue;
        }
        for x in (0..frame.size[0]).step_by(64) {
            if let Some(copy) =
                bitmap_copy([x, y.wrapping_add(row)], [64, rows], [0, row], false, clip)
            {
                let [left, top, right, bottom] = copy.destination.0;
                let [sx, sy, sr, sb] = copy.source.0;
                painter.image(
                    texture.id(),
                    Rect::from_min_max(
                        frame.origin + ui::vec2(left as f32, top as f32) * frame.scale,
                        frame.origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                    ),
                    Rect::from_min_max(
                        ui::pos2(sx as f32 / 64.0, sy as f32 / f32::from(gradient.height)),
                        ui::pos2(sr as f32 / 64.0, sb as f32 / f32::from(gradient.height)),
                    ),
                    Color32::WHITE,
                );
            }
        }
    }
}
