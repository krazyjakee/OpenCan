//! Retained supplied terrain and a posed sprite with optional manual walking.
//!
//! This is prepared scene composition, without spawn rules, full movement physics,
//! team state or animation timing. Repainting never reads or decodes an asset.

use std::fmt;

use w2_render::indexed::IndexedDirection;
use w2_render::placement::SpritePlacement;

use crate::airborne_preview::{
    AirborneFrames, AirborneFramesError, AirbornePreview, AirbornePreviewError, AirborneStatus,
};
pub use crate::airborne_services::PreviewServiceError;
use crate::airborne_services::{AirborneServices, PreviewServiceState};
use w2_sim::body_contact::BodyContactParameters;
use w2_sim::dry_motion_update::{DryMotionRegistryWords, DryMotionWords};
use w2_sim::motion_step::MotionVelocity;
use w2_sim::worm_contact::WormContactWords;
use w2_sim::worm_landing::WormLandingWords;
use w2_sim::worm_state_entry::WormStateEntryWords;

use crate::indexed_preview::{IndexedPreviewError, decode_indexed_preview};
use crate::preview::{MAX_PREVIEW_BYTES, PreviewImage};
use crate::scene_atlas::{MAX_ATLAS_FRAMES, SceneAtlas};
use crate::scene_batch::{MAX_SCENE_INSTANCES, SceneBatch, SceneInstance};
use crate::sprite_preview::{SpritePreviewError, SpritePreviewInfo, decode_sprite_preview};
use crate::terrain_source::{OwnedTerrain, TerrainSource, TerrainSourceError};
use crate::walk_preview::{WalkPreview, WalkPreviewError, project_flat_walk};
use w2_sim::ground_step::GroundPosition;
use w2_sim::walk::{WalkInput, WalkOutcome, WalkState};

const LABEL: &str = "Supplied terrain with an explicit sprite preview pose.";

/// Exact virtual archive name retained by the supplied Gfx.dir.
pub const DEFAULT_WORM_ENTRY: &str = r"data\spr\wwalk.spr";

/// An explicit integer preview pose, convertible exactly to signed 16.16 words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneAnchor {
    pub x: i16,
    pub y: i16,
}

/// Explicit ordered preview placement; no entity identity or simulation rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenePreviewPose {
    pub position: GroundPosition,
    /// Supported flat selection uses the low phase word, as in WalkPreview.
    pub phase: u32,
    pub direction: IndexedDirection,
}

/// A nonempty, clipped region of the retained scene image, in source pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneRegion {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

