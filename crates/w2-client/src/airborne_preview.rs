//! Retained manual airborne preview using explicitly supplied simulation words.
//!
//! Entry and single-update services remain caller-owned. This controller records
//! selected sprite requests at preview phase zero; it supplies no initialization,
//! force defaults, spawn, timer, counter increment or landing animation.

use std::fmt;

use w2_formats::sprite::SpriteEnvelope;
use w2_formats::sprite_layout::SpriteLayout;
use w2_formats::sprite_select::select_frame;
use w2_sim::dry_motion_update::{
    DryMotionError, DryMotionOutcome, DryMotionRegistryWords, DryMotionServices, DryMotionWords,
    dry_motion_update,
};
use w2_sim::ground_step::GroundPosition;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::worm_landing::{WormLandingServices, WormLandingWords};
use w2_sim::worm_state_entry::{
    WormStateEntryError, WormStateEntryServices, WormStateEntryWords, worm_state_entry,
};

use crate::preview::{MAX_PREVIEW_BYTES, MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS};
use crate::sprite_preview::{SpritePreview, SpritePreviewError, decode_sprite_preview_at_phase};

const RESOURCES: [u32; 3] = [0x2e, 0x1f, 0x22];

/// Local atlas ordinals, separate from the fifteen flat-walking phase buckets.
pub const fn airborne_frame_ordinal(resource: u32) -> Option<usize> {
    match resource {
        0x2e => Some(0),
        0x1f => Some(1),
        0x22 => Some(2),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirborneStatus {
    AwaitingEntry,
    Active,
    Stopped,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AirbornePreviewError<E> {
    UnsupportedEntryMode(u32),
    AlreadyBegun,
    NotActive,
    UnsupportedSpriteRequest(u32),
    Entry(WormStateEntryError<E>),
    Update(DryMotionError<E>),
}

impl<E: fmt::Display> fmt::Display for AirbornePreviewError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEntryMode(word) => {
                write!(formatter, "Unsupported preview entry mode {word:#x}.")
            }
            Self::AlreadyBegun => formatter.write_str("This airborne preview has already begun."),
            Self::NotActive => formatter
                .write_str("The airborne preview is stopped; reset it before another step."),
            Self::UnsupportedSpriteRequest(word) => write!(
                formatter,
                "Sprite request {word:#x} is outside the supported airborne frames."
            ),
            Self::Entry(error) => {
                write!(formatter, "Could not enter the airborne preview: {error}")
            }
            Self::Update(error) => {
                write!(formatter, "Could not step the airborne preview: {error}")
            }
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for AirbornePreviewError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Entry(error) => Some(error),
            Self::Update(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirbornePreview {
    words: DryMotionWords,
    registry: DryMotionRegistryWords,
    status: AirborneStatus,
    resource: Option<u32>,
}

impl AirbornePreview {
    /// Retain supplied words unchanged; entry requires a separate explicit call.
    pub fn new(words: DryMotionWords, registry: DryMotionRegistryWords) -> Self {
        Self {
            words,
            registry,
            status: AirborneStatus::AwaitingEntry,
            resource: None,
        }
    }

    pub fn words(&self) -> &DryMotionWords {
        &self.words
    }
    pub fn status(&self) -> AirborneStatus {
        self.status
    }
    pub fn frame_ordinal(&self) -> Option<usize> {
        self.resource.and_then(airborne_frame_ordinal)
    }

    /// Delegate actual 65/66 -> 7b entry. No other actor words are initialized.
    pub fn begin<S: DryMotionServices>(
        &mut self,
        services: &mut S,
    ) -> Result<(), AirbornePreviewError<S::Error>> {
        if self.status != AirborneStatus::AwaitingEntry {
            return Err(AirbornePreviewError::AlreadyBegun);
        }
        let mode = self.words.contact.landing.entry.word_8c;
        if !matches!(mode, 0x65 | 0x66) {
            return Err(AirbornePreviewError::UnsupportedEntryMode(mode));
        }
        let mut recording = RecordingServices {
            delegate: services,
            resource: &mut self.resource,
            unsupported: None,
        };
        let result = worm_state_entry(
            &mut self.words.contact.landing.entry,
            0x7b,
            self.registry.context_9d1d,
            &mut recording,
        );
        let unsupported = recording.unsupported;
        match result {
            Err(error) => {
                self.status = AirborneStatus::Stopped;
                Err(AirbornePreviewError::Entry(error))
            }
            Ok(_) => {
                if let Some(resource) = unsupported {
                    self.status = AirborneStatus::Stopped;
                    Err(AirbornePreviewError::UnsupportedSpriteRequest(resource))
                } else {
                    self.status = AirborneStatus::Active;
                    Ok(())
                }
            }
        }
    }

    /// Run one explicit update without altering the supplied registry counters.
    ///
    /// All preceding actor/provider effects survive errors or unsupported
    /// contacts. Those outcomes stop further manual steps. Entry 77 also stops
    /// stepping; its animation and subsequent state transitions are not supplied.
    pub fn step<S: DryMotionServices>(
        &mut self,
        services: &mut S,
    ) -> Result<DryMotionOutcome<S::Contact>, AirbornePreviewError<S::Error>> {
        if self.status != AirborneStatus::Active {
            return Err(AirbornePreviewError::NotActive);
        }
        let mut recording = RecordingServices {
            delegate: services,
            resource: &mut self.resource,
            unsupported: None,
        };
        let result = dry_motion_update(&mut self.words, self.registry, &mut recording);
        let unsupported = recording.unsupported;
        match result {
            Err(error) => {
                self.status = AirborneStatus::Stopped;
                Err(AirbornePreviewError::Update(error))
            }
            Ok(outcome) => {
                if let Some(resource) = unsupported {
                    self.status = AirborneStatus::Stopped;
                    return Err(AirbornePreviewError::UnsupportedSpriteRequest(resource));
                }
                if self.words.contact.landing.entry.word_8c == 0x77
                    || matches!(&outcome, DryMotionOutcome::UnsupportedContact { .. })
                {
                    self.status = AirborneStatus::Stopped;
                }
                Ok(outcome)
            }
        }
    }
}

struct RecordingServices<'a, S> {
    delegate: &'a mut S,
    resource: &'a mut Option<u32>,
    unsupported: Option<u32>,
}

impl<S: WormStateEntryServices> WormStateEntryServices for RecordingServices<'_, S> {
    type Error = S::Error;
    fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
        self.delegate.get_sprite_pair(actor)
    }
    fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.delegate.clear_sprite(actor)
    }
    fn push_sprite(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        if airborne_frame_ordinal(word).is_some() {
            *self.resource = Some(word);
        } else {
            self.unsupported = Some(word);
        }
        self.delegate.push_sprite(actor, word)
    }
    fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.delegate.remove_registry(actor)
    }
    fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.delegate.insert_registry(actor)
    }
    fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        self.delegate.free_word(actor, word)
    }
    fn register_state(
        &mut self,
        actor: &WormStateEntryWords,
        identity: [u32; 2],
        mode: u32,
    ) -> Result<(), Self::Error> {
        self.delegate.register_state(actor, identity, mode)
    }
    fn state_flag(
        &mut self,
        actor: &WormStateEntryWords,
        identity: [u32; 2],
        flag: u32,
    ) -> Result<u32, Self::Error> {
        self.delegate.state_flag(actor, identity, flag)
    }
}

