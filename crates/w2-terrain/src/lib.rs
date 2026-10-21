//! Deterministic terrain jobs over explicit decoded inputs and isolated RNG.
//! No asset paths, filesystem, wall clock, process or match state are consulted.
#![no_std]
extern crate alloc;

use alloc::vec::Vec;
use core::fmt;
use w2_content::generation_random::GenerationPrelude;

mod geometry;
mod math;
pub use math::MathProfile;
mod objects;
mod paint;
mod pipeline;
mod placement;
pub use pipeline::generate;

pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 696;
pub const CELL_WIDTH: usize = WIDTH / 8;
pub const CELL_HEIGHT: usize = HEIGHT / 8;
pub const MAX_OBJECTS: usize = 32;
pub const MAX_VARIANTS: usize = MAX_OBJECTS * 2;
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_THEME_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CONTROL_POINTS: usize = 2048;
pub const GENERATOR_REVISION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Mode {
    Generate = 0,
    Grafitti = 1,
    Preview = 2,
    Thumbnail = 4,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainKind {
    Open,
    Cavern,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub mode: Mode,
    /// Explicit significand profile; the normal host selects recovered53-bit.
    pub math_profile: MathProfile,
    /// Original shape code: low bit is kind, other bits retain seed intent.
    pub shape_seed: u32,
    pub decoration_seed: u32,
    pub object_amount: u8,
    pub roughness: [u8; 2],
    /// Grafitti's stored scalar, independent of its fixed shape prelude.
    pub border_scalar: u32,
}
impl Request {
    pub const fn shape_code(seed: u32, kind: TerrainKind) -> u32 {
        (seed & !1)
            | match kind {
                TerrainKind::Open => 0,
                TerrainKind::Cavern => 1,
            }
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.object_amount > 100 || self.roughness.iter().any(|value| *value > 100) {
            return Err(Error::UnsupportedSettings);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    UnsupportedSettings,
    InvalidImage,
    InvalidTheme,
    InvalidObject,
    InvalidDrawing,
    Arithmetic,
    ControlPointLimit,
    PlacementLimit,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cancelled=>"Terrain generation cancelled.",
            Self::UnsupportedSettings=>"Terrain amount and roughness must be between 0 and 100.",
            Self::InvalidImage=>"Terrain image dimensions or pixels are invalid.",
            Self::InvalidTheme=>"Choose a supported terrain theme.",
            Self::InvalidObject=>"Terrain theme object settings are invalid.",
            Self::InvalidDrawing=>"Grafitti requires a 1920 × 696 monochrome drawing.",
            Self::Arithmetic=>"Terrain geometry exceeds the supported coordinate range.",
            Self::ControlPointLimit=>"Terrain shape exceeds the supported curve complexity. Choose another seed or roughness.",
            Self::PlacementLimit=>"Could not create enough starting positions. Choose another seed or drawing.",
        })
    }
}
impl core::error::Error for Error {}

