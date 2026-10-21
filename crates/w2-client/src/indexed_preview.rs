//! Isolated supplied-palette IMG preview for the checked indexed draw profile.
//!
//! Stored index zero is skipped onto an empty canvas; other indices use the
//! resource's one-based compact palette. This is not a universal IMG alpha rule
//! or the live game's palette context. Input rows remain borrowed and unchanged.

use std::fmt;

use w2_formats::image::{ImageDepth, ImageRecord, MAX_IMAGE_NAME_BYTES, MAX_PALETTE_ENTRIES};
use w2_formats::palette::{CompactIndexRemap, PaletteRemapError};
use w2_formats::palette_display::Rgb8Palette;
use w2_formats::palette_registry::{PaletteRangeError, PaletteRegistry};
use w2_render::indexed::{
    IndexedClip, IndexedDirection, IndexedDrawError, IndexedDrawRequest, IndexedSource,
    IndexedTarget, draw_indexed_zero_skip,
};

use crate::preview::{MAX_PREVIEW_DIMENSION, MAX_PREVIEW_PIXELS, PreviewImage};

const LABEL: &str = "Indexed image with supplied palette colors; clear pixels show the background.";

#[derive(Debug, PartialEq, Eq)]
pub enum IndexedPreviewError {
    UnsupportedProfile(u16),
    InconsistentMetadata,
    ZeroDimension,
    DimensionTooLarge {
        width: u16,
        height: u16,
    },
    TooManyPixels {
        pixels: usize,
    },
    InvalidStoredIndex {
        pixel: usize,
        index: u8,
        entries: usize,
    },
    PaletteRange(PaletteRangeError),
    PaletteRemap(PaletteRemapError),
    PaletteExhausted {
        entry: usize,
    },
    UnknownPaletteSlot {
        pixel: usize,
        slot: u8,
    },
    Draw(IndexedDrawError),
    EmptyDraw,
    AllocationFailed {
        bytes: usize,
    },
    SizeOverflow,
}

impl fmt::Display for IndexedPreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedProfile(profile) => write!(
                f,
                "This image profile ({profile:#06x}) has no supported indexed palette preview."
            ),
            Self::InconsistentMetadata => {
                f.write_str("The image metadata or stored rows are inconsistent.")
            }
            Self::ZeroDimension => f.write_str("Both image dimensions must be positive."),
            Self::DimensionTooLarge { width, height } => write!(
                f,
                "Image is {width} × {height}; previews are limited to {MAX_PREVIEW_DIMENSION} pixels per axis."
            ),
            Self::TooManyPixels { pixels } => write!(
                f,
                "Image has {pixels} pixels; previews are limited to {MAX_PREVIEW_PIXELS}."
            ),
            Self::InvalidStoredIndex {
                pixel,
                index,
                entries,
            } => write!(
                f,
                "Image pixel {pixel} uses index {index}, outside its {entries} palette entries."
            ),
            Self::PaletteRange(error) => write!(f, "Could not create the image palette: {error}"),
            Self::PaletteRemap(error) => write!(f, "Could not map image colors: {error}"),
            Self::PaletteExhausted { entry } => {
                write!(f, "Image palette entry {entry} could not be registered.")
            }
            Self::UnknownPaletteSlot { pixel, slot } => write!(
                f,
                "Image pixel {pixel} uses palette slot {slot}, which has no registered color."
            ),
            Self::Draw(error) => write!(f, "Could not draw the image preview: {error}"),
            Self::EmptyDraw => f.write_str("The image has no drawable area."),
            Self::AllocationFailed { bytes } => {
                write!(f, "Could not reserve {bytes} bytes for the image preview.")
            }
            Self::SizeOverflow => f.write_str("Image dimensions exceed supported storage."),
        }
    }
}

impl std::error::Error for IndexedPreviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::PaletteRange(error) => Some(error),
            Self::PaletteRemap(error) => Some(error),
            Self::Draw(error) => Some(error),
            _ => None,
        }
    }
}

