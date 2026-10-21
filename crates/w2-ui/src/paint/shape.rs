//! Retained paint shapes and the layer-bound painter.
use super::*;

/// Paint-only foreground replacement over Unicode scalar indices in the
/// unchanged Galley source. Layout, hit testing and copying retain the Galley.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextColorOverride {
    pub characters: Range<usize>,
    pub color: Color32,
}
#[derive(Clone, Debug)]
pub struct TextShape {
    pub pos: Pos2,
    pub galley: Arc<Galley>,
    pub fallback_color: Color32,
    pub foreground_override: Option<TextColorOverride>,
}
impl TextShape {
    pub fn visual_bounding_rect(&self) -> Rect {
        self.galley
            .rect
            .union(self.galley.ink_rect)
            .translate(self.pos.to_vec2())
    }
}
#[derive(Clone, Debug)]
pub struct RectShape {
    pub rect: Rect,
    pub corner_radius: CornerRadius,
    pub fill: Color32,
    pub stroke: Stroke,
    pub stroke_kind: StrokeKind,
}
#[derive(Clone, Debug)]
pub struct CircleShape {
    pub center: Pos2,
    pub radius: f32,
    pub fill: Color32,
    pub stroke: Stroke,
}
#[derive(Clone, Debug)]
pub struct PathShape {
    pub points: Vec<Pos2>,
    pub closed: bool,
    pub fill: Color32,
    pub stroke: Stroke,
}
#[derive(Clone, Debug)]
pub enum Shape {
    Noop,
    Vec(Vec<Shape>),
    Rect(RectShape),
    Circle(CircleShape),
    LineSegment { points: [Pos2; 2], stroke: Stroke },
    Path(PathShape),
    Mesh(Arc<Mesh>),
    Text(TextShape),
}
impl Shape {
    pub fn mesh(mesh: Mesh) -> Self {
        Self::Mesh(Arc::new(mesh))
    }
    pub fn line(points: Vec<Pos2>, stroke: impl Into<Stroke>) -> Self {
        Self::Path(PathShape {
            points,
            closed: false,
            fill: Color32::TRANSPARENT,
            stroke: stroke.into(),
        })
    }
    pub fn rect_filled(rect: Rect, corner_radius: impl Into<CornerRadius>, fill: Color32) -> Self {
        Self::Rect(RectShape {
            rect,
            corner_radius: corner_radius.into(),
            fill,
            stroke: Stroke::NONE,
            stroke_kind: StrokeKind::Inside,
        })
    }
    pub fn convex_polygon(points: Vec<Pos2>, fill: Color32, stroke: impl Into<Stroke>) -> Self {
        Self::Path(PathShape {
            points,
            closed: true,
            fill,
            stroke: stroke.into(),
        })
    }
}
impl From<Mesh> for Shape {
    fn from(mesh: Mesh) -> Self {
        Self::Mesh(Arc::new(mesh))
    }
}
impl From<Arc<Mesh>> for Shape {
    fn from(mesh: Arc<Mesh>) -> Self {
        Self::Mesh(mesh)
    }
}
#[derive(Clone, Debug)]
pub struct ClippedShape {
    pub clip_rect: Rect,
    pub shape: Shape,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShapeIdx(pub usize);
#[derive(Clone)]
pub struct Painter {
    pub(crate) ctx: Context,
    pub(crate) layer_id: LayerId,
    pub(crate) clip_rect: Rect,
}
impl Painter {
    pub fn new(ctx: Context, layer_id: LayerId, clip_rect: Rect) -> Self {
        Self {
            ctx,
            layer_id,
            clip_rect,
        }
    }
    pub fn ctx(&self) -> &Context {
        &self.ctx
    }
    pub fn clip_rect(&self) -> Rect {
        self.clip_rect
    }
    pub fn with_clip_rect(&self, clip_rect: Rect) -> Self {
        Self {
            clip_rect: self.clip_rect.intersect(clip_rect),
            ..self.clone()
        }
    }
    pub fn add(&self, shape: impl Into<Shape>) -> ShapeIdx {
        self.ctx
            .add_shape(self.layer_id, self.clip_rect, shape.into())
    }
    pub fn set(&self, index: ShapeIdx, shape: impl Into<Shape>) {
        self.ctx.set_shape(index, shape.into());
    }
    pub fn extend(&self, shapes: impl IntoIterator<Item = Shape>) {
        for shape in shapes {
            self.add(shape);
        }
    }
    pub fn rect_filled(
        &self,
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        fill: Color32,
    ) -> ShapeIdx {
        self.add(Shape::rect_filled(rect, corner_radius, fill))
    }
    pub fn rect_stroke(
        &self,
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        stroke: impl Into<Stroke>,
        stroke_kind: StrokeKind,
    ) -> ShapeIdx {
        self.add(Shape::Rect(RectShape {
            rect,
            corner_radius: corner_radius.into(),
            fill: Color32::TRANSPARENT,
            stroke: stroke.into(),
            stroke_kind,
        }))
    }
    pub fn rect(
        &self,
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        fill: Color32,
        stroke: impl Into<Stroke>,
        stroke_kind: StrokeKind,
    ) -> ShapeIdx {
        self.add(Shape::Rect(RectShape {
            rect,
            corner_radius: corner_radius.into(),
            fill,
            stroke: stroke.into(),
            stroke_kind,
        }))
    }
    pub fn line_segment(&self, points: [Pos2; 2], stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::LineSegment {
            points,
            stroke: stroke.into(),
        })
    }
    pub fn circle_filled(&self, center: Pos2, radius: f32, fill: Color32) -> ShapeIdx {
        self.add(Shape::Circle(CircleShape {
            center,
            radius,
            fill,
            stroke: Stroke::NONE,
        }))
    }
    pub fn circle_stroke(&self, center: Pos2, radius: f32, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::Circle(CircleShape {
            center,
            radius,
            fill: Color32::TRANSPARENT,
            stroke: stroke.into(),
        }))
    }
    pub fn image(&self, texture_id: TextureId, rect: Rect, uv: Rect, tint: Color32) -> ShapeIdx {
        let mut mesh = Mesh::with_texture(texture_id);
        mesh.add_rect_with_uv(rect, uv, tint);
        self.add(mesh)
    }
    pub fn layout_no_wrap(&self, text: String, font_id: FontId, color: Color32) -> Arc<Galley> {
        Fonts.layout_no_wrap(text, font_id, color)
    }
    pub fn layout(
        &self,
        text: String,
        font_id: FontId,
        color: Color32,
        wrap_width: f32,
    ) -> Arc<Galley> {
        Fonts.layout(text, font_id, color, wrap_width)
    }
    pub fn galley(&self, pos: Pos2, galley: Arc<Galley>, fallback_color: Color32) -> ShapeIdx {
        self.add(Shape::Text(TextShape {
            pos,
            galley,
            fallback_color,
            foreground_override: None,
        }))
    }
    pub(crate) fn galley_with_foreground_override(
        &self,
        pos: Pos2,
        galley: Arc<Galley>,
        fallback_color: Color32,
        foreground_override: TextColorOverride,
    ) -> ShapeIdx {
        self.add(Shape::Text(TextShape {
            pos,
            galley,
            fallback_color,
            foreground_override: Some(foreground_override),
        }))
    }
    pub fn text(
        &self,
        pos: Pos2,
        anchor: Align2,
        text: impl ToString,
        font_id: FontId,
        color: Color32,
    ) -> Rect {
        let galley = self.layout_no_wrap(text.to_string(), font_id, color);
        let rect = anchor.anchor_rect(Rect::from_min_size(pos, galley.size()));
        self.galley(rect.min, galley, color);
        rect
    }
}
