//! Source terrain for the verified original nonzero-overlap plane profile.
//!
//! Original 0x459920/0x4166a0 bind LND ordinal 1 to terrain +0x38c0;
//! 0x417280 queries this plane through the verified mono getter. This adapter
//! assigns no universal solidity or gameplay role to the other images, scalar
//! or record arrays. Original metadata remains borrowed and presentation has
//! no mutable access to the independently owned simulation rows.

use std::fmt;

use w2_assets::{AssetError, AssetPath};
use w2_formats::image::ImageDepth;
use w2_formats::landscape::{LandscapeError, LandscapeRecord};
use w2_sim::borders::{BorderBounds, apply_borders};
use w2_sim::terrain::{MaskError, MaskLayout, MonoMask, MonoMaskMut};

pub const MAX_TERRAIN_DIMENSION: u16 = 4096;
pub const MAX_TERRAIN_PIXELS: usize = 4 * 1024 * 1024;
pub const MAX_TERRAIN_MASK_BYTES: usize = 1024 * 1024;
/// The original session constructor gives the metadata key table capacity 0x40.
pub const MAX_TERRAIN_PLACEMENT_KEYS: usize = 64;
const OVERLAP_PLANE: usize = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum TerrainSourceError {
    Landscape(LandscapeError),
    UnsupportedOverlapDepth(ImageDepth),
    DimensionTooLarge { width: u16, height: u16 },
    TooManyPixels { pixels: usize },
    DimensionMismatch { header: [u32; 2], plane: [u16; 2] },
    Mask(MaskError),
    MaskStorageTooLarge { bytes: usize },
    AllocationFailed { bytes: usize },
    SizeOverflow,
    UnsupportedNameEncoding { index: usize },
    UnsupportedArchiveNamespace { index: usize },
    ArchivePath { index: usize, error: AssetError },
}

impl fmt::Display for TerrainSourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Landscape(error) => write!(f, "Could not read terrain: {error}"),
            Self::UnsupportedOverlapDepth(depth) => write!(
                f,
                "Terrain overlap plane requires monochrome rows; found {depth:?}."
            ),
            Self::DimensionTooLarge { width, height } => write!(
                f,
                "Terrain plane is {width} × {height}; each axis is limited to {MAX_TERRAIN_DIMENSION}."
            ),
            Self::TooManyPixels { pixels } => write!(
                f,
                "Terrain plane has {pixels} pixels; the limit is {MAX_TERRAIN_PIXELS}."
            ),
            Self::DimensionMismatch { header, plane } => write!(
                f,
                "Terrain plane dimensions {plane:?} differ from header {header:?}; this profile requires matching dimensions."
            ),
            Self::Mask(error) => write!(f, "Could not import terrain rows: {error}"),
            Self::MaskStorageTooLarge { bytes } => write!(
                f,
                "Terrain rows need {bytes} bytes; the limit is {MAX_TERRAIN_MASK_BYTES}."
            ),
            Self::AllocationFailed { bytes } => write!(
                f,
                "Could not reserve {bytes} bytes for terrain. Close other resources and retry."
            ),
            Self::SizeOverflow => f.write_str("Terrain dimensions exceed supported storage."),
            Self::UnsupportedNameEncoding { index } => write!(
                f,
                "Terrain archive directory {index} is outside the supported Windows-1252 profile."
            ),
            Self::UnsupportedArchiveNamespace { index } => write!(
                f,
                "Legacy terrain directory {index} does not end in its supported data/level or data/water namespace."
            ),
            Self::ArchivePath { index, error } => write!(
                f,
                "Could not resolve terrain archive directory {index}: {error}"
            ),
        }
    }
}

impl std::error::Error for TerrainSourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Landscape(error) => Some(error),
            Self::Mask(error) => Some(error),
            Self::ArchivePath { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainArchivePaths {
    pub level: AssetPath,
    pub water: AssetPath,
}

/// Distinct original numeric metadata keys, retaining first insertion order.
///
/// Original callers supply value 1 for every key. Only the bounded key prefix
/// is exposed; no original table pointers or unspecified capacity bytes escape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainPlacementKeys {
    keys: [u32; MAX_TERRAIN_PLACEMENT_KEYS],
    count: usize,
}

impl TerrainPlacementKeys {
    pub fn as_slice(&self) -> &[u32] {
        &self.keys[..self.count]
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn append(&mut self, key: u32) {
        // Original 0x402a10 checks capacity before searching existing keys.
        if self.count < MAX_TERRAIN_PLACEMENT_KEYS && !self.as_slice().contains(&key) {
            self.keys[self.count] = key;
            self.count += 1;
        }
    }
}

/// Immutable original metadata plus independently owned mutable overlap rows.
#[derive(Clone, Debug)]
pub struct TerrainSource<'a> {
    landscape: LandscapeRecord<'a>,
    layout: MaskLayout,
    rows: Vec<u8>,
}

