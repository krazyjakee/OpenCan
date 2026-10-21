//! Bounded diagnostic viewing of stored resource data.
//!
//! Mono pixels are shown as opaque black/white in stored row order. These are
//! diagnostic colors, not recovered game colors, screen orientation or collision
//! semantics. Indexed IMG uses the supported supplied-palette zero-skip profile.
//! Packed SPR previews compose verified frame, palette and zero-skipping drawing
//! contracts at explicit phase zero, without animation or world placement.

use crate::indexed_preview::{IndexedPreviewError, decode_indexed_preview};
use crate::sprite_preview::{SpritePreviewError, SpritePreviewInfo, decode_sprite_preview};
use std::fmt::{self, Write};
use w2_formats::archive::{ArchiveError, Directory, MAX_NAME_BYTES};
use w2_formats::image::{ImageDepth, ImageRecord, ImageRecordError};
use w2_formats::landscape::{LandscapeError, LandscapeRecord};
use w2_formats::{FileKind, identify};

pub const MAX_PREVIEW_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PREVIEW_PIXELS: usize = 2 * 1024 * 1024;
pub const MAX_PREVIEW_DIMENSION: u16 = 4096;
pub const MAX_PREVIEW_ARCHIVE_ENTRIES: usize = 256;
const MAX_SUMMARY_BYTES: usize = 1024;
const MONO_LABEL: &str = "Stored mono bits: 0 = black, 1 = white; opaque diagnostic colors, stored row order. Game colors, screen orientation and collision roles remain unverified.";

#[derive(Debug, PartialEq, Eq)]
pub struct PreviewImage {
    pub width: u16,
    pub height: u16,
    /// Tightly packed RGBA8 pixels, with no padded rows. SPR skip pixels are clear.
    pub rgba: Vec<u8>,
    pub label: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ResourcePreview {
    /// Set by the source owner after successful decoding of the same bounded bytes.
    pub identity: Option<Box<crate::resource_identity::PreviewResourceIdentity>>,
    /// Actual resolved DIR name, kept separate from caller-spelled summary text.
    pub(crate) selected_archive_entry: Option<Box<str>>,
    pub image: Option<PreviewImage>,
    pub summary: String,
    /// First names in the parser's deterministic name order; preserved as stored.
    pub archive_entries: Vec<String>,
    /// Full count, including entries omitted by the display-list cap.
    pub archive_entry_count: usize,
    /// Four for a selected LND, zero otherwise. These are stream ordinals only.
    pub landscape_slots: usize,
    /// Selected SPR metadata at explicit phase zero, absent for other resources.
    pub sprite_info: Option<SpritePreviewInfo>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PreviewError {
    InputTooLarge { bytes: usize },
    ArchiveEntryNameTooLong,
    SelectionRequiresArchive,
    ArchiveEntryNotFound,
    InvalidLandscapeSlot(usize),
    UnsupportedResource(FileKind),
    DimensionTooLarge { width: u16, height: u16 },
    TooManyPixels { width: u16, height: u16 },
    AllocationFailed { bytes: usize },
    Archive(ArchiveError),
    Image(ImageRecordError),
    Landscape(LandscapeError),
    Sprite(SpritePreviewError),
    Indexed(IndexedPreviewError),
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { bytes } => write!(
                f,
                "Resource has {bytes} bytes; the viewer accepts at most {MAX_PREVIEW_BYTES}. Choose a smaller file."
            ),
            Self::ArchiveEntryNameTooLong => write!(
                f,
                "Archive entry names must be at most {MAX_NAME_BYTES} bytes. Choose a listed entry."
            ),
            Self::SelectionRequiresArchive => {
                f.write_str("An archive entry can only be selected from a DIR file.")
            }
            Self::ArchiveEntryNotFound => {
                f.write_str("That archive entry was not found. Choose a listed entry.")
            }
            Self::InvalidLandscapeSlot(slot) => write!(
                f,
                "LND image ordinal {slot} is unavailable. Choose an ordinal from 0 through 3."
            ),
            Self::UnsupportedResource(kind) => write!(
                f,
                "No resource viewer is available for {kind:?}. Choose an IMG, LND, SPR or DIR resource."
            ),
            Self::DimensionTooLarge { width, height } => write!(
                f,
                "Image is {width} × {height}; diagnostic images are limited to {MAX_PREVIEW_DIMENSION} pixels per axis. Choose a smaller image."
            ),
            Self::TooManyPixels { width, height } => write!(
                f,
                "Image is {width} × {height}; diagnostic images are limited to {MAX_PREVIEW_PIXELS} pixels. Choose a smaller image."
            ),
            Self::AllocationFailed { bytes } => write!(
                f,
                "Could not reserve {bytes} bytes for the resource viewer. Close other resources and retry with a smaller image."
            ),
            Self::Archive(ArchiveError::AllocationFailed) => {
                f.write_str("Could not allocate the archive index. Close other resources and retry with a smaller archive.")
            }
            Self::Archive(error) => write!(f, "Could not inspect archive: {error}"),
            Self::Image(error) => write!(f, "Could not inspect image: {error}"),
            Self::Landscape(error) => write!(f, "Could not inspect landscape: {error}"),
            Self::Sprite(error) => write!(f, "Could not inspect sprite: {error}"),
            Self::Indexed(error) => write!(f, "Could not inspect indexed image: {error}"),
        }
    }
}

