//! Checked ordinary-reader SPR profile with eager unpacked frame remapping.
//!
//! Original `0x402c90` remaps each frame at its full u32 blob offset, in frame
//! directory order. Each row maps complete groups of four and retains its tail.
//! This differs from the alternate plain-theme class's sequential frame rows.
//! `0x403020` selects the same full-offset spans without a packed group split.
//! These APIs assign no RGB, alpha, placement, phase advancement or OS surface.

use std::fmt;

use crate::palette::CompactIndexRemap;
use crate::sprite::{MAX_DECODED_BYTES, SpriteEnvelope, SpriteError, SpriteProfile};
use crate::sprite_layout::{SpriteFrameRecord, SpriteLayout, SpriteLayoutError};
use crate::sprite_select::{SpriteSelectError, SpriteSelection, select_frame};

/// Defensive work bound across all eager frame visits, including overlaps.
pub const MAX_ORDINARY_REMAP_BYTES: usize = MAX_DECODED_BYTES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrdinaryThemeSpriteError {
    Envelope(SpriteError),
    UnsupportedProfile(SpriteProfile),
    Layout(SpriteLayoutError),
    Selection(SpriteSelectError),
    NegativeExtent {
        frame: usize,
        width: i32,
        height: i32,
    },
    UnsafeNarrowFrame {
        frame: usize,
        width: usize,
    },
    FrameOutsideBlob {
        frame: usize,
        offset: usize,
        bytes: usize,
        blob_bytes: usize,
    },
    WorkLimitExceeded {
        bytes: usize,
        maximum: usize,
    },
    MissingProfileMapping {
        index: u8,
    },
    UnmappedIndex {
        frame: usize,
        offset: usize,
        index: u8,
        maximum: u8,
    },
    SizeOverflow,
    AllocationFailed,
}

impl fmt::Display for OrdinaryThemeSpriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid or unsupported ordinary theme SPR: {self:?}"
        )
    }
}

impl std::error::Error for OrdinaryThemeSpriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Envelope(error) => Some(error),
            Self::Layout(error) => Some(error),
            Self::Selection(error) => Some(error),
            _ => None,
        }
    }
}

/// Borrowed checked ordinary unpacked record; default remains8008/80.
#[derive(Debug)]
pub struct OrdinaryThemeSprite<'data> {
    envelope: SpriteEnvelope<'data>,
    layout: SpriteLayout<'data>,
}

impl<'data> OrdinaryThemeSprite<'data> {
    pub fn parse(bytes: &'data [u8]) -> Result<Self, OrdinaryThemeSpriteError> {
        Self::parse_with_profile(bytes, SpriteProfile::ThemeUnpacked80)
    }

    ///Explicit selected ordinary profile; shares exact full-offset/eager mapping.
    ///Packed profiles never enter this unpacked reader.
    pub fn parse_with_profile(
        bytes: &'data [u8],
        profile: SpriteProfile,
    ) -> Result<Self, OrdinaryThemeSpriteError> {
        if !matches!(
            profile,
            SpriteProfile::ThemeUnpacked80 | SpriteProfile::ThemeUnpacked32
        ) {
            return Err(OrdinaryThemeSpriteError::UnsupportedProfile(profile));
        }
        let envelope = SpriteEnvelope::parse_with_profile(bytes, profile)
            .map_err(OrdinaryThemeSpriteError::Envelope)?;
        let layout = SpriteLayout::parse_with_profile(&envelope, profile)
            .map_err(OrdinaryThemeSpriteError::Layout)?;
        let mut work = 0_usize;
        for (frame, record) in layout.frames().enumerate() {
            let extent = checked_extent(record, frame, layout.blob().len())?;
            let bytes = extent
                .mapped_width
                .checked_mul(extent.height)
                .ok_or(OrdinaryThemeSpriteError::SizeOverflow)?;
            work = work
                .checked_add(bytes)
                .ok_or(OrdinaryThemeSpriteError::SizeOverflow)?;
            if work > MAX_ORDINARY_REMAP_BYTES {
                return Err(OrdinaryThemeSpriteError::WorkLimitExceeded {
                    bytes: work,
                    maximum: MAX_ORDINARY_REMAP_BYTES,
                });
            }
        }
        Ok(Self { envelope, layout })
    }