/// Owned authoritative rows, independent of the original resource lifetime.
#[derive(Clone, Debug)]
pub struct OwnedTerrain {
    layout: MaskLayout,
    rows: Vec<u8>,
    opaque_scalar: u32,
    placement_keys: TerrainPlacementKeys,
}

impl OwnedTerrain {
    /// Commit the match's fully checked staged rows without changing metadata.
    /// Extent rejection occurs before replacing the previous collision owner.
    pub(crate) fn replace_match_rows(&mut self, rows: Vec<u8>) -> Result<(), TerrainSourceError> {
        MonoMask::new(self.layout, &rows).map_err(TerrainSourceError::Mask)?;
        self.rows = rows;
        Ok(())
    }

    pub fn mask(&self) -> MonoMask<'_> {
        MonoMask::new(self.layout, &self.rows)
            .expect("private terrain layout and row extent remain valid")
    }

    pub fn mask_mut(&mut self) -> MonoMaskMut<'_> {
        MonoMaskMut::new(self.layout, &mut self.rows)
            .expect("private terrain layout and row extent remain valid")
    }

    pub fn opaque_scalar(&self) -> u32 {
        self.opaque_scalar
    }

    pub fn placement_keys(&self) -> TerrainPlacementKeys {
        self.placement_keys
    }

    pub fn border_flags(&self, force_all: bool) -> [bool; 4] {
        if force_all {
            [true; 4]
        } else {
            [false, false, self.opaque_scalar != 0, false]
        }
    }

    /// Change owned mono rows only; original source and presentation stay separate.
    pub fn prepare_borders(&mut self, force_all: bool) -> BorderBounds {
        let flags = self.border_flags(force_all);
        apply_borders(&mut self.mask_mut(), flags)
    }
}

impl<'a> TerrainSource<'a> {
    /// Move the existing aligned row allocation without copying it again.
    /// Original borrowed metadata is dropped; scalar and bounded keys stay raw.
    pub fn into_owned(self) -> OwnedTerrain {
        let placement_keys = self.placement_keys();
        OwnedTerrain {
            layout: self.layout,
            rows: self.rows,
            opaque_scalar: self.landscape.opaque_scalar,
            placement_keys,
        }
    }

    /// Parse the bounded LND profile and copy its bound mono overlap plane.
    ///
    /// The 4096-axis, 4 Mi-pixel, 1 MiB row limits and matching header/plane
    /// dimensions are defensive supported import policy. They do not model
    /// original malformed-input behavior. Opaque names can load successfully;
    /// archive path resolution is an explicit later operation.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TerrainSourceError> {
        let landscape = LandscapeRecord::parse(bytes).map_err(TerrainSourceError::Landscape)?;
        let plane = &landscape.images[OVERLAP_PLANE];
        if plane.depth != ImageDepth::Mono1 {
            return Err(TerrainSourceError::UnsupportedOverlapDepth(plane.depth));
        }
        if plane.width > MAX_TERRAIN_DIMENSION || plane.height > MAX_TERRAIN_DIMENSION {
            return Err(TerrainSourceError::DimensionTooLarge {
                width: plane.width,
                height: plane.height,
            });
        }
        let pixels = usize::from(plane.width)
            .checked_mul(usize::from(plane.height))
            .ok_or(TerrainSourceError::SizeOverflow)?;
        if pixels > MAX_TERRAIN_PIXELS {
            return Err(TerrainSourceError::TooManyPixels { pixels });
        }
        if u32::from(plane.width) != landscape.width || u32::from(plane.height) != landscape.height
        {
            return Err(TerrainSourceError::DimensionMismatch {
                header: [landscape.width, landscape.height],
                plane: [plane.width, plane.height],
            });
        }
        let layout =
            MaskLayout::aligned(plane.width, plane.height).map_err(TerrainSourceError::Mask)?;
        let bytes = layout.storage_bytes();
        if bytes > MAX_TERRAIN_MASK_BYTES {
            return Err(TerrainSourceError::MaskStorageTooLarge { bytes });
        }
        let mut rows = Vec::new();
        rows.try_reserve_exact(bytes)
            .map_err(|_| TerrainSourceError::AllocationFailed { bytes })?;
        rows.resize(bytes, 0);
        MonoMaskMut::import_packed_rows(layout, plane.rows, &mut rows)
            .map_err(TerrainSourceError::Mask)?;
        Ok(Self {
            landscape,
            layout,
            rows,
        })
    }

    /// Borrow original scalar, arrays, names, palettes and all image records.
    pub fn landscape(&self) -> &LandscapeRecord<'a> {
        &self.landscape
    }

    /// Read unscaled simulation rows without exposing mutable storage.
    pub fn mask(&self) -> MonoMask<'_> {
        MonoMask::new(self.layout, &self.rows)
            .expect("private terrain layout and row extent remain valid")
    }

    /// Decode only stored little-endian word bits, without assigning placement roles.
    pub fn first_record_words(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        record_words(self.landscape.first_records)
    }

    /// Decode only stored little-endian word bits, without assigning placement roles.
    pub fn second_record_words(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        record_words(self.landscape.second_records)
    }

    /// Return the original distinct wrapping keys from both stored arrays.
    ///
    /// Native callers at 0x4415e0/0x441619 shift word 0 by 16 and add word 1,
    /// forwarding each key with value 1 to the original capacity-64 table.
    /// The parser bounds each array to 32 records, so every input fits within
    /// this fixed capacity. No world-position or entity meaning is assigned.
    pub fn placement_keys(&self) -> TerrainPlacementKeys {
        let mut result = TerrainPlacementKeys {
            keys: [0; MAX_TERRAIN_PLACEMENT_KEYS],
            count: 0,
        };
        for [word0, word1] in self.first_record_words().chain(self.second_record_words()) {
            result.append(word0.wrapping_shl(16).wrapping_add(word1));
        }
        result
    }

    /// Resolve the two verified directory names to Level.dir and Water.dir paths.
    ///
    /// No file access occurs. Original raw names are unchanged; unsupported
    /// encoding, traversal and path aliases reject only this explicit resolution.
    /// Verified legacy drive paths are rebased from their final
    /// data/level/theme or data/water/variant components into the selected root.
    /// UNC and other absolute namespaces remain unsupported.
    pub fn archive_paths(&self) -> Result<TerrainArchivePaths, TerrainSourceError> {
        Ok(TerrainArchivePaths {
            level: archive_path(self.landscape.names[0], 0, "Level.dir")?,
            water: archive_path(self.landscape.names[1], 1, "Water.dir")?,
        })
    }
}