impl std::error::Error for PreviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            Self::Image(error) => Some(error),
            Self::Landscape(error) => Some(error),
            Self::Sprite(error) => Some(error),
            Self::Indexed(error) => Some(error),
            _ => None,
        }
    }
}

/// Decode one external byte buffer without filesystem access or retained input.
///
/// A DIR without an entry selection returns its bounded listing. Selecting an
/// entry decodes only that entry, without nested archive traversal. An LND slot
/// selects its stored IMG ordinal and never assigns a layer/collision role.
///
/// Input is capped at 16 MiB, output at 2 Mi pixels (8 MiB RGBA), and displayed
/// archive names at 256 × 255 bytes. The DIR reader separately bounds its index
/// at 4 MiB and 65,536 entries; traversal and sorting never depend on unchecked
/// header counts. Allocation reservations for retained data are fallible.
pub fn decode_preview(
    bytes: &[u8],
    archive_entry: Option<&str>,
    landscape_image: usize,
) -> Result<ResourcePreview, PreviewError> {
    if bytes.len() > MAX_PREVIEW_BYTES {
        return Err(PreviewError::InputTooLarge { bytes: bytes.len() });
    }
    if archive_entry.is_some_and(|name| name.len() > MAX_NAME_BYTES) {
        return Err(PreviewError::ArchiveEntryNameTooLong);
    }
    if resource_kind(bytes) != FileKind::Directory {
        if archive_entry.is_some() {
            return Err(PreviewError::SelectionRequiresArchive);
        }
        return decode_record(bytes, landscape_image);
    }

    let directory = Directory::parse(bytes).map_err(PreviewError::Archive)?;
    let entries = directory.entries();
    let mut preview = if let Some(name) = archive_entry {
        let entry = directory
            .get(name)
            .ok_or(PreviewError::ArchiveEntryNotFound)?;
        let mut selected = decode_record(entry.data, landscape_image)?;
        selected.selected_archive_entry = Some(entry.name.into());
        selected
    } else {
        ResourcePreview {
            identity: None,
            selected_archive_entry: None,
            image: None,
            summary: summary(format_args!(
                "DIR archive: {} entries; listing the first {} in stored-name order. Select an IMG, LND or SPR entry for inspection.",
                entries.len(),
                entries.len().min(MAX_PREVIEW_ARCHIVE_ENTRIES)
            ))?,
            archive_entries: Vec::new(),
            archive_entry_count: 0,
            landscape_slots: 0,
            sprite_info: None,
        }
    };
    let listed = entries.len().min(MAX_PREVIEW_ARCHIVE_ENTRIES);
    preview
        .archive_entries
        .try_reserve_exact(listed)
        .map_err(|_| PreviewError::AllocationFailed {
            bytes: listed * std::mem::size_of::<String>(),
        })?;
    for entry in &entries[..listed] {
        preview.archive_entries.push(owned_text(entry.name)?);
    }
    preview.archive_entry_count = entries.len();
    Ok(preview)
}

fn decode_record(bytes: &[u8], landscape_image: usize) -> Result<ResourcePreview, PreviewError> {
    match resource_kind(bytes) {
        FileKind::Image => {
            let image = ImageRecord::parse(bytes).map_err(PreviewError::Image)?;
            image_preview(&image, 0, None)
        }
        FileKind::Landscape => {
            if landscape_image >= 4 {
                return Err(PreviewError::InvalidLandscapeSlot(landscape_image));
            }
            let landscape = LandscapeRecord::parse(bytes).map_err(PreviewError::Landscape)?;
            image_preview(&landscape.images[landscape_image], 4, Some(landscape_image))
        }
        FileKind::Sprite => {
            let sprite = decode_sprite_preview(bytes).map_err(PreviewError::Sprite)?;
            let info = sprite.info;
            Ok(ResourcePreview {
                identity: None,
                selected_archive_entry: None,
                image: Some(sprite.image),
                summary: summary(format_args!(
                    "SPR: frame {} of {}, {} × {}; palette stored in the resource. First frame only, without animation. Center offsets: {}, {}.",
                    usize::from(info.index) + 1,
                    info.frame_count,
                    info.width,
                    info.height,
                    info.offset_x,
                    info.offset_y,
                ))?,
                archive_entries: Vec::new(),
                archive_entry_count: 0,
                landscape_slots: 0,
                sprite_info: Some(info),
            })
        }
        kind => Err(PreviewError::UnsupportedResource(kind)),
    }
}