    pub fn envelope(&self) -> &SpriteEnvelope<'data> {
        &self.envelope
    }
    pub fn layout(&self) -> &SpriteLayout<'data> {
        &self.layout
    }
    pub fn blob(&self) -> &'data [u8] {
        self.layout.blob()
    }

    /// Apply eager mappings to one fallibly allocated private blob copy.
    ///
    /// Overlapping frames observe bytes mapped by earlier directory records.
    /// Every current mapped-prefix index must remain within the compact profile;
    /// out-of-profile outputs encountered again are diagnostic. Tail columns and
    /// unreferenced bytes remain unchanged. Errors publish no partial owner and
    /// never mutate the borrowed source or a previous successful result.
    pub fn mapped<'layout>(
        &'layout self,
        remap: CompactIndexRemap<'_>,
    ) -> Result<OrdinaryThemePixels<'layout, 'data>, OrdinaryThemeSpriteError> {
        let maximum = self.layout.palette_entry_count() as u8;
        if remap.mapped_index(maximum).is_none() {
            return Err(OrdinaryThemeSpriteError::MissingProfileMapping { index: maximum });
        }
        let mut blob = Vec::new();
        blob.try_reserve_exact(self.blob().len())
            .map_err(|_| OrdinaryThemeSpriteError::AllocationFailed)?;
        blob.extend_from_slice(self.blob());
        for (frame, record) in self.layout.frames().enumerate() {
            let extent = checked_extent(record, frame, blob.len())?;
            // Original reader skips a frame when either signed extent is zero.
            if extent.width == 0 || extent.height == 0 {
                continue;
            }
            for row in 0..extent.height {
                let start = extent.offset + row * extent.width;
                for (column, byte) in blob[start..start + extent.mapped_width]
                    .iter_mut()
                    .enumerate()
                {
                    let index = *byte;
                    let mapped = if index <= maximum {
                        remap.mapped_index(index)
                    } else {
                        None
                    };
                    *byte = mapped.ok_or(OrdinaryThemeSpriteError::UnmappedIndex {
                        frame,
                        offset: start + column,
                        index,
                        maximum,
                    })?;
                }
            }
        }
        Ok(OrdinaryThemePixels {
            layout: &self.layout,
            blob,
        })
    }
}

/// Eagerly mapped owned pixels, with immutable borrowed selection metadata.
#[derive(Debug)]
pub struct OrdinaryThemePixels<'layout, 'data> {
    layout: &'layout SpriteLayout<'data>,
    blob: Vec<u8>,
}