impl<S: WormLandingServices> WormLandingServices for RecordingServices<'_, S> {
    fn accept_position(
        &mut self,
        actor: &WormLandingWords,
        requested: GroundPosition,
    ) -> Result<u32, Self::Error> {
        self.delegate.accept_position(actor, requested)
    }
}

impl<S: DryMotionServices> DryMotionServices for RecordingServices<'_, S> {
    type Contact = S::Contact;
    fn prepare_contacts(&mut self, actor: &DryMotionWords) -> Result<(), Self::Error> {
        self.delegate.prepare_contacts(actor)
    }
    fn query_contact(
        &mut self,
        actor: &DryMotionWords,
        requested: GroundPosition,
    ) -> Result<Option<Self::Contact>, Self::Error> {
        self.delegate.query_contact(actor, requested)
    }
    fn contact_velocity(&self, contact: Self::Contact) -> MotionVelocity {
        self.delegate.contact_velocity(contact)
    }
    fn set_contact_velocity(&mut self, contact: Self::Contact, velocity: MotionVelocity) {
        self.delegate.set_contact_velocity(contact, velocity);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AirborneFramesError {
    BudgetExceeded {
        bytes: usize,
        maximum: usize,
    },
    SizeOverflow,
    Sprite {
        resource: u32,
        error: SpritePreviewError,
    },
}

impl fmt::Display for AirborneFramesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BudgetExceeded { bytes, maximum } => write!(
                formatter,
                "Airborne resources and frames need {bytes} bytes; the limit is {maximum}."
            ),
            Self::SizeOverflow => {
                formatter.write_str("Airborne frame storage exceeds supported sizes.")
            }
            Self::Sprite { resource, error } => {
                write!(formatter, "Could not prepare sprite {resource:#x}: {error}")
            }
        }
    }
}

