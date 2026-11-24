//! Ordered, bounded scene quads sharing one retained atlas texture.
//! Explicit poses are presentation inputs, without entity IDs or gameplay rules.

use w2_render::indexed::IndexedDirection;
use w2_render::placement::{SpritePlacement, place_sprite_geometry};

use crate::scene_atlas::SceneAtlas;

pub(crate) const MAX_SCENE_INSTANCES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SceneInstance {
    pub frame: usize,
    pub placement: SpritePlacement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SceneQuad {
    pub frame: usize,
    /// Clipped source-pixel destination, with half-open right/bottom.
    pub rect: [usize; 4],
    /// Interior atlas UVs. Reversed instances have decreasing U.
    pub uv: [f32; 4],
    source: [usize; 2],
    reverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchError {
    InstanceCount,
    Frame,
    Extent,
    Allocation,
}

impl BatchError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::InstanceCount => "Scene preview exceeds its bounded sprite instance count.",
            Self::Frame => "Scene preview references an unavailable retained atlas frame.",
            Self::Extent => "Scene presentation dimensions or RGBA bytes are invalid.",
            Self::Allocation => "Could not reserve the retained scene sprite batch.",
        }
    }
}

#[derive(Debug)]
pub(crate) struct SceneBatch {
    instances: Vec<SceneInstance>,
    quads: Vec<SceneQuad>,
    extent: [u16; 2],
}

impl SceneBatch {
    pub(crate) fn new() -> Result<Self, BatchError> {
        let mut instances = Vec::new();
        instances
            .try_reserve_exact(MAX_SCENE_INSTANCES)
            .map_err(|_| BatchError::Allocation)?;
        let mut quads = Vec::new();
        quads
            .try_reserve_exact(MAX_SCENE_INSTANCES)
            .map_err(|_| BatchError::Allocation)?;
        Ok(Self {
            instances,
            quads,
            extent: [0, 0],
        })
    }

    /// Validate the whole ordered input before changing the retained batch.
    /// The prepared capacities are reused for all later updates.
    pub(crate) fn update(
        &mut self,
        atlas: &SceneAtlas,
        instances: &[SceneInstance],
        extent: [u16; 2],
    ) -> Result<bool, BatchError> {
        if instances.len() > MAX_SCENE_INSTANCES {
            return Err(BatchError::InstanceCount);
        }
        if extent.contains(&0) {
            return Err(BatchError::Extent);
        }
        for instance in instances {
            if atlas.frame(instance.frame).is_none() {
                return Err(BatchError::Frame);
            }
        }
        let changed = self.extent != extent
            || self.instances != instances
            || !self.quads.iter().copied().eq(instances
                .iter()
                .filter_map(|instance| quad(atlas, *instance, extent)));
        if !changed {
            return Ok(false);
        }
        self.instances.clear();
        self.instances.extend_from_slice(instances);
        self.quads.clear();
        self.quads.extend(
            instances
                .iter()
                .filter_map(|instance| quad(atlas, *instance, extent)),
        );
        self.extent = extent;
        Ok(true)
    }

    pub(crate) fn quads(&self) -> &[SceneQuad] {
        &self.quads
    }

    pub(crate) fn bounds(&self) -> Option<[usize; 4]> {
        self.quads().iter().map(|quad| quad.rect).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
    }

