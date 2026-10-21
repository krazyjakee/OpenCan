//! Owned SPR previews using explicit phase and verified palette/draw APIs.
//!
//! Each request has an isolated supplied palette and no retained decoded cache.
//! Center offsets remain metadata; this adapter applies no world placement or
//! animation clock. Skipped zero slots become clear pixels on a zeroed canvas.

use std::fmt;

use w2_formats::palette::{CompactIndexRemap, PaletteRemapError};
use w2_formats::palette_display::Rgb8Palette;
use w2_formats::palette_registry::{PaletteRangeError, PaletteRegistry};
use w2_formats::sprite::{OBSERVED_SPRITE_PALETTE_COUNT, SpriteEnvelope, SpriteError};
use w2_formats::sprite_decode::{SpriteDecodeError, SpriteDecoder};
use w2_formats::sprite_frame::{SpriteFrameError, decode_frame};
use w2_formats::sprite_layout::{SpriteLayout, SpriteLayoutError};
use w2_formats::sprite_select::{SpriteSelectError, select_frame};
use w2_render::indexed::{
    IndexedClip, IndexedDirection, IndexedDrawError, IndexedDrawRequest, IndexedSource,
    IndexedTarget, draw_indexed_zero_skip,
};

use crate::preview::{MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS, PreviewImage};

const PHASE: u32 = 0;
const LABEL: &str =
    "Selected sprite frame with supplied palette colors; clear pixels show the background.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpritePreviewInfo {
    pub phase: u32,
    pub index: u16,
    pub frame_count: u16,
    pub width: u16,
    pub height: u16,
    pub offset_x: i32,
    pub offset_y: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SpritePreview {
    pub image: PreviewImage,
    pub info: SpritePreviewInfo,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SpritePreviewError {
    Envelope(SpriteError),
    Layout(SpriteLayoutError),
    Selection(SpriteSelectError),
    Decode(SpriteDecodeError),
    Frame(SpriteFrameError),
    PaletteRange(PaletteRangeError),
    PaletteRemap(PaletteRemapError),
    Draw(IndexedDrawError),
    NonPositiveDimensions { width: i32, height: i32 },
    DimensionTooLarge { width: i32, height: i32 },
    TooManyPixels { pixels: usize },
    PaletteExhausted { entry: usize },
    UnknownPaletteSlot { pixel: usize, slot: u8 },
    AllocationFailed { bytes: usize },
    SizeOverflow,
    EmptyDraw,
}

impl fmt::Display for SpritePreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Envelope(error) => write!(f, "Could not read sprite: {error}"),
            Self::Layout(error) => write!(f, "Could not read sprite metadata: {error}"),
            Self::Selection(error) => write!(f, "Could not select the sprite frame: {error}"),
            Self::Decode(error) => write!(f, "Could not decode sprite: {error}"),
            Self::Frame(error) => write!(f, "Could not decode the sprite frame: {error}"),
            Self::PaletteRange(error) => write!(f, "Could not create the sprite palette: {error}"),
            Self::PaletteRemap(error) => write!(f, "Could not map sprite colors: {error}"),
            Self::Draw(error) => write!(f, "Could not draw the sprite frame: {error}"),
            Self::NonPositiveDimensions { width, height } => write!(
                f,
                "Sprite frame is {width} × {height}; both dimensions must be positive."
            ),
            Self::DimensionTooLarge { width, height } => write!(
                f,
                "Sprite frame is {width} × {height}; previews are limited to {MAX_PREVIEW_DIMENSION} pixels per axis. Choose a smaller sprite."
            ),
            Self::TooManyPixels { pixels } => write!(
                f,
                "Sprite frame has {pixels} pixels; previews are limited to {MAX_PREVIEW_PIXELS}. Choose a smaller sprite."
            ),
            Self::PaletteExhausted { entry } => {
                write!(f, "Sprite palette entry {entry} could not be registered.")
            }
            Self::UnknownPaletteSlot { pixel, slot } => write!(
                f,
                "Sprite pixel {pixel} uses palette slot {slot}, which has no registered color."
            ),
            Self::AllocationFailed { bytes } => write!(
                f,
                "Could not reserve {bytes} bytes for the sprite preview. Close other resources and retry with a smaller sprite."
            ),
            Self::SizeOverflow => {
                f.write_str("Sprite preview dimensions exceed supported storage.")
            }
            Self::EmptyDraw => f.write_str("The selected sprite frame has no drawable area."),
        }
    }
}

impl std::error::Error for SpritePreviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Envelope(error) => Some(error),
            Self::Layout(error) => Some(error),
            Self::Selection(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Frame(error) => Some(error),
            Self::PaletteRange(error) => Some(error),
            Self::PaletteRemap(error) => Some(error),
            Self::Draw(error) => Some(error),
            _ => None,
        }
    }
}

/// Decode one selected-profile SPR to an owned first-frame preview.
///
/// Input has the parser's 4 MiB cap. Selected dimensions and the 2 Mi-pixel
/// budget are checked before constructing a decoded-group owner. The transient
/// canvas is tight indexed storage; retained RGBA is at most 8 MiB. All owned
/// buffers and the fixed label use fallible reservations. No input is retained.
pub fn decode_sprite_preview(bytes: &[u8]) -> Result<SpritePreview, SpritePreviewError> {
    decode_sprite_preview_at_phase(bytes, PHASE)
}

