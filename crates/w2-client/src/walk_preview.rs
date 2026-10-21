//! Manual flat-walking preview with a bounded terrain-only contact profile.
//!
//! The caller binds the flat `wwalk.spr` resource. A cropped nonzero glyph and
//! verified mono overlap supply contacts; the original holder/entity registry,
//! falling physics, spawn rules and event scheduling remain outside this view.

use std::fmt;

use w2_formats::image::{ImageDepth, ImageRecord, ImageRecordError};
use w2_formats::sprite::SpriteEnvelope;
use w2_formats::sprite_layout::SpriteLayout;
use w2_formats::sprite_select::select_frame;
use w2_sim::contact_registry::{
    ContactRegistryError, MAX_REGISTRY_BODIES, PreparedContacts, RegistryActor, RegistryBody,
};
use w2_sim::ground_step::{GroundPosition, GroundStepError, ground_step};
use w2_sim::holder_overlap::{WordOverlapError, overlap_words};
use w2_sim::terrain::{MaskError, MaskLayout, MonoMask};
use w2_sim::walk::{
    WALK_SPRITE_ID, WalkDirection, WalkError, WalkInput, WalkMode, WalkOutcome, WalkState,
};

use crate::preview::{MAX_PREVIEW_BYTES, MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS};
use crate::sprite_preview::{
    SpritePreview, SpritePreviewError, SpritePreviewInfo, decode_sprite_preview_at_phase,
};

const FRAME_BUCKETS: usize = 15;
const FOOTPRINT_WIDTH: u16 = 9;
const FOOTPRINT_HEIGHT: u16 = 16;
const FOOTPRINT_BYTES: usize = 64;
const CROP_LEFT: usize = 13;
const CROP_TOP: usize = 10;
const HOTSPOT_X: i32 = 4;
const HOTSPOT_Y: i32 = 9;

/// An ordinary mono holder in an explicitly supplied contact category.
///
/// The input slice preserves slot order within each category. Coordinates are
/// the holder's signed 16.16 origin; the image remains borrowed and immutable.
/// Actor-shaped banked holders need a separate verified comparison profile.
#[derive(Clone, Copy, Debug)]
pub struct WalkContact<'a> {
    pub category: u8,
    pub enabled: bool,
    pub position: GroundPosition,
    pub image: MonoMask<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WalkPreviewError {
    InputTooLarge {
        bytes: usize,
        maximum: usize,
    },
    Masks(ImageRecordError),
    UnsupportedMaskDepth(ImageDepth),
    FootprintOutsideImage {
        width: u16,
        height: u16,
    },
    Mask(MaskError),
    WordOverlap(WordOverlapError),
    Registry(ContactRegistryError<WordOverlapError>),
    TooManyContacts {
        count: usize,
        maximum: usize,
    },
    InvalidContactCategory {
        index: usize,
        category: u8,
    },
    Sprite(SpritePreviewError),
    UnsupportedSpriteProfile {
        frame_count: u16,
        selection_flags: u16,
    },
    CacheTooLarge {
        bytes: usize,
        maximum: usize,
    },
    AllocationFailed {
        bytes: usize,
    },
    UnsupportedSpriteId(u32),
    Walk(WalkError<GroundStepError>),
    UnsupportedGround {
        outcome: WalkOutcome,
    },
}

