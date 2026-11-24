//! Retained normal scene composition. Known original pixel recipients are
//! drawn from the same prepared theme through their distinct plain/ordinary
//! resource classes, on the same normal world painter.

mod frame;
mod gradient;
mod paint;

use super::{
    bitmap::{BitmapCopy, PixelRect},
    detail::{self, DetailInstance, SceneRandom},
    motion::SceneMotion,
    projection::SceneView,
};
use crate::StringErr;
use crate::hotseat_match::MatchCore;
use gradient::Gradient;
use w2_ui::{self as ui, Pos2};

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

    pub(in crate::hotseat_match) fn world_view(&self) -> Option<SceneWorldView> {
        self.world_view
    }
}