/// Decode an explicit caller-selected phase without advancing animation state.
///
/// Repeated requests preserve the same selection and pixels. Frame normalization
/// follows the recovered accessor; display cadence has no role in this API.
pub fn decode_sprite_preview_at_phase(
    bytes: &[u8],
    phase: u32,
) -> Result<SpritePreview, SpritePreviewError> {
    decode_sprite_preview_with_profile_at_phase(
        bytes,
        w2_formats::sprite::SpriteProfile::Packed80,
        phase,
    )
}

/// Explicit checked resource-class profile, used by normal Water.dir sprites.
/// Existing callers retain the ordinary packed80 admission unchanged.
pub(crate) fn decode_sprite_preview_with_profile_at_phase(
    bytes: &[u8],
    profile: w2_formats::sprite::SpriteProfile,
    phase: u32,
) -> Result<SpritePreview, SpritePreviewError> {
    let envelope =
        SpriteEnvelope::parse_with_profile(bytes, profile).map_err(SpritePreviewError::Envelope)?;
    let layout =
        SpriteLayout::parse_with_profile(&envelope, profile).map_err(SpritePreviewError::Layout)?;
    let selected = select_frame(&layout, phase).map_err(SpritePreviewError::Selection)?;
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
    let width = selected.width as u16;
    let height = selected.height as u16;
    let pixels = usize::from(width)
        .checked_mul(usize::from(height))
        .ok_or(SpritePreviewError::SizeOverflow)?;
    rgba_extent(pixels)?;

    let mut registry = PaletteRegistry::new(1, 255).map_err(SpritePreviewError::PaletteRange)?;
    let mut mapped_slots = [0_u8; OBSERVED_SPRITE_PALETTE_COUNT as usize];
    for (ordinal, triplet) in envelope
        .palette_triplets
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
    {
        mapped_slots[ordinal] = registry
            .register([
                u16::from(triplet[0]),
                u16::from(triplet[1]),
                u16::from(triplet[2]),
            ])
            .ok_or(SpritePreviewError::PaletteExhausted { entry: ordinal + 1 })?;
    }
    let palette = Rgb8Palette::from_registry(&registry);
    let remap = CompactIndexRemap::new(&mapped_slots).map_err(SpritePreviewError::PaletteRemap)?;
    let mut decoder = SpriteDecoder::new(&layout, remap).map_err(SpritePreviewError::Decode)?;
    let frame = decode_frame(&mut decoder, phase).map_err(SpritePreviewError::Frame)?;
    let source = IndexedSource::new(
        frame.bytes,
        u32::from(width),
        u32::from(height),
        frame.stride,
    )
    .map_err(SpritePreviewError::Draw)?;
    let mut canvas = Vec::new();
    canvas
        .try_reserve_exact(pixels)
        .map_err(|_| SpritePreviewError::AllocationFailed { bytes: pixels })?;
    canvas.resize(pixels, 0);
    let mut target = IndexedTarget::new(
        &mut canvas,
        u32::from(width),
        u32::from(height),
        usize::from(width),
        IndexedClip {
            left: 0,
            top: 0,
            right: i32::from(width),
            bottom: i32::from(height),
        },
    )
    .map_err(SpritePreviewError::Draw)?;
    let accepted = draw_indexed_zero_skip(
        &mut target,
        &source,
        IndexedDrawRequest {
            dx: 0,
            dy: 0,
            width: i32::from(width),
            height: i32::from(height),
            source_x: 0,
            source_y: 0,
            direction: IndexedDirection::Forward,
        },
    )
    .map_err(SpritePreviewError::Draw)?;
    if !accepted {
        return Err(SpritePreviewError::EmptyDraw);
    }
    let rgba = rgba_from_canvas(target.bytes(), &palette)?;
    let mut label = String::new();
    label
        .try_reserve_exact(LABEL.len())
        .map_err(|_| SpritePreviewError::AllocationFailed { bytes: LABEL.len() })?;
    label.push_str(LABEL);
    Ok(SpritePreview {
        image: PreviewImage {
            width,
            height,
            rgba,
            label,
        },
        info: SpritePreviewInfo {
            phase,
            index: selected.index,
            frame_count: layout.aggregate().frame_count,
            width,
            height,
            offset_x: selected.offset_x,
            offset_y: selected.offset_y,
        },
    })
}

fn rgba_extent(pixels: usize) -> Result<usize, SpritePreviewError> {
    if pixels > MAX_PREVIEW_PIXELS {
        return Err(SpritePreviewError::TooManyPixels { pixels });
    }
    pixels
        .checked_mul(4)
        .ok_or(SpritePreviewError::SizeOverflow)
}

fn rgba_from_canvas(canvas: &[u8], palette: &Rgb8Palette) -> Result<Vec<u8>, SpritePreviewError> {
    let bytes = rgba_extent(canvas.len())?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(bytes)
        .map_err(|_| SpritePreviewError::AllocationFailed { bytes })?;
    for (pixel, &slot) in canvas.iter().enumerate() {
        if slot == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let [red, green, blue] = palette
                .color(slot)
                .ok_or(SpritePreviewError::UnknownPaletteSlot { pixel, slot })?;
            rgba.extend_from_slice(&[red, green, blue, 255]);
        }
    }
    Ok(rgba)
}
