//! Structural descriptions of individual Level and Water archive entries.

use super::ThemeKind;
use w2_formats::FileKind;
use w2_formats::image::{ImageDepth, ImageRecord, ImageRecordError};
use w2_formats::sprite::{SpriteEnvelope, SpriteError, SpriteProfile};
use w2_formats::sprite_layout::{SpriteAggregate, SpriteLayout, SpriteLayoutError};
use w2_formats::theme_sprite::{PlainThemeAggregate, PlainThemeSprite, PlainThemeSpriteError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeRole {
    Soil,
    GrassSample,
    Gradient,
    Background,
    Debris,
    WaterLayer,
    WaterFillSample,
    Unassigned,
}

pub(super) fn role_for(kind: ThemeKind, name: &str) -> ThemeRole {
    let names: &[(&str, ThemeRole)] = match kind {
        ThemeKind::Level => &[
            ("soil.img", ThemeRole::Soil),
            ("grass.img", ThemeRole::GrassSample),
            ("gradient.img", ThemeRole::Gradient),
            ("back.spr", ThemeRole::Background),
            ("debris.spr", ThemeRole::Debris),
        ],
        ThemeKind::Water => &[
            ("layer\\layer.spr", ThemeRole::WaterLayer),
            ("fill.img", ThemeRole::WaterFillSample),
        ],
    };
    names
        .iter()
        .find_map(|(expected, role)| name.eq_ignore_ascii_case(expected).then_some(*role))
        .unwrap_or(ThemeRole::Unassigned)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeMetadata {
    Image {
        depth: ImageDepth,
        depth_field: u16,
        width: u16,
        height: u16,
        row_bytes: usize,
        palette_entries: Option<u16>,
    },
    Sprite {
        marker: u16,
        palette_entries: u16,
        auxiliary_count: u16,
        aggregate: SpriteAggregate,
    },
    PlainSprite {
        marker: u16,
        palette_entries: u16,
        aggregate: PlainThemeAggregate,
    },
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeEntryDiagnostic {
    InvalidImage(ImageRecordError),
    UnsupportedOrInvalidSprite(SpriteError),
    InvalidSpriteLayout(SpriteLayoutError),
    UnsupportedOrInvalidPlainSprite(PlainThemeSpriteError),
    UnsupportedResourceClass(u32),
    OpaqueIndexText,
    OpaqueObjectInfo,
    UnsupportedKind(FileKind),
    OpaquePayload,
}

pub(super) fn describe_plain_entry(bytes: &[u8]) -> (ThemeMetadata, Option<ThemeEntryDiagnostic>) {
    match PlainThemeSprite::parse(bytes) {
        Ok(sprite) => (
            ThemeMetadata::PlainSprite {
                marker: sprite.marker(),
                palette_entries: sprite.palette().entry_count,
                aggregate: sprite.aggregate(),
            },
            None,
        ),
        Err(error) => (
            ThemeMetadata::Unavailable,
            Some(ThemeEntryDiagnostic::UnsupportedOrInvalidPlainSprite(error)),
        ),
    }
}

pub(super) fn describe_entry(
    theme_kind: ThemeKind,
    role: ThemeRole,
    kind: FileKind,
    name: &str,
    bytes: &[u8],
) -> (ThemeMetadata, Option<ThemeEntryDiagnostic>) {
    match kind {
        FileKind::Image => match ImageRecord::parse(bytes) {
            Ok(image) => (
                ThemeMetadata::Image {
                    depth: image.depth,
                    depth_field: image.depth_field,
                    width: image.width,
                    height: image.height,
                    row_bytes: image.row_bytes,
                    palette_entries: image.palette.as_ref().map(|palette| palette.entry_count),
                },
                None,
            ),
            Err(error) => (
                ThemeMetadata::Unavailable,
                Some(ThemeEntryDiagnostic::InvalidImage(error)),
            ),
        },
        FileKind::Sprite => {
            // Preserve strict ordinary80 import by default. Only the original
            // water ordinary class and Level debris admit the selected profiles.
            let mut profile = SpriteProfile::Packed80;
            let mut parsed = SpriteEnvelope::parse(bytes);
            if parsed.is_err() && theme_kind == ThemeKind::Water {
                profile = SpriteProfile::ThemePacked32;
                parsed = SpriteEnvelope::parse_with_profile(bytes, profile);
            } else if parsed.is_err() && role == ThemeRole::Debris {
                profile = SpriteProfile::ThemeUnpacked80;
                parsed = SpriteEnvelope::parse_with_profile(bytes, profile);
            }
            match parsed {
                Ok(envelope) => match SpriteLayout::parse_with_profile(&envelope, profile) {
                    Ok(layout) => (
                        ThemeMetadata::Sprite {
                            marker: envelope.marker,
                            palette_entries: envelope.palette_entry_count,
                            auxiliary_count: layout.auxiliary_count(),
                            aggregate: layout.aggregate(),
                        },
                        None,
                    ),
                    Err(error) => (
                        ThemeMetadata::Unavailable,
                        Some(ThemeEntryDiagnostic::InvalidSpriteLayout(error)),
                    ),
                },
                Err(error) => (
                    ThemeMetadata::Unavailable,
                    Some(ThemeEntryDiagnostic::UnsupportedOrInvalidSprite(error)),
                ),
            }
        }
        FileKind::Unknown => (
            ThemeMetadata::Unavailable,
            Some(if name.eq_ignore_ascii_case("index.txt") {
                ThemeEntryDiagnostic::OpaqueIndexText
            } else if name
                .get(name.len().saturating_sub(4)..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".inf"))
            {
                ThemeEntryDiagnostic::OpaqueObjectInfo
            } else {
                ThemeEntryDiagnostic::OpaquePayload
            }),
        ),
        other => (
            ThemeMetadata::Unavailable,
            Some(ThemeEntryDiagnostic::UnsupportedKind(other)),
        ),
    }
}