impl fmt::Display for WalkPreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { bytes, maximum } => {
                write!(
                    f,
                    "Walking resource has {bytes} bytes; the limit is {maximum}."
                )
            }
            Self::Masks(error) => write!(f, "Could not read the walking footprint: {error}"),
            Self::UnsupportedMaskDepth(_) => {
                f.write_str("Walking requires an indexed footprint image.")
            }
            Self::FootprintOutsideImage { width, height } => write!(
                f,
                "The {width} × {height} footprint image does not contain the supported crop."
            ),
            Self::Mask(error) => write!(f, "Could not prepare footprint rows: {error}"),
            Self::WordOverlap(error) => write!(f, "Could not query footprint contact: {error}"),
            Self::Registry(error) => write!(f, "Could not prepare walking contacts: {error}"),
            Self::TooManyContacts { count, maximum } => write!(
                f,
                "Walking has {count} contact holders; the limit is {maximum}."
            ),
            Self::InvalidContactCategory { index, category } => write!(
                f,
                "Walking contact {index} has unsupported category {category}."
            ),
            Self::Sprite(error) => write!(f, "Could not prepare walking frames: {error}"),
            Self::UnsupportedSpriteProfile { .. } => {
                f.write_str("The sprite does not use the supported flat-walking frame profile.")
            }
            Self::CacheTooLarge { bytes, maximum } => write!(
                f,
                "Walking frames need {bytes} color bytes; the limit is {maximum}."
            ),
            Self::AllocationFailed { bytes } => write!(
                f,
                "Could not reserve {bytes} bytes for the walking preview."
            ),
            Self::UnsupportedSpriteId(_) => {
                f.write_str("Walking preview supports only the flat walking resource.")
            }
            Self::Walk(error) => write!(f, "Could not step the walking preview: {error}"),
            Self::UnsupportedGround { .. } => f.write_str(
                "Place the preview on supported terrain; the previous pose has been retained.",
            ),
        }
    }
}

impl std::error::Error for WalkPreviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Masks(error) => Some(error),
            Self::Mask(error) => Some(error),
            Self::WordOverlap(error) => Some(error),
            Self::Registry(error) => Some(error),
            Self::Sprite(error) => Some(error),
            Self::Walk(error) => Some(error),
            _ => None,
        }
    }
}

/// Flat resource-0x25 draw outputs, separate from the accepted contact pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkDrawPose {
    pub position: GroundPosition,
    pub resource: u32,
    pub phase: u32,
}

/// Project the supported flat walking profile from original 0x41c0c0.
///
/// The original flat-selector slope word is fixed at zero in this profile.
/// Walking draws at the cycle origin; accepted contact X is retained separately.
/// Positive direction flips bit 0x40000. No state or phase is advanced here.
pub fn project_flat_walk(state: &WalkState) -> WalkDrawPose {
    WalkDrawPose {
        position: GroundPosition {
            x: if state.mode == WalkMode::Walking {
                state.origin
            } else {
                state.x
            },
            y: state.y,
        },
        resource: WALK_SPRITE_ID
            ^ if state.direction == WalkDirection::Right {
                0x40000
            } else {
                0
            },
        phase: state.phase,
    }
}

/// Original cropped holder owns 32 zero-initialized, horizontally shifted banks.
#[derive(Debug)]
struct FootprintBanks {
    layouts: [MaskLayout; 32],
    rows: [[u8; 128]; 32],
}

impl FootprintBanks {
    fn prepare(layout: MaskLayout, rows: &[u8; FOOTPRINT_BYTES]) -> Result<Self, WalkPreviewError> {
        let source = MonoMask::new(layout, rows).map_err(WalkPreviewError::Mask)?;
        let mut banks = Self {
            layouts: [layout; 32],
            rows: [[0; 128]; 32],
        };
        for shift in 0..32 {
            let shifted = MaskLayout::aligned(FOOTPRINT_WIDTH + shift as u16, FOOTPRINT_HEIGHT)
                .map_err(WalkPreviewError::Mask)?;
            banks.layouts[shift] = shifted;
            for y in 0..usize::from(FOOTPRINT_HEIGHT) {
                for x in 0..usize::from(FOOTPRINT_WIDTH) {
                    if source.get(x as i32, y as i32) != 0 {
                        let column = x + shift;
                        banks.rows[shift][y * shifted.stride() + (column >> 3)] |=
                            1 << (column & 7);
                    }
                }
            }
        }
        Ok(banks)
    }

    fn overlap_relative(
        &self,
        terrain: MonoMask<'_>,
        dx: i32,
        dy: i32,
    ) -> Result<bool, WordOverlapError> {
        // Registry deltas are target pixel origin minus actor pixel origin.
        // Keep these integer differences: repacking them into 16.16 would lose
        // translations outside the signed sixteen-bit coordinate range.
        let left = dx.wrapping_neg().wrapping_sub(HOTSPOT_X);
        let top = dy.wrapping_neg().wrapping_sub(HOTSPOT_Y);
        let bank = (left as u32 & 31) as usize;
        let layout = self.layouts[bank];
        let source = MonoMask::new(layout, &self.rows[bank][..layout.storage_bytes()])
            .expect("private shifted footprint layouts retain their checked storage");
        overlap_words(terrain, source, left & !31, top)
    }
}

