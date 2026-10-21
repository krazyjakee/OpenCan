//! Colours, strokes, meshes, images, text layout and retained shapes.
mod shape;
mod text;
mod texture;
pub use shape::*;
pub use text::*;
pub use texture::*;

use crate::{Align, Align2, Context, LayerId, Pos2, Rect, Vec2, pos2, vec2};
use ab_glyph::{Font, GlyphId, ScaleFont, point};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct Color32(pub [u8; 4]);
impl Color32 {
    pub const TRANSPARENT: Self = Self([0, 0, 0, 0]);
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    pub const WHITE: Self = Self([255, 255, 255, 255]);
    pub const RED: Self = Self([255, 0, 0, 255]);
    pub const GREEN: Self = Self([0, 255, 0, 255]);
    pub const BLUE: Self = Self([0, 0, 255, 255]);
    pub const YELLOW: Self = Self([255, 255, 0, 255]);
    pub const GRAY: Self = Self([128, 128, 128, 255]);
    pub const LIGHT_YELLOW: Self = Self([255, 255, 224, 255]);
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }
    pub const fn from_gray(value: u8) -> Self {
        Self::from_rgb(value, value, value)
    }
    pub const fn from_rgba_unmultiplied(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }
    pub const fn r(self) -> u8 {
        self.0[0]
    }
    pub const fn g(self) -> u8 {
        self.0[1]
    }
    pub const fn b(self) -> u8 {
        self.0[2]
    }
    pub const fn a(self) -> u8 {
        self.0[3]
    }
    pub const fn to_array(self) -> [u8; 4] {
        self.0
    }
    pub const fn to_srgba_unmultiplied(self) -> [u8; 4] {
        self.0
    }
    pub fn gamma_multiply(self, factor: f32) -> Self {
        Self([
            self.r(),
            self.g(),
            self.b(),
            (f32::from(self.a()) * factor).round().clamp(0.0, 255.0) as u8,
        ])
    }
}
impl From<[u8; 4]> for Color32 {
    fn from(value: [u8; 4]) -> Self {
        Self(value)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color32,
}
impl Stroke {
    pub const NONE: Self = Self {
        width: 0.0,
        color: Color32::TRANSPARENT,
    };
    pub fn new(width: f32, color: Color32) -> Self {
        Self { width, color }
    }
}
impl From<(f32, Color32)> for Stroke {
    fn from(value: (f32, Color32)) -> Self {
        Self::new(value.0, value.1)
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StrokeKind {
    Inside,
    #[default]
    Middle,
    Outside,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CornerRadius {
    pub nw: u8,
    pub ne: u8,
    pub sw: u8,
    pub se: u8,
}
impl CornerRadius {
    pub const ZERO: Self = Self {
        nw: 0,
        ne: 0,
        sw: 0,
        se: 0,
    };
    pub const fn same(radius: u8) -> Self {
        Self {
            nw: radius,
            ne: radius,
            sw: radius,
            se: radius,
        }
    }
}
impl From<f32> for CornerRadius {
    fn from(value: f32) -> Self {
        Self::same(value.clamp(0.0, 255.0) as u8)
    }
}
impl From<u8> for CornerRadius {
    fn from(value: u8) -> Self {
        Self::same(value)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: Pos2,
    pub uv: Pos2,
    pub color: Color32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub indices: Vec<u32>,
    pub vertices: Vec<Vertex>,
    pub texture_id: TextureId,
}
impl Mesh {
    pub fn add_colored_rect(&mut self, rect: Rect, color: Color32) {
        self.add_rect_with_uv(rect, Rect::from_min_max(Pos2::ZERO, Pos2::ZERO), color);
    }
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
    pub fn with_texture(texture_id: TextureId) -> Self {
        Self {
            texture_id,
            ..Self::default()
        }
    }
    pub fn reserve_vertices(&mut self, count: usize) {
        self.vertices.reserve(count);
    }
    pub fn reserve_triangles(&mut self, count: usize) {
        self.indices.reserve(count.saturating_mul(3));
    }
    pub fn add_rect_with_uv(&mut self, rect: Rect, uv: Rect, color: Color32) {
        let base = self.vertices.len() as u32;
        self.vertices.extend([
            Vertex {
                pos: rect.left_top(),
                uv: uv.left_top(),
                color,
            },
            Vertex {
                pos: rect.right_top(),
                uv: uv.right_top(),
                color,
            },
            Vertex {
                pos: rect.right_bottom(),
                uv: uv.right_bottom(),
                color,
            },
            Vertex {
                pos: rect.left_bottom(),
                uv: uv.left_bottom(),
                color,
            },
        ]);
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    pub fn calc_bounds(&self) -> Rect {
        let mut rect = Rect::NOTHING;
        for vertex in &self.vertices {
            rect.extend_with(vertex.pos);
        }
        rect
    }
    pub fn is_valid(&self) -> bool {
        self.indices.len().is_multiple_of(3)
            && self
                .indices
                .iter()
                .all(|index| (*index as usize) < self.vertices.len())
    }
}