impl SceneRegion {
    fn union(self, other: Self) -> Self {
        let left = self.left.min(other.left);
        let top = self.top.min(other.top);
        Self {
            left,
            top,
            width: (self.left + self.width).max(other.left + other.width) - left,
            height: (self.top + self.height).max(other.top + other.height) - top,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SceneError {
    SourceTooLarge { bytes: usize },
    Terrain(TerrainSourceError),
    Walking(WalkPreviewError),
    WalkingUnavailable,
    AirborneFrames(AirborneFramesError),
    Airborne(AirbornePreviewError<PreviewServiceError>),
    Colors(IndexedPreviewError),
    Sprite(SpritePreviewError),
    ColorDimensionMismatch { colors: [u16; 2], terrain: [u16; 2] },
    AllocationFailed { bytes: usize },
    Presentation(&'static str),
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceTooLarge { bytes } => write!(
                f,
                "Scene resource has {bytes} bytes; the limit is {MAX_PREVIEW_BYTES}."
            ),
            Self::Presentation(message) => f.write_str(message),
            Self::Walking(error) => error.fmt(f),
            Self::AirborneFrames(error) => error.fmt(f),
            Self::Airborne(error) => error.fmt(f),
            Self::WalkingUnavailable => f.write_str(
                "Walking preview needs the supported flat-walk sprite and footprint metadata.",
            ),
            Self::Terrain(TerrainSourceError::Landscape(_)) => {
                f.write_str("Could not load the landscape. Choose a complete supported LND file.")
            }
            Self::Terrain(error) => write!(f, "Could not prepare scene terrain: {error}"),
            Self::Colors(error) => write!(f, "Could not prepare scene colors: {error}"),
            Self::Sprite(error) => write!(f, "Could not prepare scene sprite: {error}"),
            Self::ColorDimensionMismatch { colors, terrain } => write!(
                f,
                "Terrain colors {colors:?} differ from the overlap plane {terrain:?}."
            ),
            Self::AllocationFailed { bytes } => {
                write!(f, "Could not reserve {bytes} bytes for the scene.")
            }
        }
    }
}

impl std::error::Error for SceneError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Terrain(error) => Some(error),
            Self::Walking(error) => Some(error),
            Self::AirborneFrames(error) => Some(error),
            Self::Airborne(error) => Some(error),
            Self::Colors(error) => Some(error),
            Self::Sprite(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct WorldScene {
    resource_identity: Option<crate::resource_identity::SceneResourceIdentity>,
    terrain: OwnedTerrain,
    base: PreviewImage,
    sprite: PreviewImage,
    sprite_info: SpritePreviewInfo,
    image: PreviewImage,
    anchor: SceneAnchor,
    walk: Option<WalkPreview>,
    walking_frame_count: usize,
    airborne_frames: Option<AirborneFrames>,
    airborne: Option<AirbornePreview>,
    airborne_services: PreviewServiceState,
    sprite_region: Option<SceneRegion>,
    atlas: SceneAtlas,
    batch: SceneBatch,
    instances: Vec<SceneInstance>,
}

impl WorldScene {
    /// Decode supplied records once and prepare their owned bounded scene state.
    ///
    /// Both RGBA adapters enforce the existing 2 Mi-pixel / 8 MiB image limit.
    /// The composed output is one additional fallibly allocated terrain image.
    /// Stored scalar border flags prepare only the owned authoritative mask;
    /// original colors stay unchanged. No original source lifetime is retained.
    pub fn prepare(
        landscape: &[u8],
        sprite: &[u8],
        anchor: SceneAnchor,
    ) -> Result<Self, SceneError> {
        for bytes in [landscape, sprite] {
            if bytes.len() > MAX_PREVIEW_BYTES {
                return Err(SceneError::SourceTooLarge { bytes: bytes.len() });
            }
        }
        let source = TerrainSource::parse(landscape).map_err(SceneError::Terrain)?;
        Self::prepare_from_source(source, landscape.len(), sprite, anchor)
    }

    pub(crate) fn prepare_from_source(
        source: TerrainSource<'_>,
        landscape_bytes: usize,
        sprite: &[u8],
        anchor: SceneAnchor,
    ) -> Result<Self, SceneError> {
        for bytes in [landscape_bytes, sprite.len()] {
            if bytes > MAX_PREVIEW_BYTES {
                return Err(SceneError::SourceTooLarge { bytes });
            }
        }
        let colors = &source.landscape().images[0];
        let layout = source.mask().layout();
        if colors.width != layout.width() || colors.height != layout.height() {
            return Err(SceneError::ColorDimensionMismatch {
                colors: [colors.width, colors.height],
                terrain: [layout.width(), layout.height()],
            });
        }
        let base = decode_indexed_preview(colors).map_err(SceneError::Colors)?;
        let decoded = decode_sprite_preview(sprite).map_err(SceneError::Sprite)?;
        let atlas = SceneAtlas::prepare(std::slice::from_ref(&decoded))
            .map_err(|error| SceneError::Presentation(error.message()))?;
        let batch = SceneBatch::new().map_err(|error| SceneError::Presentation(error.message()))?;
        let mut instances = Vec::new();
        instances
            .try_reserve_exact(MAX_SCENE_INSTANCES)
            .map_err(|_| SceneError::AllocationFailed {
                bytes: MAX_SCENE_INSTANCES * std::mem::size_of::<SceneInstance>(),
            })?;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(base.rgba.len())
            .map_err(|_| SceneError::AllocationFailed {
                bytes: base.rgba.len(),
            })?;
        rgba.extend_from_slice(&base.rgba);
        let mut label = String::new();
        label
            .try_reserve_exact(LABEL.len())
            .map_err(|_| SceneError::AllocationFailed { bytes: LABEL.len() })?;
        label.push_str(LABEL);
        let image = PreviewImage {
            width: base.width,
            height: base.height,
            rgba,
            label,
        };
        let mut terrain = source.into_owned();
        terrain.prepare_borders(false);
        let mut scene = Self {
            resource_identity: None,
            terrain,
            base,
            sprite: decoded.image,
            sprite_info: decoded.info,
            image,
            anchor,
            walk: None,
            walking_frame_count: 1,
            airborne_frames: None,
            airborne: None,
            airborne_services: PreviewServiceState::default(),
            sprite_region: None,
            atlas,
            batch,
            instances,
        };
        scene.repaint();
        Ok(scene)
    }

    /// Prepare the supported flat walking/footprint profile without a clock.
    pub fn prepare_with_walk(
        landscape: &[u8],
        sprite: &[u8],
        masks: &[u8],
        anchor: SceneAnchor,
    ) -> Result<Self, SceneError> {
        let mut scene = Self::prepare(landscape, sprite, anchor)?;
        scene.walk = Some(
            WalkPreview::prepare(
                sprite,
                masks,
                GroundPosition::new(i32::from(anchor.x) << 16, i32::from(anchor.y) << 16),
            )
            .map_err(SceneError::Walking)?,
        );
        scene.atlas = SceneAtlas::prepare(
            scene
                .walk
                .as_ref()
                .expect("prepared walking")
                .retained_frames(),
        )
        .map_err(|error| SceneError::Presentation(error.message()))?;
        scene.walking_frame_count = scene.atlas.frame_count();
        scene.sprite.rgba = Vec::new();
        scene.repaint();
        Ok(scene)
    }

    /// Add exactly the selected 2e/1f/22 phase-zero resources to the retained atlas.
    /// This enables a manual reference-profile diagnostic, without a game clock.
    pub fn prepare_with_airborne(
        landscape: &[u8],
        sprite: &[u8],
        masks: &[u8],
        airborne: [&[u8]; 3],
        anchor: SceneAnchor,
    ) -> Result<Self, SceneError> {
        let frames = AirborneFrames::prepare(airborne[0], airborne[1], airborne[2])
            .map_err(SceneError::AirborneFrames)?;
        let mut scene = Self::prepare_with_walk(landscape, sprite, masks, anchor)?;
        let walking = scene
            .walk
            .as_ref()
            .expect("prepared walking")
            .retained_frames();
        let mut refs = [&walking[0]; MAX_ATLAS_FRAMES];
        for (slot, frame) in refs.iter_mut().zip(walking.iter().chain(frames.frames())) {
            *slot = frame;
        }
        scene.atlas = SceneAtlas::prepare_refs(&refs[..walking.len() + 3])
            .map_err(|error| SceneError::Presentation(error.message()))?;
        scene.airborne_frames = Some(frames);
        scene.repaint();
        Ok(scene)
    }

    pub fn airborne_preview(&self) -> Option<&AirbornePreview> {
        self.airborne.as_ref()
    }
    pub fn airborne_active(&self) -> bool {
        self.airborne
            .as_ref()
            .is_some_and(|preview| preview.status() == AirborneStatus::Active)
    }
    pub fn walking_available(&self) -> bool {
        self.walk.is_some() && self.airborne.is_none()
    }

    pub fn walk_state(&self) -> Option<&WalkState> {
        self.walk.as_ref().map(WalkPreview::state)
    }

    /// Apply one explicit preview command. Redraws never advance this state.
    pub fn step_walk(&mut self, input: WalkInput) -> Result<WalkOutcome, SceneError> {
        if self.airborne.is_some() {
            return Err(SceneError::Presentation(
                "Reset the preview pose before walking again.",
            ));
        }
        let walk = self.walk.as_mut().ok_or(SceneError::WalkingUnavailable)?;
        let outcome = match walk.step(input, self.terrain.mask()) {
            Ok(outcome) => outcome,
            Err(error) => {
                let Some(handoff) = walk
                    .take_fall_handoff()
                    .filter(|_| self.airborne_frames.is_some())
                else {
                    return Err(SceneError::Walking(error));
                };
                // Candidate pose/mode comes from the original walking helper.
                // Remaining inputs are an explicit diagnostic profile, not spawn rules.
                let (words, registry) = reference_airborne_inputs(handoff.state);
                let mut preview = AirbornePreview::new(words, registry);
                self.airborne_services = PreviewServiceState::default();
                let result = preview.begin(&mut AirborneServices::new(
                    walk,
                    self.terrain.mask(),
                    &mut self.airborne_services,
                ));
                self.airborne = Some(preview);
                self.sync_airborne_pose();
                result.map_err(SceneError::Airborne)?;
                return Ok(handoff.outcome);
            }
        };
        let state = walk.state();
        self.anchor = SceneAnchor {
            x: (state.x >> 16) as i16,
            y: (state.y >> 16) as i16,
        };
        self.repaint();
        Ok(outcome)
    }

    /// Apply one manual dry update; counters and animation phase remain supplied.
    /// Earlier pose/provider effects are retained when unsupported contact stops it.
    pub fn step_airborne(&mut self) -> Result<(), SceneError> {
        let preview = self.airborne.as_mut().ok_or(SceneError::Presentation(
            "Walk off unsupported ground before stepping the airborne preview.",
        ))?;
        let walk = self
            .walk
            .as_ref()
            .expect("airborne requires footprint banks");
        let result = preview.step(&mut AirborneServices::new(
            walk,
            self.terrain.mask(),
            &mut self.airborne_services,
        ));
        self.sync_airborne_pose();
        match result {
            Ok(w2_sim::dry_motion_update::DryMotionOutcome::UnsupportedContact { .. }) => {
                Err(SceneError::Presentation(
                    "Airborne preview stopped at an unsupported side contact; reset its pose.",
                ))
            }
            Ok(_) => Ok(()),
            Err(error) => Err(SceneError::Airborne(error)),
        }
    }

    fn sync_airborne_pose(&mut self) {
        if let Some(preview) = &self.airborne {
            let position = preview.words().contact.landing.position;
            self.anchor = SceneAnchor {
                x: (position.x >> 16) as i16,
                y: (position.y >> 16) as i16,
            };
        }
        self.repaint();
    }

    pub fn image(&self) -> &PreviewImage {
        &self.image
    }

    /// Current clipped sprite bounds for presentation labels, in source pixels.
    pub fn visible_sprite_region(&self) -> Option<SceneRegion> {
        self.sprite_region
    }

    pub fn terrain(&self) -> &OwnedTerrain {
        &self.terrain
    }

    /// Identity of the immutable source bytes decoded into this scene's caches.
    /// Direct synthetic preparation remains unbound until a source owner attaches it.
    pub fn resource_identity(&self) -> Option<&crate::resource_identity::SceneResourceIdentity> {
        self.resource_identity.as_ref()
    }

    pub(crate) fn bind_resource_identity(
        &mut self,
        identity: crate::resource_identity::SceneResourceIdentity,
    ) {
        self.resource_identity = Some(identity);
    }

    pub fn sprite_info(&self) -> SpritePreviewInfo {
        if let Some(frame) = self
            .airborne
            .as_ref()
            .and_then(|preview| preview.frame_ordinal())
            .and_then(|ordinal| self.airborne_frames.as_ref()?.frame(ordinal))
        {
            return frame.info;
        }
        self.walk
            .as_ref()
            .map_or(self.sprite_info, WalkPreview::frame_info)
    }

    pub fn anchor(&self) -> SceneAnchor {
        self.anchor
    }

    /// All i16 poses are representable; off-canvas sprites clip successfully.
    /// Reuses retained storage and restores immutable terrain before drawing.
    pub fn set_anchor(&mut self, anchor: SceneAnchor) -> Result<(), SceneError> {
        if self.anchor != anchor || self.airborne.is_some() {
            self.airborne = None;
            self.airborne_services = PreviewServiceState::default();
            self.anchor = anchor;
            if let Some(walk) = self.walk.as_mut() {
                walk.reset_position(GroundPosition::new(
                    i32::from(anchor.x) << 16,
                    i32::from(anchor.y) << 16,
                ));
            }
            self.repaint();
        }
        Ok(())
    }

    /// Terrain-only presentation pixels; authoritative collision rows stay separate.
    pub(crate) fn terrain_image(&self) -> &PreviewImage {
        &self.base
    }

    /// Immutable atlas uploaded once for this prepared scene.
    pub(crate) fn atlas(&self) -> &SceneAtlas {
        &self.atlas
    }

    /// Current ordered quads for one mesh/atlas texture, without CPU recomposition.
    pub(crate) fn sprite_batch(&self) -> &SceneBatch {
        &self.batch
    }

    pub(crate) fn instance_for_pose(&self, pose: ScenePreviewPose) -> SceneInstance {
        let frame = (((pose.phase & 0xffff) * self.walking_frame_count as u32) >> 16) as usize;
        let info = self
            .atlas
            .frame(frame)
            .expect("bounded phase selects retained frame")
            .info;
        SceneInstance {
            frame,
            placement: SpritePlacement {
                world_x: pose.position.x,
                world_y: pose.position.y,
                center_x: 0,
                center_y: 0,
                offset_x: info.offset_x,
                offset_y: info.offset_y,
                direction: pose.direction,
            },
        }
    }

    fn repaint(&mut self) -> bool {
        self.instances.clear();
        if let Some(preview) = self.airborne.as_ref()
            && let Some(ordinal) = preview.frame_ordinal()
        {
            let frame = self.walking_frame_count + ordinal;
            let info = self
                .atlas
                .frame(frame)
                .expect("prepared airborne frame")
                .info;
            let position = preview.words().contact.landing.position;
            self.instances.push(SceneInstance {
                frame,
                placement: SpritePlacement {
                    world_x: position.x,
                    world_y: position.y,
                    center_x: 0,
                    center_y: 0,
                    offset_x: info.offset_x,
                    offset_y: info.offset_y,
                    direction: IndexedDirection::Forward,
                },
            });
        } else {
            let pose = match self.walk.as_ref() {
                Some(walk) => {
                    let pose = project_flat_walk(walk.state());
                    ScenePreviewPose {
                        position: pose.position,
                        phase: pose.phase,
                        direction: if pose.resource & 0x40000 != 0 {
                            IndexedDirection::ReverseX
                        } else {
                            IndexedDirection::Forward
                        },
                    }
                }
                None => ScenePreviewPose {
                    position: fixed_position(self.anchor),
                    phase: 0,
                    direction: IndexedDirection::Forward,
                },
            };
            self.instances.push(self.instance_for_pose(pose));
        }
        if !self
            .batch
            .update(
                &self.atlas,
                &self.instances,
                [self.image.width, self.image.height],
            )
            .expect("prepared bounded scene instances and atlas")
        {
            return false;
        }
        let region = self.batch.bounds().map(|rect| SceneRegion {
            left: rect[0],
            top: rect[1],
            width: rect[2] - rect[0],
            height: rect[3] - rect[1],
        });
        let changed = match (self.sprite_region, region) {
            (Some(previous), Some(next)) => Some(previous.union(next)),
            (previous, next) => previous.or(next),
        };
        if let Some(changed) = changed {
            for y in changed.top..changed.top + changed.height {
                let start = (y * usize::from(self.image.width) + changed.left) * 4;
                let end = start + changed.width * 4;
                self.image.rgba[start..end].copy_from_slice(&self.base.rgba[start..end]);
            }
        }
        self.sprite_region = region;
        self.batch
            .paint_rgba(&self.atlas, &mut self.image.rgba)
            .expect("prepared scene extent and atlas slots");
        true
    }
}

/// Manual diagnostic inputs: captured coefficients/forces and raw boundary from
/// one initialized reference profile (WORM_MOTION_INPUTS.md). Zero velocities,
/// counters, flags and owned identities are preview configuration. This does
/// not initialize an original worm, inherit walking velocity or advance time.
fn reference_airborne_inputs(state: WalkState) -> (DryMotionWords, DryMotionRegistryWords) {
    (
        DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 9,
                        word_8c: state.mode.raw(),
                        word_a0: 0x10000,
                        word_104: 0,
                        word_130: 0,
                        word_134: 0,
                        word_138: 0,
                        word_154: 0,
                        word_18c: 0,
                        word_210: 0,
                        word_22c: 0,
                        word_2a0: 0,
                        velocity_y: 0,
                    },
                    position: state.position(),
                    velocity_x: 0,
                    angle_d4: 0,
                    angular_velocity_e0: 0,
                    wake_f4: 0,
                    word_224: 0,
                    word_228: 0,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: 0x9999,
                    vertical_scale: 0,
                    tangent_scale: 0xf851,
                },
                response_word_88: 1,
                contact_velocity: MotionVelocity { x: 0, y: 0 },
                word_19c: 0,
                word_1a0: 0,
            },
            word_84: 1,
            word_90: 0,
            word_98: 0x100000,
            word_a4: 0,
            word_a8: 0x10000,
            word_7c: 0xe46200,
            word_128: 1,
            word_f8: 0,
            word_fc: 0,
            word_100: 0,
        },
        DryMotionRegistryWords {
            word_330: 0,
            waterline_334: 696,
            word_338: 0x3d70,
            word_33c: -3744,
            slot_index: 0,
            accepted_counter_268: 0,
            context_9d1d: 0,
        },
    )
}

fn fixed_position(anchor: SceneAnchor) -> GroundPosition {
    GroundPosition::new(
        i32::from(anchor.x).wrapping_shl(16),
        i32::from(anchor.y).wrapping_shl(16),
    )
}

#[cfg(test)]
pub(crate) mod tests;