/// Owned footprint and immutable frames; no resource bytes or host services.
#[derive(Debug)]
pub struct WalkPreview {
    state: WalkState,
    banks: FootprintBanks,
    frames: Vec<SpritePreview>,
    pending_fall: Option<WalkFallHandoff>,
}

/// Computed unsupported-ground state, separate from the retained public pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WalkFallHandoff {
    pub state: WalkState,
    pub outcome: WalkOutcome,
}

impl WalkPreview {
    /// Prepare exactly 15 canonical phase samples and the supported atlas crop.
    ///
    /// Total retained RGBA is checked before decoding and bounded to 16 MiB.
    /// Each decoder keeps its existing 4 MiB input/16 MiB decoded-group limits.
    /// The 64 footprint bytes own only the 9 × 16 nonzero crop, with aligned rows.
    /// A one-frame synthetic sprite is also a constant valid preview profile.
    pub fn prepare(
        sprite: &[u8],
        masks: &[u8],
        position: GroundPosition,
    ) -> Result<Self, WalkPreviewError> {
        let (footprint_layout, footprint_rows) = footprint(masks)?;
        preflight_frames(sprite)?;
        let mut frames = Vec::new();
        let bytes = FRAME_BUCKETS * std::mem::size_of::<SpritePreview>();
        frames
            .try_reserve_exact(FRAME_BUCKETS)
            .map_err(|_| WalkPreviewError::AllocationFailed { bytes })?;
        for index in 0..FRAME_BUCKETS {
            frames.push(
                decode_sprite_preview_at_phase(sprite, canonical_phase(index))
                    .map_err(WalkPreviewError::Sprite)?,
            );
        }
        Ok(Self {
            state: WalkState::new(position),
            banks: FootprintBanks::prepare(footprint_layout, &footprint_rows)?,
            frames,
            pending_fall: None,
        })
    }

    /// Immutable already-decoded canonical frames for retained presentation.
    /// The renderer borrows these only while preparing its atlas.
    pub(crate) fn retained_frames(&self) -> &[SpritePreview] {
        &self.frames
    }

    pub fn state(&self) -> &WalkState {
        &self.state
    }

    /// Consume the latest command's computed fall once; no public pose changes.
    pub(crate) fn take_fall_handoff(&mut self) -> Option<WalkFallHandoff> {
        self.pending_fall.take()
    }

    /// Borrow the existing shifted holder kernel for composed preview contacts.
    pub(crate) fn overlap_relative(
        &self,
        terrain: MonoMask<'_>,
        dx: i32,
        dy: i32,
    ) -> Result<bool, WordOverlapError> {
        self.banks.overlap_relative(terrain, dx, dy)
    }

    #[cfg(test)]
    pub fn frame(&self) -> &crate::preview::PreviewImage {
        &self.frames[self.frame_bucket()].image
    }

    /// Frame metadata reports the actual explicit walk phase, not a clock.
    pub fn frame_info(&self) -> SpritePreviewInfo {
        let mut info = self.frames[self.frame_bucket()].info;
        info.phase = self.state.phase;
        info
    }

    /// Consume one manual command using an immutable supplied terrain plane.
    ///
    /// This is an explicit one-holder category profile, with terrain at origin
    /// zero. The ordered contact path excludes current overlap once and uses the
    /// same predicate for candidate blocking and position acceptance.
    ///
    /// Unsupported/falling outcomes retain all previous state and frames. No
    /// input read, asset decode, allocation, timer or terrain write occurs.
    pub fn step(
        &mut self,
        input: WalkInput,
        terrain: MonoMask<'_>,
    ) -> Result<WalkOutcome, WalkPreviewError> {
        self.step_with_contacts(
            input,
            1,
            &[WalkContact {
                category: 0,
                enabled: true,
                position: GroundPosition { x: 0, y: 0 },
                image: terrain,
            }],
        )
    }