impl std::error::Error for AirborneFramesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sprite { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AirborneFrames {
    frames: [SpritePreview; 3],
}

impl AirborneFrames {
    /// Own exactly three phase-zero previews without retaining input buffers.
    ///
    /// Preflight all selected dimensions and combined input-plus-retained-RGBA
    /// bytes against MAX_PREVIEW_BYTES before decoding. Existing parsers bound
    /// each input/decoded group, and the existing decoder reserves fallibly.
    pub fn prepare(
        resource_2e: &[u8],
        resource_1f: &[u8],
        resource_22: &[u8],
    ) -> Result<Self, AirborneFramesError> {
        let inputs = [resource_2e, resource_1f, resource_22];
        let input_bytes = inputs
            .iter()
            .try_fold(0_usize, |sum, bytes| sum.checked_add(bytes.len()))
            .ok_or(AirborneFramesError::SizeOverflow)?;
        check_budget(input_bytes)?;
        let mut total_bytes = input_bytes;
        for (resource, bytes) in RESOURCES.into_iter().zip(inputs) {
            let rgba = phase_zero_rgba_bytes(bytes)
                .map_err(|error| AirborneFramesError::Sprite { resource, error })?;
            total_bytes = total_bytes
                .checked_add(rgba)
                .ok_or(AirborneFramesError::SizeOverflow)?;
            check_budget(total_bytes)?;
        }
        let decode = |resource, bytes| {
            decode_sprite_preview_at_phase(bytes, 0)
                .map_err(|error| AirborneFramesError::Sprite { resource, error })
        };
        Ok(Self {
            frames: [
                decode(0x2e, resource_2e)?,
                decode(0x1f, resource_1f)?,
                decode(0x22, resource_22)?,
            ],
        })
    }

    pub fn frames(&self) -> &[SpritePreview; 3] {
        &self.frames
    }
    pub fn frame(&self, ordinal: usize) -> Option<&SpritePreview> {
        self.frames.get(ordinal)
    }
}

fn check_budget(bytes: usize) -> Result<(), AirborneFramesError> {
    if bytes > MAX_PREVIEW_BYTES {
        Err(AirborneFramesError::BudgetExceeded {
            bytes,
            maximum: MAX_PREVIEW_BYTES,
        })
    } else {
        Ok(())
    }
}

fn phase_zero_rgba_bytes(bytes: &[u8]) -> Result<usize, SpritePreviewError> {
    let envelope = SpriteEnvelope::parse(bytes).map_err(SpritePreviewError::Envelope)?;
    let layout = SpriteLayout::parse(&envelope).map_err(SpritePreviewError::Layout)?;
    let selected = select_frame(&layout, 0).map_err(SpritePreviewError::Selection)?;
    if selected.width <= 0 || selected.height <= 0 {
        return Err(SpritePreviewError::NonPositiveDimensions {
            width: selected.width,
            height: selected.height,
        });
    }
    if selected.width > i32::from(MAX_PREVIEW_DIMENSION)
        || selected.height > i32::from(MAX_PREVIEW_DIMENSION)
    {
        return Err(SpritePreviewError::DimensionTooLarge {
            width: selected.width,
            height: selected.height,
        });
    }
    let pixels = (selected.width as usize)
        .checked_mul(selected.height as usize)
        .ok_or(SpritePreviewError::SizeOverflow)?;
    if pixels > MAX_PREVIEW_PIXELS {
        return Err(SpritePreviewError::TooManyPixels { pixels });
    }
    pixels
        .checked_mul(4)
        .ok_or(SpritePreviewError::SizeOverflow)
}