fn resource_kind(bytes: &[u8]) -> FileKind {
    // Resource rows can incidentally contain the WEPFILE scheme marker that
    // identify checks at offset 16. Prefer exact outer resource signatures.
    match bytes.get(..4) {
        Some(b"DIR\x1a") => FileKind::Directory,
        Some(b"IMG\x1a") => FileKind::Image,
        Some(b"LND\x1a") => FileKind::Landscape,
        Some(b"SPR\x1a") => FileKind::Sprite,
        _ => identify(bytes),
    }
}

fn image_preview(
    record: &ImageRecord<'_>,
    landscape_slots: usize,
    ordinal: Option<usize>,
) -> Result<ResourcePreview, PreviewError> {
    let palette_count = record.palette.as_ref().map(|palette| palette.len());
    let context = match ordinal {
        Some(ordinal) => summary(format_args!("LND stream ordinal {ordinal}"))?,
        None => owned_text("IMG")?,
    };
    let description = summary(format_args!(
        "{}: {} × {}, {}-bit stored data, {} packed bytes per row; compact palette {} ({} entries). {}",
        context,
        record.width,
        record.height,
        record.depth.bits(),
        record.row_bytes,
        if palette_count.is_some() {
            "present"
        } else {
            "absent"
        },
        palette_count.unwrap_or(0),
        if record.depth == ImageDepth::Mono1 {
            "Diagnostic mono view uses stored row order. Game colors, screen orientation and collision roles remain unverified."
        } else if record.depth_field == 0x8008 {
            "Indexed preview uses supplied palette colors and the supported zero-skip draw profile. Live game palette state remains separate."
        } else {
            "This indexed profile has no supported supplied-palette preview; stored pixels remain metadata only."
        }
    ))?;
    let image = if record.depth == ImageDepth::Mono1 {
        Some(mono_preview(record)?)
    } else if record.depth_field == 0x8008 {
        Some(decode_indexed_preview(record).map_err(PreviewError::Indexed)?)
    } else {
        None
    };
    Ok(ResourcePreview {
        identity: None,
        selected_archive_entry: None,
        image,
        summary: description,
        archive_entries: Vec::new(),
        archive_entry_count: 0,
        landscape_slots,
        sprite_info: None,
    })
}

fn mono_preview(record: &ImageRecord<'_>) -> Result<PreviewImage, PreviewError> {
    if record.width > MAX_PREVIEW_DIMENSION || record.height > MAX_PREVIEW_DIMENSION {
        return Err(PreviewError::DimensionTooLarge {
            width: record.width,
            height: record.height,
        });
    }
    let pixels = usize::from(record.width) * usize::from(record.height);
    if pixels > MAX_PREVIEW_PIXELS {
        return Err(PreviewError::TooManyPixels {
            width: record.width,
            height: record.height,
        });
    }
    let output_bytes = pixels * 4;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(output_bytes)
        .map_err(|_| PreviewError::AllocationFailed {
            bytes: output_bytes,
        })?;
    // ImageRecord::parse checked the exact packed payload. Read each row once;
    // bit_at performs metadata checks per pixel and would repeat name scanning.
    for row in record.rows.chunks_exact(record.row_bytes) {
        for x in 0..usize::from(record.width) {
            let value = if (row[x / 8] >> (x & 7)) & 1 != 0 {
                255
            } else {
                0
            };
            rgba.extend_from_slice(&[value, value, value, 255]);
        }
    }
    Ok(PreviewImage {
        width: record.width,
        height: record.height,
        rgba,
        label: owned_text(MONO_LABEL)?,
    })
}

fn owned_text(text: &str) -> Result<String, PreviewError> {
    let mut owned = String::new();
    owned
        .try_reserve_exact(text.len())
        .map_err(|_| PreviewError::AllocationFailed { bytes: text.len() })?;
    owned.push_str(text);
    Ok(owned)
}

fn summary(arguments: fmt::Arguments<'_>) -> Result<String, PreviewError> {
    let mut text = String::new();
    text.try_reserve_exact(MAX_SUMMARY_BYTES)
        .map_err(|_| PreviewError::AllocationFailed {
            bytes: MAX_SUMMARY_BYTES,
        })?;
    // All callers format bounded numeric fields and static diagnostic text.
    // This reservation exceeds their maximum length; no input name is formatted.
    text.write_fmt(arguments)
        .expect("writing a String cannot fail");
    Ok(text)
}