impl OrdinaryThemePixels<'_, '_> {
    pub fn layout(&self) -> &SpriteLayout<'_> {
        self.layout
    }
    pub fn blob(&self) -> &[u8] {
        &self.blob
    }

    /// Borrow a checked full-word offset span for an explicit phase.
    /// Zero-area frames retain numeric geometry/offset and expose empty bytes.
    pub fn frame(&self, phase: u32) -> Result<OrdinaryThemeFrame<'_>, OrdinaryThemeSpriteError> {
        let selection =
            select_frame(self.layout, phase).map_err(OrdinaryThemeSpriteError::Selection)?;
        let extent = checked_extent(
            selection.frame,
            usize::from(selection.index),
            self.blob.len(),
        )?;
        Ok(OrdinaryThemeFrame {
            selection,
            blob_offset: extent.offset,
            stride: extent.width,
            bytes: &self.blob[extent.offset..extent.offset + extent.bytes],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryThemeFrame<'owner> {
    pub selection: SpriteSelection,
    pub blob_offset: usize,
    pub stride: usize,
    pub bytes: &'owner [u8],
}

struct FrameExtent {
    offset: usize,
    width: usize,
    height: usize,
    bytes: usize,
    mapped_width: usize,
}

fn checked_extent(
    record: SpriteFrameRecord,
    frame: usize,
    blob_bytes: usize,
) -> Result<FrameExtent, OrdinaryThemeSpriteError> {
    let (width, height) = record.extent();
    if width < 0 || height < 0 {
        return Err(OrdinaryThemeSpriteError::NegativeExtent {
            frame,
            width,
            height,
        });
    }
    let width = width as usize;
    let height = height as usize;
    if height != 0 && (1..=3).contains(&width) {
        return Err(OrdinaryThemeSpriteError::UnsafeNarrowFrame { frame, width });
    }
    let bytes = width
        .checked_mul(height)
        .ok_or(OrdinaryThemeSpriteError::SizeOverflow)?;
    let offset = record.word as usize;
    let end = offset
        .checked_add(bytes)
        .ok_or(OrdinaryThemeSpriteError::SizeOverflow)?;
    if end > blob_bytes {
        return Err(OrdinaryThemeSpriteError::FrameOutsideBlob {
            frame,
            offset,
            bytes,
            blob_bytes,
        });
    }
    Ok(FrameExtent {
        offset,
        width,
        height,
        bytes,
        mapped_width: width / 4 * 4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite_decode::{SpriteDecodeError, SpriteDecoder};
    use crate::sprite_frame::{SpriteFrameError, decode_frame};
    use crate::test_fixtures::Spr;

    fn frame(word: u32, width: i16, height: i16) -> SpriteFrameRecord {
        SpriteFrameRecord {
            word,
            left: -2,
            top: 3,
            right: -2 + width,
            bottom: 3 + height,
        }
    }

    fn fixture(profile: SpriteProfile, frames: &[SpriteFrameRecord], blob: &[u8]) -> Vec<u8> {
        let palette = vec![0; usize::from(profile.palette_count()) * 3];
        let mut sprite = Spr::new(b"ThemeCases", profile.marker(), &palette);
        if profile.marker() & 0x4000 != 0 {
            sprite = sprite.auxiliary(&[[0, 0, 4]]);
        }
        sprite.frames(0x1234_5678, [0, 12, 10], frames).finish(blob)
    }

    /// Map one stored index past the profile's palette; source bytes stay intact.
    fn assert_first_index_unmapped(profile: SpriteProfile, index: u8, maximum: u8) -> Vec<u8> {
        let bytes = fixture(profile, &[frame(0, 4, 1)], &[index, 0, 0, 0]);
        let original = bytes.clone();
        let sprite = OrdinaryThemeSprite::parse_with_profile(&bytes, profile).unwrap();
        assert_eq!(
            sprite
                .mapped(CompactIndexRemap::new(&[1; 80]).unwrap())
                .unwrap_err(),
            OrdinaryThemeSpriteError::UnmappedIndex {
                frame: 0,
                offset: 0,
                index,
                maximum
            }
        );
        assert_eq!(bytes, original);
        bytes
    }

    #[test]
    fn eager_rows_keep_stride_tails_unreferenced_bytes_and_immutable_source() {
        let blob = [90, 91, 92, 1, 0, 2, 3, 254, 4, 1, 0, 2, 255, 93];
        let bytes = fixture(SpriteProfile::ThemeUnpacked80, &[frame(3, 5, 2)], &blob);
        let original = bytes.clone();
        let sprite = OrdinaryThemeSprite::parse(&bytes).unwrap();
        assert_eq!(sprite.envelope().marker, 0x8008);
        assert_eq!(sprite.layout().auxiliary_count(), 0);
        assert_eq!(sprite.blob(), blob);
        let mut slots = [42; 80];
        slots[..4].copy_from_slice(&[7, 6, 5, 4]);
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let pixels = sprite.mapped(remap).unwrap();
        assert_eq!(
            pixels.blob(),
            [90, 91, 92, 7, 0, 6, 5, 254, 4, 7, 0, 6, 255, 93]
        );
        let view = pixels.frame(0).unwrap();
        assert_eq!((view.blob_offset, view.stride), (3, 5));
        assert_eq!(view.bytes, [7, 0, 6, 5, 254, 4, 7, 0, 6, 255]);
        assert_eq!((view.selection.offset_x, view.selection.offset_y), (8, 2));
        assert_eq!(sprite.mapped(remap).unwrap().blob(), pixels.blob());
        assert_eq!(bytes, original);
    }

    #[test]
    fn overlapping_visits_use_current_bytes_and_failed_mapping_publishes_nothing() {
        let bytes = fixture(
            SpriteProfile::ThemeUnpacked80,
            &[frame(0, 4, 1), frame(2, 4, 1)],
            &[1; 6],
        );
        let original = bytes.clone();
        let sprite = OrdinaryThemeSprite::parse(&bytes).unwrap();
        let mut slots = [1; 80];
        slots[..2].copy_from_slice(&[2, 3]);
        let pixels = sprite
            .mapped(CompactIndexRemap::new(&slots).unwrap())
            .unwrap();
        assert_eq!(pixels.blob(), [2, 2, 3, 3, 2, 2]);
        assert_eq!(pixels.frame(0x8000).unwrap().bytes, [3, 3, 2, 2]);
        slots[0] = 90;
        assert_eq!(
            sprite
                .mapped(CompactIndexRemap::new(&slots).unwrap())
                .unwrap_err(),
            OrdinaryThemeSpriteError::UnmappedIndex {
                frame: 1,
                offset: 2,
                index: 90,
                maximum: 80
            }
        );
        assert_eq!(pixels.blob(), [2, 2, 3, 3, 2, 2]);
        assert_eq!(bytes, original);
        assert_eq!(
            sprite
                .mapped(CompactIndexRemap::new(&[1; 79]).unwrap())
                .unwrap_err(),
            OrdinaryThemeSpriteError::MissingProfileMapping { index: 80 }
        );
    }

    #[test]
    fn geometry_checks_full_offsets_and_skips_zero_area_without_losing_selection() {
        for width in 1..=3 {
            let bytes = fixture(
                SpriteProfile::ThemeUnpacked80,
                &[frame(0, width, 1)],
                &[0; 16],
            );
            assert_eq!(
                OrdinaryThemeSprite::parse(&bytes).unwrap_err(),
                OrdinaryThemeSpriteError::UnsafeNarrowFrame {
                    frame: 0,
                    width: width as usize
                }
            );
        }
        for (width, height) in [(-1, 1), (4, -1)] {
            let bytes = fixture(
                SpriteProfile::ThemeUnpacked80,
                &[frame(0, width, height)],
                &[0; 16],
            );
            assert_eq!(
                OrdinaryThemeSprite::parse(&bytes).unwrap_err(),
                OrdinaryThemeSpriteError::NegativeExtent {
                    frame: 0,
                    width: i32::from(width),
                    height: i32::from(height)
                }
            );
        }
        let bytes = fixture(
            SpriteProfile::ThemeUnpacked80,
            &[frame(0x0100_0000, 4, 1)],
            &[0; 4],
        );
        assert_eq!(
            OrdinaryThemeSprite::parse(&bytes).unwrap_err(),
            OrdinaryThemeSpriteError::FrameOutsideBlob {
                frame: 0,
                offset: 0x0100_0000,
                bytes: 4,
                blob_bytes: 4
            }
        );
        let bytes = fixture(
            SpriteProfile::ThemeUnpacked80,
            &[frame(4, 2, 0), frame(4, 0, 9)],
            &[255; 4],
        );
        let sprite = OrdinaryThemeSprite::parse(&bytes).unwrap();
        let pixels = sprite
            .mapped(CompactIndexRemap::new(&[7; 80]).unwrap())
            .unwrap();
        assert_eq!(pixels.blob(), [255; 4]);
        let first = pixels.frame(0).unwrap();
        assert_eq!(
            (first.blob_offset, first.stride, first.bytes.len()),
            (4, 2, 0)
        );
        assert_eq!((first.selection.width, first.selection.height), (2, 0));
        let second = pixels.frame(0x8000).unwrap();
        assert_eq!(
            (second.blob_offset, second.stride, second.bytes.len()),
            (4, 0, 0)
        );
        assert_eq!((second.selection.width, second.selection.height), (0, 9));
    }

    #[test]
    fn malformed_records_and_overlap_work_claims_reject_before_mapping() {
        let bytes = fixture(SpriteProfile::ThemeUnpacked80, &[frame(0, 4, 1)], &[0; 4]);
        for end in [0, 7, 8, 20, bytes.len() - 1] {
            assert!(OrdinaryThemeSprite::parse(&bytes[..end]).is_err());
        }
        let mut adjacent = bytes.clone();
        adjacent.push(0);
        assert!(matches!(
            OrdinaryThemeSprite::parse(&adjacent),
            Err(OrdinaryThemeSpriteError::Envelope(
                SpriteError::TrailingBytes(1)
            ))
        ));
        let records = vec![frame(0, 256, 256); 257];
        let blob = vec![0; 256 * 256];
        let bytes = fixture(SpriteProfile::ThemeUnpacked80, &records, &blob);
        assert_eq!(
            OrdinaryThemeSprite::parse(&bytes).unwrap_err(),
            OrdinaryThemeSpriteError::WorkLimitExceeded {
                bytes: 257 * 256 * 256,
                maximum: MAX_ORDINARY_REMAP_BYTES
            }
        );
        assert_first_index_unmapped(SpriteProfile::ThemeUnpacked80, 81, 80);
    }

    #[test]
    fn explicit_packed32_profile_decodes_with_32_mappings_without_widening_default() {
        let bytes = fixture(
            SpriteProfile::ThemePacked32,
            &[frame(0, 4, 1)],
            &[0, 1, 31, 32, 0x80, 0],
        );
        assert!(matches!(
            SpriteEnvelope::parse(&bytes),
            Err(SpriteError::UnsupportedPaletteCount(32))
        ));
        let envelope =
            SpriteEnvelope::parse_with_profile(&bytes, SpriteProfile::ThemePacked32).unwrap();
        assert!(SpriteLayout::parse(&envelope).is_err());
        let layout =
            SpriteLayout::parse_with_profile(&envelope, SpriteProfile::ThemePacked32).unwrap();
        assert_eq!(layout.palette_entry_count(), 32);
        let slots = [128; 32];
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        assert_eq!(
            decode_frame(&mut decoder, 0).unwrap().bytes,
            [0, 128, 128, 128]
        );
        assert_eq!(
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&[1; 31]).unwrap()).unwrap_err(),
            SpriteDecodeError::MissingProfileMapping { index: 32 }
        );
        assert!(OrdinaryThemeSprite::parse(&bytes).is_err());
        let old = fixture(
            SpriteProfile::Packed80,
            &[frame(0, 4, 1)],
            &[1, 2, 3, 4, 0x80, 0],
        );
        let envelope = SpriteEnvelope::parse(&old).unwrap();
        assert_eq!(
            SpriteLayout::parse(&envelope)
                .unwrap()
                .palette_entry_count(),
            80
        );
    }

    #[test]
    fn packed_profiles_reject_the_first_index_beyond_their_palette_with_extra_mapping_storage() {
        for (profile, index, maximum) in [
            (SpriteProfile::ThemePacked32, 33, 32),
            (SpriteProfile::Packed16, 17, 16),
        ] {
            let bytes = fixture(profile, &[frame(0, 4, 1)], &[index, 0, 0, 0, 0x80, 0]);
            let original = bytes.clone();
            let envelope = SpriteEnvelope::parse_with_profile(&bytes, profile).unwrap();
            let layout = SpriteLayout::parse_with_profile(&envelope, profile).unwrap();
            let mut decoder =
                SpriteDecoder::new(&layout, CompactIndexRemap::new(&[1; 80]).unwrap()).unwrap();
            assert_eq!(
                decode_frame(&mut decoder, 0).unwrap_err(),
                SpriteFrameError::Decode(SpriteDecodeError::StoredIndexOutsideProfile {
                    offset: 0,
                    index,
                    maximum
                })
            );
            assert_eq!(bytes, original);
        }
    }

    #[test]
    fn packed16_keeps_one_based_palette_mapping_transparency_and_immutable_source() {
        let bytes = fixture(
            SpriteProfile::Packed16,
            &[frame(0, 4, 1)],
            &[0, 1, 15, 16, 0x80, 0],
        );
        let original = bytes.clone();
        assert_eq!(
            SpriteEnvelope::parse(&bytes),
            Err(SpriteError::UnsupportedPaletteCount(16))
        );
        let envelope = SpriteEnvelope::parse_with_profile(&bytes, SpriteProfile::Packed16).unwrap();
        let layout = SpriteLayout::parse_with_profile(&envelope, SpriteProfile::Packed16).unwrap();
        assert_eq!(layout.palette_entry_count(), 16);
        let slots: Vec<_> = (80..96).collect();
        let mut decoder =
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
        assert_eq!(
            decode_frame(&mut decoder, 0).unwrap().bytes,
            [0, 80, 94, 95]
        );
        assert_eq!(
            SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots[..15]).unwrap()).unwrap_err(),
            SpriteDecodeError::MissingProfileMapping { index: 16 }
        );
        for end in 0..bytes.len() {
            assert!(
                SpriteEnvelope::parse_with_profile(&bytes[..end], SpriteProfile::Packed16).is_err()
            );
        }
        assert_eq!(bytes, original);
    }

    #[test]
    fn unpacked32_is_explicit_and_retains_full_offsets_row_tails_and_source() {
        let bytes = fixture(
            SpriteProfile::ThemeUnpacked32,
            &[frame(3, 5, 2)],
            &[90, 91, 92, 0, 1, 31, 32, 255, 32, 31, 1, 0, 254, 93],
        );
        let original = bytes.clone();
        assert!(OrdinaryThemeSprite::parse(&bytes).is_err());
        assert!(SpriteEnvelope::parse(&bytes).is_err());
        let sprite =
            OrdinaryThemeSprite::parse_with_profile(&bytes, SpriteProfile::ThemeUnpacked32)
                .unwrap();
        assert_eq!(sprite.envelope().palette_entry_count, 32);
        assert_eq!(sprite.layout().auxiliary_count(), 0);
        assert!(SpriteLayout::parse(sprite.envelope()).is_err());
        let slots: Vec<u8> = (100..132).collect();
        let pixels = sprite
            .mapped(CompactIndexRemap::new(&slots).unwrap())
            .unwrap();
        assert_eq!(
            pixels.blob(),
            &[90, 91, 92, 0, 100, 130, 131, 255, 131, 130, 100, 0, 254, 93]
        );
        assert_eq!(pixels.frame(0).unwrap().blob_offset, 3);
        assert_eq!(pixels.frame(0).unwrap().stride, 5);
        assert_eq!(pixels.frame(0).unwrap().bytes, &pixels.blob()[3..13]);
        assert_eq!(
            sprite
                .mapped(CompactIndexRemap::new(&slots[..31]).unwrap())
                .unwrap_err(),
            OrdinaryThemeSpriteError::MissingProfileMapping { index: 32 }
        );
        assert_eq!(bytes, original);
        for profile in [
            SpriteProfile::Packed16,
            SpriteProfile::Packed80,
            SpriteProfile::ThemePacked32,
        ] {
            assert_eq!(
                OrdinaryThemeSprite::parse_with_profile(&bytes, profile).unwrap_err(),
                OrdinaryThemeSpriteError::UnsupportedProfile(profile)
            );
        }
    }

    #[test]
    fn unpacked32_rejects_wrong_count_index33_full_offset_and_truncation_without_widening() {
        let bytes = assert_first_index_unmapped(SpriteProfile::ThemeUnpacked32, 33, 32);
        let offset = fixture(
            SpriteProfile::ThemeUnpacked32,
            &[frame(0x0100_0000, 4, 1)],
            &[0; 4],
        );
        assert_eq!(
            OrdinaryThemeSprite::parse_with_profile(&offset, SpriteProfile::ThemeUnpacked32)
                .unwrap_err(),
            OrdinaryThemeSpriteError::FrameOutsideBlob {
                frame: 0,
                offset: 0x0100_0000,
                bytes: 4,
                blob_bytes: 4
            }
        );
        for end in 0..bytes.len() {
            assert!(
                OrdinaryThemeSprite::parse_with_profile(
                    &bytes[..end],
                    SpriteProfile::ThemeUnpacked32
                )
                .is_err()
            );
        }
        let at = SpriteEnvelope::parse_with_profile(&bytes, SpriteProfile::ThemeUnpacked32)
            .unwrap()
            .opaque_tail_offset
            - 32 * 3
            - 2;
        for count in [0_u16, 16, 31, 33, 79, 80, u16::MAX] {
            let mut changed = bytes.clone();
            changed[at..at + 2].copy_from_slice(&count.to_le_bytes());
            assert!(
                matches!(OrdinaryThemeSprite::parse_with_profile(&changed, SpriteProfile::ThemeUnpacked32),
                Err(OrdinaryThemeSpriteError::Envelope(SpriteError::UnsupportedPaletteCount(value))) if value==count)
            );
        }
    }
}