    /// Consume one command against a fresh immutable ordinary-holder registry.
    ///
    /// Categories are caller supplied, not inferred game entity types. Selected
    /// categories scan from zero to 31, preserving input order within each one.
    /// Current overlaps are prepared using the current pose and excluded from
    /// all candidate/commit queries in this step. Disabled or unselected holders
    /// are skipped. Unsupported profiles retain the complete previous state.
    /// No host reads, allocation, terrain writes or original cache lifecycle are
    /// introduced. Other banked actor shapes remain outside this contact API.
    pub fn step_with_contacts(
        &mut self,
        input: WalkInput,
        categories: u32,
        contacts: &[WalkContact<'_>],
    ) -> Result<WalkOutcome, WalkPreviewError> {
        self.pending_fall = None;
        if input.sprite_id != WALK_SPRITE_ID {
            return Err(WalkPreviewError::UnsupportedSpriteId(input.sprite_id));
        }
        if contacts.len() > MAX_REGISTRY_BODIES {
            return Err(WalkPreviewError::TooManyContacts {
                count: contacts.len(),
                maximum: MAX_REGISTRY_BODIES,
            });
        }
        let mut bodies = [RegistryBody {
            id: 0,
            position: GroundPosition { x: 0, y: 0 },
            enabled: false,
        }; MAX_REGISTRY_BODIES];
        for (index, contact) in contacts.iter().enumerate() {
            if contact.category >= 32 {
                return Err(WalkPreviewError::InvalidContactCategory {
                    index,
                    category: contact.category,
                });
            }
            bodies[index] = RegistryBody {
                id: index as u32 + 1,
                position: contact.position,
                enabled: contact.enabled,
            };
        }
        let mut slots = [None; MAX_REGISTRY_BODIES];
        let mut starts = [0; 33];
        let mut length = 0;
        for (category, start) in starts[..32].iter_mut().enumerate() {
            *start = length;
            for (index, contact) in contacts.iter().enumerate() {
                if usize::from(contact.category) == category {
                    slots[length] = Some(index);
                    length += 1;
                }
            }
        }
        starts[32] = length;
        let buckets =
            core::array::from_fn(|category| &slots[starts[category]..starts[category + 1]]);
        let initial_flags = [false; MAX_REGISTRY_BODIES];
        let registry = PreparedContacts::prepare_for_query(
            RegistryActor {
                id: 0,
                current_position: self.state.position(),
                categories,
            },
            &bodies[..contacts.len()],
            &buckets,
            &initial_flags[..contacts.len()],
            categories,
            |index, dx, dy| self.banks.overlap_relative(contacts[index].image, dx, dy),
        )
        .map_err(contact_error)?;
        let candidate_blocked = |position: GroundPosition| {
            registry
                .first_contact(position, categories, |index, dx, dy| {
                    self.banks.overlap_relative(contacts[index].image, dx, dy)
                })
                // Baseline preparation validates each selected enabled holder.
                // Every private bank covers at most 32 word pairs. The snapshot
                // and query mask remain unchanged throughout this command.
                .expect("validated immutable contacts and bounded footprint banks")
                .is_some()
        };
        let mut next = self.state;
        let outcome = next
            .step(
                input,
                |position, delta, limit| {
                    ground_step(position, delta, limit, |x, y| {
                        candidate_blocked(GroundPosition { x, y })
                    })
                },
                |position| Ok(!candidate_blocked(position)),
            )
            .map_err(WalkPreviewError::Walk)?;
        if outcome.falling_requested {
            self.pending_fall = Some(WalkFallHandoff {
                state: next,
                outcome,
            });
            return Err(WalkPreviewError::UnsupportedGround { outcome });
        }
        self.state = next;
        Ok(outcome)
    }

    /// Reset the owned preview pose/cycle; this is not an original spawn rule.
    pub fn reset_position(&mut self, position: GroundPosition) {
        self.pending_fall = None;
        self.state = WalkState::new(position);
    }

    fn frame_bucket(&self) -> usize {
        (((self.state.phase & 0xffff) * FRAME_BUCKETS as u32) >> 16) as usize
    }
}

fn contact_error(error: ContactRegistryError<WordOverlapError>) -> WalkPreviewError {
    match error {
        ContactRegistryError::Overlap(error) => WalkPreviewError::WordOverlap(error),
        other => WalkPreviewError::Registry(other),
    }
}

fn canonical_phase(index: usize) -> u32 {
    (index as u32 * 0x1_0000).div_ceil(FRAME_BUCKETS as u32)
}

fn footprint(bytes: &[u8]) -> Result<(MaskLayout, [u8; FOOTPRINT_BYTES]), WalkPreviewError> {
    if bytes.len() > MAX_PREVIEW_BYTES {
        return Err(WalkPreviewError::InputTooLarge {
            bytes: bytes.len(),
            maximum: MAX_PREVIEW_BYTES,
        });
    }
    let atlas = ImageRecord::parse(bytes).map_err(WalkPreviewError::Masks)?;
    if atlas.depth != ImageDepth::Indexed8 {
        return Err(WalkPreviewError::UnsupportedMaskDepth(atlas.depth));
    }
    if usize::from(atlas.width) < CROP_LEFT + usize::from(FOOTPRINT_WIDTH)
        || usize::from(atlas.height) < CROP_TOP + usize::from(FOOTPRINT_HEIGHT)
    {
        return Err(WalkPreviewError::FootprintOutsideImage {
            width: atlas.width,
            height: atlas.height,
        });
    }
    let layout =
        MaskLayout::aligned(FOOTPRINT_WIDTH, FOOTPRINT_HEIGHT).map_err(WalkPreviewError::Mask)?;
    let mut rows = [0; FOOTPRINT_BYTES];
    for y in 0..usize::from(FOOTPRINT_HEIGHT) {
        for x in 0..usize::from(FOOTPRINT_WIDTH) {
            let source = (CROP_TOP + y) * atlas.row_bytes + CROP_LEFT + x;
            if atlas.rows[source] != 0 {
                rows[y * layout.stride() + (x >> 3)] |= 1 << (x & 7);
            }
        }
    }
    Ok((layout, rows))
}

fn preflight_frames(bytes: &[u8]) -> Result<(), WalkPreviewError> {
    let envelope = SpriteEnvelope::parse(bytes)
        .map_err(|error| WalkPreviewError::Sprite(SpritePreviewError::Envelope(error)))?;
    let layout = SpriteLayout::parse(&envelope)
        .map_err(|error| WalkPreviewError::Sprite(SpritePreviewError::Layout(error)))?;
    let aggregate = layout.aggregate();
    if aggregate.frame_count != 1
        && (aggregate.frame_count != FRAME_BUCKETS as u16 || aggregate.fields[0] & 3 != 1)
    {
        return Err(WalkPreviewError::UnsupportedSpriteProfile {
            frame_count: aggregate.frame_count,
            selection_flags: aggregate.fields[0],
        });
    }
    let mut total = 0_usize;
    for index in 0..FRAME_BUCKETS {
        let selected = select_frame(&layout, canonical_phase(index))
            .map_err(|error| WalkPreviewError::Sprite(SpritePreviewError::Selection(error)))?;
        let fail = WalkPreviewError::Sprite;
        if selected.width <= 0 || selected.height <= 0 {
            return Err(fail(SpritePreviewError::NonPositiveDimensions {
                width: selected.width,
                height: selected.height,
            }));
        }
        if selected.width > i32::from(MAX_PREVIEW_DIMENSION)
            || selected.height > i32::from(MAX_PREVIEW_DIMENSION)
        {
            return Err(fail(SpritePreviewError::DimensionTooLarge {
                width: selected.width,
                height: selected.height,
            }));
        }
        let pixels = (selected.width as usize)
            .checked_mul(selected.height as usize)
            .ok_or_else(|| fail(SpritePreviewError::SizeOverflow))?;
        if pixels > MAX_PREVIEW_PIXELS {
            return Err(fail(SpritePreviewError::TooManyPixels { pixels }));
        }
        total = total
            .checked_add(
                pixels
                    .checked_mul(4)
                    .ok_or_else(|| fail(SpritePreviewError::SizeOverflow))?,
            )
            .ok_or_else(|| fail(SpritePreviewError::SizeOverflow))?;
        if total > MAX_PREVIEW_BYTES {
            return Err(WalkPreviewError::CacheTooLarge {
                bytes: total,
                maximum: MAX_PREVIEW_BYTES,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