fn record_words(bytes: &[u8]) -> impl Iterator<Item = [u32; 2]> + '_ {
    bytes.as_chunks::<8>().0.iter().map(|row| {
        [
            u32::from_le_bytes([row[0], row[1], row[2], row[3]]),
            u32::from_le_bytes([row[4], row[5], row[6], row[7]]),
        ]
    })
}

fn archive_path(raw: &[u8], index: usize, filename: &str) -> Result<AssetPath, TerrainSourceError> {
    let directory = w2_formats::legacy_text::decode_windows1252(raw)
        .map_err(|_| TerrainSourceError::UnsupportedNameEncoding { index })?;
    let directory = archive_directory(&directory, index)?;
    let length = directory.as_str().len() + 1 + filename.len();
    let mut path = String::new();
    path.try_reserve_exact(length)
        .map_err(|_| TerrainSourceError::AllocationFailed { bytes: length })?;
    path.push_str(directory.as_str());
    path.push('/');
    path.push_str(filename);
    AssetPath::parse(&path).map_err(|error| TerrainSourceError::ArchivePath { index, error })
}

fn archive_directory(directory: &str, index: usize) -> Result<AssetPath, TerrainSourceError> {
    let fail = |error| TerrainSourceError::ArchivePath { index, error };
    let bytes = directory.as_bytes();
    let drive_absolute = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    if !drive_absolute {
        return AssetPath::parse(directory).map_err(fail);
    }

    // Validate every retained component before discarding the old install root.
    // This rejects traversal, device names, alternate streams and Windows aliases
    // even when they occur before an otherwise recognizable safe suffix.
    let stripped = AssetPath::parse(&directory[3..]).map_err(fail)?;
    let mut components = stripped.as_str().rsplit('/');
    let suffix = match (components.next(), components.next(), components.next()) {
        (Some(variant), Some(namespace), Some(data))
            if data.eq_ignore_ascii_case("data")
                && namespace.eq_ignore_ascii_case(if index == 0 { "level" } else { "water" }) =>
        {
            data.len() + 1 + namespace.len() + 1 + variant.len()
        }
        _ => return Err(TerrainSourceError::UnsupportedArchiveNamespace { index }),
    };
    // Component byte lengths locate the actual UTF-8 separator boundaries;
    // decoded legacy names are neither normalized nor reinterpreted as UTF-8.
    AssetPath::parse(&stripped.as_str()[stripped.as_str().len() - suffix..]).map_err(fail)
}