/// Dense top-origin palette indices. All themes share the explicit palette.
#[derive(Clone, PartialEq, Eq)]
pub struct IndexedImage {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}
impl fmt::Debug for IndexedImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IndexedImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("stored_bytes", &self.pixels.len())
            .field(
                "nonzero_pixels",
                &self.pixels.iter().filter(|value| **value != 0).count(),
            )
            .finish_non_exhaustive()
    }
}
impl IndexedImage {
    pub fn new(width: u16, height: u16, pixels: Vec<u8>) -> Result<Self, Error> {
        let image = Self {
            width,
            height,
            pixels,
        };
        if image.is_valid() {
            Ok(image)
        } else {
            Err(Error::InvalidImage)
        }
    }
    fn is_valid(&self) -> bool {
        let count = usize::from(self.width) * usize::from(self.height);
        self.width != 0
            && self.height != 0
            && count <= MAX_IMAGE_BYTES
            && self.pixels.len() == count
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            0
        } else {
            self.pixels[y as usize * usize::from(self.width) + x as usize]
        }
    }
    pub fn set(&mut self, x: i32, y: i32, value: u8) {
        if x >= 0 && y >= 0 && x < i32::from(self.width) && y < i32::from(self.height) {
            self.pixels[y as usize * usize::from(self.width) + x as usize] = value;
        }
    }
}
/// Exactly packed LSB-first rows, independent of any renderer alignment.
#[derive(Clone, PartialEq, Eq)]
pub struct MonoImage {
    pub width: u16,
    pub height: u16,
    pub rows: Vec<u8>,
}
impl fmt::Debug for MonoImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MonoImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("stored_bytes", &self.rows.len())
            .field(
                "set_stored_bits",
                &self
                    .rows
                    .iter()
                    .map(|byte| u64::from(byte.count_ones()))
                    .sum::<u64>(),
            )
            .finish_non_exhaustive()
    }
}
impl MonoImage {
    pub fn new(width: u16, height: u16, rows: Vec<u8>) -> Result<Self, Error> {
        let bytes = usize::from(width).div_ceil(8) * usize::from(height);
        if width == 0 || height == 0 || bytes > MAX_IMAGE_BYTES || rows.len() != bytes {
            return Err(Error::InvalidImage);
        }
        Ok(Self {
            width,
            height,
            rows,
        })
    }
    pub fn from_indexed(image: &IndexedImage) -> Self {
        let stride = usize::from(image.width).div_ceil(8);
        let mut rows = alloc::vec![0; stride * usize::from(image.height)];
        for y in 0..usize::from(image.height) {
            for x in 0..usize::from(image.width) {
                if image.pixels[y * usize::from(image.width) + x] != 0 {
                    rows[y * stride + (x >> 3)] |= 1 << (x & 7);
                }
            }
        }
        Self {
            width: image.width,
            height: image.height,
            rows,
        }
    }
    pub fn get(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            return false;
        }
        self.rows[y as usize * usize::from(self.width).div_ceil(8) + (x as usize >> 3)]
            & (1 << (x & 7))
            != 0
    }
    pub fn set(&mut self, x: i32, y: i32, value: bool) {
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            return;
        }
        let at = y as usize * usize::from(self.width).div_ceil(8) + (x as usize >> 3);
        let bit = 1 << (x & 7);
        if value {
            self.rows[at] |= bit;
        } else {
            self.rows[at] &= !bit;
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub weight: u32,
    pub operation: u32,
    pub second_mask: bool,
    pub first_mask: bool,
    pub reserve_cells: bool,
    pub direction: u8,
    pub image: IndexedImage,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub palette: [[u8; 3]; 256],
    pub text: IndexedImage,
    pub soil: IndexedImage,
    pub grass: IndexedImage,
    pub bridges: [IndexedImage; 3],
    /// Original then reflected for each index.txt name, preserving weights/order.
    pub objects: Vec<Object>,
}
impl Theme {
    pub fn validate(&self) -> Result<(), Error> {
        if self.objects.len() > MAX_VARIANTS {
            return Err(Error::InvalidTheme);
        }
        for image in [
            &self.text,
            &self.soil,
            &self.grass,
            &self.bridges[0],
            &self.bridges[1],
            &self.bridges[2],
        ]
        .into_iter()
        .chain(self.objects.iter().map(|object| &object.image))
        {
            if !image.is_valid() {
                return Err(Error::InvalidImage);
            }
        }
        if self.text.width != 256 || self.text.height != 256 || self.grass.width < 128 {
            return Err(Error::InvalidTheme);
        }
        let mut bytes = self.text.pixels.len() + self.soil.pixels.len() + self.grass.pixels.len();
        bytes += self
            .bridges
            .iter()
            .map(|value| value.pixels.len())
            .sum::<usize>();
        let mut total_weight = 0i32;
        for object in &self.objects {
            bytes += object.image.pixels.len();
            if object.direction > 3
                || object.weight > i32::MAX as u32
                || usize::from(object.image.width).div_ceil(8) >= CELL_WIDTH
                || usize::from(object.image.height).div_ceil(8) >= CELL_HEIGHT
            {
                return Err(Error::InvalidObject);
            }
            total_weight = total_weight
                .checked_add(object.weight as i32)
                .ok_or(Error::InvalidObject)?;
        }
        if bytes > MAX_THEME_BYTES {
            return Err(Error::InvalidTheme);
        }
        Ok(())
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Trace {
    pub prelude: GenerationPrelude,
    pub after_geometry: u32,
    pub after_objects: u32,
    pub after_placements: u32,
    pub control_points: Vec<[i32; 2]>,
}
impl fmt::Debug for Trace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Trace")
            .field("prelude", &self.prelude)
            .field("after_geometry", &self.after_geometry)
            .field("after_objects", &self.after_objects)
            .field("after_placements", &self.after_placements)
            .field("control_point_count", &self.control_points.len())
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Full-size untextured geometry for subsequent editing. Generate/Grafitti
    /// only: captured before grass, object flags, placement clearing or bridges.
    pub source_drawing: Option<MonoImage>,
    pub mode: Mode,
    pub scalar: u32,
    /// Color only for a complete generated landscape; previews remain mono.
    pub color: Option<IndexedImage>,
    /// Used compact palette RGB entries, matching ascending source index order.
    pub palette: Vec<[u8; 3]>,
    pub masks: [MonoImage; 2],
    pub reservations: MonoImage,
    pub placements: Vec<[u32; 2]>,
    pub trace: Trace,
}
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub theme: Option<&'a Theme>,
    pub drawing: Option<&'a MonoImage>,
}

#[cfg(test)]
mod tests;