    /// CPU compatibility composition: supplied frames have binary alpha.
    /// Caller restores terrain first; opaque instances overlay in input order.
    pub(crate) fn paint_rgba(&self, atlas: &SceneAtlas, rgba: &mut [u8]) -> Result<(), BatchError> {
        let width = usize::from(self.extent[0]);
        let height = usize::from(self.extent[1]);
        if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
            return Err(BatchError::Extent);
        }
        // Preflight the supplied atlas for every quad before the first write.
        // WorldScene retains one immutable atlas, but a mismatched caller still
        // receives an atomic error instead of a partially composed image.
        for quad in &self.quads {
            let frame = atlas.frame(quad.frame).ok_or(BatchError::Frame)?;
            if quad.source[0] + quad.rect[2] - quad.rect[0] > usize::from(frame.info.width)
                || quad.source[1] + quad.rect[3] - quad.rect[1] > usize::from(frame.info.height)
            {
                return Err(BatchError::Frame);
            }
        }
        for quad in &self.quads {
            let frame = atlas.frame(quad.frame).expect("preflighted atlas frame");
            let fw = usize::from(frame.info.width);
            for y in quad.rect[1]..quad.rect[3] {
                let sy = quad.source[1] + y - quad.rect[1];
                for x in quad.rect[0]..quad.rect[2] {
                    let column = quad.source[0] + x - quad.rect[0];
                    let sx = if quad.reverse {
                        fw - 1 - column
                    } else {
                        column
                    };
                    let from =
                        ((frame.top + sy) * usize::from(atlas.image().width) + frame.left + sx) * 4;
                    if atlas.image().rgba[from + 3] == 255 {
                        let to = (y * width + x) * 4;
                        rgba[to..to + 4].copy_from_slice(&atlas.image().rgba[from..from + 4]);
                    }
                }
            }
        }
        Ok(())
    }

    /// One w2-ui mesh for every visible ordered instance, using one texture ID.
    /// The caller supplies the FINAL displayed terrain rectangle and clip.
    pub(crate) fn mesh(&self, texture: w2_ui::TextureId, image_rect: w2_ui::Rect) -> w2_ui::Mesh {
        use w2_ui::{Color32, Mesh, Rect, pos2};
        let mut mesh = Mesh::with_texture(texture);
        mesh.reserve_vertices(self.quads.len() * 4);
        mesh.reserve_triangles(self.quads.len() * 2);
        for quad in &self.quads {
            let map = |x: usize, y: usize| {
                pos2(
                    image_rect.left() + x as f32 / f32::from(self.extent[0]) * image_rect.width(),
                    image_rect.top() + y as f32 / f32::from(self.extent[1]) * image_rect.height(),
                )
            };
            mesh.add_rect_with_uv(
                Rect::from_min_max(
                    map(quad.rect[0], quad.rect[1]),
                    map(quad.rect[2], quad.rect[3]),
                ),
                Rect::from_min_max(pos2(quad.uv[0], quad.uv[1]), pos2(quad.uv[2], quad.uv[3])),
                Color32::WHITE,
            );
        }
        mesh
    }
}

fn quad(atlas: &SceneAtlas, instance: SceneInstance, extent: [u16; 2]) -> Option<SceneQuad> {
    let frame = atlas.frame(instance.frame)?;
    let width = usize::from(frame.info.width);
    let height = usize::from(frame.info.height);
    let placed = place_sprite_geometry(width as u32, height as u32, instance.placement);
    let dx = i64::from(placed.dx);
    let dy = i64::from(placed.dy);
    let left = dx.max(0);
    let top = dy.max(0);
    let right = (dx + width as i64).min(i64::from(extent[0]));
    let bottom = (dy + height as i64).min(i64::from(extent[1]));
    if left >= right || top >= bottom {
        return None;
    }
    let x0 = (left - dx) as usize;
    let x1 = (right - dx) as usize;
    let y0 = (top - dy) as usize;
    let y1 = (bottom - dy) as usize;
    let reverse = instance.placement.direction == IndexedDirection::ReverseX;
    let (u0, u1) = if reverse {
        (width - x0, width - x1)
    } else {
        (x0, x1)
    };
    Some(SceneQuad {
        frame: instance.frame,
        rect: [left as usize, top as usize, right as usize, bottom as usize],
        uv: [
            (frame.left + u0) as f32 / f32::from(atlas.image().width),
            (frame.top + y0) as f32 / f32::from(atlas.image().height),
            (frame.left + u1) as f32 / f32::from(atlas.image().width),
            (frame.top + y1) as f32 / f32::from(atlas.image().height),
        ],
        source: [x0, y0],
        reverse,
    })
}