/// Render one borrowed `0x8008` IMG with its own palette and no retained cache.
///
/// Public record metadata is revalidated. Dimensions, area, complete palette
/// metadata and all stored indices reject before any heap allocation. The
/// transient mapped rows/canvas are tight storage; retained RGBA is at most
/// 8 MiB. Every owned allocation is fallible, and no source bytes are retained.
pub fn decode_indexed_preview(
    record: &ImageRecord<'_>,
) -> Result<PreviewImage, IndexedPreviewError> {
    if record.depth_field != 0x8008 {
        return Err(IndexedPreviewError::UnsupportedProfile(record.depth_field));
    }
    if record.depth != ImageDepth::Indexed8 {
        return Err(IndexedPreviewError::InconsistentMetadata);
    }
    if record.width == 0 || record.height == 0 {
        return Err(IndexedPreviewError::ZeroDimension);
    }
    if record.width > MAX_PREVIEW_DIMENSION || record.height > MAX_PREVIEW_DIMENSION {
        return Err(IndexedPreviewError::DimensionTooLarge {
            width: record.width,
            height: record.height,
        });
    }
    let pixels = usize::from(record.width)
        .checked_mul(usize::from(record.height))
        .ok_or(IndexedPreviewError::SizeOverflow)?;
    if pixels > MAX_PREVIEW_PIXELS {
        return Err(IndexedPreviewError::TooManyPixels { pixels });
    }
    let rgba_bytes = pixels
        .checked_mul(4)
        .ok_or(IndexedPreviewError::SizeOverflow)?;
    let compact = record
        .palette
        .as_ref()
        .ok_or(IndexedPreviewError::InconsistentMetadata)?;
    let entries = compact.len();
    if record.name.len() > MAX_IMAGE_NAME_BYTES
        || record.name.contains(&0)
        || record.row_bytes != usize::from(record.width)
        || record.rows.len() != pixels
        || entries > MAX_PALETTE_ENTRIES
        || entries.checked_mul(3) != Some(compact.rgb_triplets.len())
    {
        return Err(IndexedPreviewError::InconsistentMetadata);
    }
    for (pixel, &index) in record.rows.iter().enumerate() {
        if usize::from(index) > entries {
            return Err(IndexedPreviewError::InvalidStoredIndex {
                pixel,
                index,
                entries,
            });
        }
    }

    let mut registry = PaletteRegistry::new(1, 255).map_err(IndexedPreviewError::PaletteRange)?;
    let mut slots = [0; MAX_PALETTE_ENTRIES];
    for (ordinal, triplet) in compact.rgb_triplets.as_chunks::<3>().0.iter().enumerate() {
        slots[ordinal] = registry
            .register([
                u16::from(triplet[0]),
                u16::from(triplet[1]),
                u16::from(triplet[2]),
            ])
            .ok_or(IndexedPreviewError::PaletteExhausted { entry: ordinal + 1 })?;
    }
    let palette = Rgb8Palette::from_registry(&registry);
    let remap =
        CompactIndexRemap::new(&slots[..entries]).map_err(IndexedPreviewError::PaletteRemap)?;
    let mut mapped = Vec::new();
    mapped
        .try_reserve_exact(pixels)
        .map_err(|_| IndexedPreviewError::AllocationFailed { bytes: pixels })?;
    mapped.extend_from_slice(record.rows);
    remap
        .remap_in_place(&mut mapped)
        .map_err(IndexedPreviewError::PaletteRemap)?;
    let source = IndexedSource::new(
        &mapped,
        u32::from(record.width),
        u32::from(record.height),
        record.row_bytes,
    )
    .map_err(IndexedPreviewError::Draw)?;
    let mut canvas = Vec::new();
    canvas
        .try_reserve_exact(pixels)
        .map_err(|_| IndexedPreviewError::AllocationFailed { bytes: pixels })?;
    canvas.resize(pixels, 0);
    let mut target = IndexedTarget::new(
        &mut canvas,
        u32::from(record.width),
        u32::from(record.height),
        record.row_bytes,
        IndexedClip {
            left: 0,
            top: 0,
            right: i32::from(record.width),
            bottom: i32::from(record.height),
        },
    )
    .map_err(IndexedPreviewError::Draw)?;
    let accepted = draw_indexed_zero_skip(
        &mut target,
        &source,
        IndexedDrawRequest {
            dx: 0,
            dy: 0,
            width: i32::from(record.width),
            height: i32::from(record.height),
            source_x: 0,
            source_y: 0,
            direction: IndexedDirection::Forward,
        },
    )
    .map_err(IndexedPreviewError::Draw)?;
    if !accepted {
        return Err(IndexedPreviewError::EmptyDraw);
    }
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(rgba_bytes)
        .map_err(|_| IndexedPreviewError::AllocationFailed { bytes: rgba_bytes })?;
    for (pixel, &slot) in target.bytes().iter().enumerate() {
        if slot == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let [red, green, blue] = palette
                .color(slot)
                .ok_or(IndexedPreviewError::UnknownPaletteSlot { pixel, slot })?;
            rgba.extend_from_slice(&[red, green, blue, 255]);
        }
    }
    let mut label = String::new();
    label
        .try_reserve_exact(LABEL.len())
        .map_err(|_| IndexedPreviewError::AllocationFailed { bytes: LABEL.len() })?;
    label.push_str(LABEL);
    Ok(PreviewImage {
        width: record.width,
        height: record.height,
        rgba,
        label,
    })
}
