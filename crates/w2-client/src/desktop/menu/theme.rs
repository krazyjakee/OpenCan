//! The parchment-and-crimson look: palette, sizing and paint primitives.
//!
//! Shapes are built as meshes so panels can carry the parchment texture,
//! vertical gradients, torn edges and soft shadows. Every filled shape is a
//! star-shaped outline, fanned from its centre with a one-point feather ring
//! for anti-aliasing.

use std::sync::Arc;

use w2_ui as ui;
use w2_ui::{Color32, MenuFont, Pos2, Rect, Vec2, pos2, vec2};

use super::bitmap_text;

pub const INK: Color32 = Color32::from_rgb(0x3a, 0x1a, 0x08);
pub const INK_SOFT: Color32 = Color32::from_rgb(0x6b, 0x3a, 0x12);
pub const PAPER: Color32 = Color32::from_rgb(0xf7, 0xe7, 0xa1);
pub const PAPER_DEEP: Color32 = Color32::from_rgb(0xe2, 0xc6, 0x6a);
pub const CRIMSON: Color32 = Color32::from_rgb(0xd0, 0x21, 0x3c);
pub const CRIMSON_DEEP: Color32 = Color32::from_rgb(0x8a, 0x0d, 0x22);
pub const CRIMSON_LIP: Color32 = Color32::from_rgb(0x4a, 0x06, 0x12);
pub const START_TOP: Color32 = Color32::from_rgb(0xff, 0x45, 0x60);
pub const GOLD: Color32 = Color32::from_rgb(0xff, 0xcf, 0x3f);
pub const SKY: Color32 = Color32::from_rgb(0x0d, 0x16, 0x30);
pub const WHITE: Color32 = Color32::from_rgb(0xff, 0xfa, 0xf0);
pub const INPUT_BORDER: Color32 = Color32::from_rgb(0x9c, 0x74, 0x3d);
pub const DIVIDER: Color32 = Color32::from_rgb(0xb7, 0x8d, 0x48);
pub const TEAM_COLOURS: [Color32; 6] = [
    Color32::from_rgb(0xe8, 0x31, 0x3f),
    Color32::from_rgb(0x2f, 0x7f, 0xe6),
    Color32::from_rgb(0x3f, 0xb2, 0x4b),
    Color32::from_rgb(0xe8, 0xb5, 0x1f),
    Color32::from_rgb(0xa2, 0x4f, 0xe0),
    Color32::from_rgb(0x22, 0xb8, 0xb8),
];

/// `rgba(20,8,2,a)`, the translucent dark used under chips and bars.
pub fn dusk(alpha: f32) -> Color32 {
    with_alpha(Color32::from_rgb(20, 8, 2), alpha)
}

/// `rgba(58,26,8,a)`, ink at reduced opacity.
pub fn ink(alpha: f32) -> Color32 {
    with_alpha(INK, alpha)
}

pub fn with_alpha(colour: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        colour.r(),
        colour.g(),
        colour.b(),
        (alpha.clamp(0.0, 1.0) * f32::from(colour.a())).round() as u8,
    )
}

pub fn lerp_colour(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Scale a colour's brightness (CSS `brightness()`), alpha unchanged.
pub fn brightness(colour: Color32, factor: f32) -> Color32 {
    let scale = |x: u8| (f32::from(x) * factor).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        scale(colour.r()),
        scale(colour.g()),
        scale(colour.b()),
        colour.a(),
    )
}

/// Vertex colours are premultiplied by the renderer's blend state; w2-ui's
/// Color32 is unmultiplied, so a translucent vertex needs no change here.
fn vertex(pos: Pos2, uv: Pos2, color: Color32) -> ui::Vertex {
    ui::Vertex { pos, uv, color }
}

/// The menu's unit of size: CSS `clamp(13px, 1.05vw + 0.35vh, 22px)` times
/// the Menu size setting.
pub fn rem_for(screen: Rect, menu_size: f32) -> f32 {
    (1.05 * screen.width() / 100.0 + 0.35 * screen.height() / 100.0).clamp(13.0, 22.0) * menu_size
}

/// The system display face. Titles, headings and buttons drawn through
/// [`text`] may use the game's bitmap face instead (`bitmap_text`).
pub fn display(size: f32) -> ui::FontId {
    MenuFont::Display.id(size)
}

pub fn body(size: f32) -> ui::FontId {
    MenuFont::Body.id(size)
}

/// How a filled outline is coloured.
#[derive(Clone, Copy)]
pub enum Fill {
    Solid(Color32),
    /// Top-to-bottom gradient across the shape's bounds.
    Vertical(Color32, Color32),
    /// Left-to-right gradient across the shape's bounds.
    Horizontal(Color32, Color32),
    /// A texture laid over `cover` (CSS `background-size: cover` area),
    /// tinted.
    Texture {
        id: ui::TextureId,
        cover: Rect,
        uv: Rect,
        tint: Color32,
    },
}

impl Fill {
    fn colour_uv(&self, pos: Pos2, bounds: Rect) -> (Color32, Pos2) {
        match *self {
            Self::Solid(colour) => (colour, Pos2::ZERO),
            Self::Vertical(top, bottom) => {
                let t = (pos.y - bounds.top()) / bounds.height().max(1.0);
                (lerp_colour(top, bottom, t), Pos2::ZERO)
            }
            Self::Horizontal(left, right) => {
                let t = (pos.x - bounds.left()) / bounds.width().max(1.0);
                (lerp_colour(left, right, t), Pos2::ZERO)
            }
            Self::Texture {
                cover, uv, tint, ..
            } => {
                let u = (pos.x - cover.left()) / cover.width().max(1.0);
                let v = (pos.y - cover.top()) / cover.height().max(1.0);
                (
                    tint,
                    pos2(uv.left() + u * uv.width(), uv.top() + v * uv.height()),
                )
            }
        }
    }

    fn texture(&self) -> ui::TextureId {
        match *self {
            Self::Texture { id, .. } => id,
            _ => ui::TextureId::default(),
        }
    }
}

/// Rounded-rectangle outline, clockwise from the top-left corner.
pub fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let segments = ((radius / 2.0).ceil() as usize).clamp(1, 12);
    let corners = [
        (pos2(rect.left() + radius, rect.top() + radius), 180.0f32),
        (pos2(rect.right() - radius, rect.top() + radius), 270.0),
        (pos2(rect.right() - radius, rect.bottom() - radius), 0.0),
        (pos2(rect.left() + radius, rect.bottom() - radius), 90.0),
    ];
    let mut points = Vec::with_capacity(4 * (segments + 1));
    for (centre, start) in corners {
        for step in 0..=segments {
            let angle = (start + 90.0 * step as f32 / segments as f32).to_radians();
            points.push(centre + vec2(angle.cos(), angle.sin()) * radius);
        }
    }
    points
}

/// A torn-paper outline: the rounded rectangle resampled every few points
/// and pushed in or out by smooth deterministic noise (`seed`).
pub fn torn_outline(rect: Rect, radius: f32, roughness: f32, seed: u32) -> Vec<Pos2> {
    let base = rounded_outline(rect, radius);
    let centre = rect.center();
    let mut points = Vec::new();
    let step = (roughness * 1.6).max(3.0);
    for (index, &a) in base.iter().enumerate() {
        let b = base[(index + 1) % base.len()];
        let count = ((b - a).length() / step).ceil().max(1.0) as usize;
        for k in 0..count {
            points.push(a + (b - a) * (k as f32 / count as f32));
        }
    }
    let total = points.len().max(1) as f32;
    for (index, point) in points.iter_mut().enumerate() {
        let t = index as f32 / total;
        let noise =
            smooth_noise(t * 40.0, seed) * 0.7 + smooth_noise(t * 140.0, seed ^ 0x9e37) * 0.3;
        let outward = (*point - centre).normalized();
        *point += outward * noise * roughness;
    }
    points
}

fn hash(n: i32, seed: u32) -> f32 {
    let mut x = (n as u32).wrapping_mul(0x27d4_eb2d) ^ seed.wrapping_mul(0x1656_67b1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    (x & 0xffff) as f32 / 32767.5 - 1.0
}

/// Value noise in −1..1, smooth between integer lattice points.
fn smooth_noise(t: f32, seed: u32) -> f32 {
    let i = t.floor() as i32;
    let f = t - t.floor();
    let s = f * f * (3.0 - 2.0 * f);
    hash(i, seed) * (1.0 - s) + hash(i + 1, seed) * s
}

/// Fill a star-shaped outline (every point visible from its centroid) with
/// an anti-aliased feather of `feather` points.
pub fn fill_outline(painter: &ui::Painter, outline: &[Pos2], fill: Fill, feather: f32) {
    if outline.len() < 3 {
        return;
    }
    let mut bounds = Rect::NOTHING;
    for point in outline {
        bounds.extend_with(*point);
    }
    let centre = outline.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / outline.len() as f32;
    let centre = centre.to_pos2();
    let mut mesh = ui::Mesh::with_texture(fill.texture());
    let n = outline.len() as u32;
    let (colour, uv) = fill.colour_uv(centre, bounds);
    mesh.vertices.push(vertex(centre, uv, colour));
    // Inner ring pulled in by half the feather, outer ring pushed out.
    for point in outline {
        let out = (*point - centre).normalized() * (feather * 0.5);
        let inner = *point - out;
        let (colour, uv) = fill.colour_uv(inner, bounds);
        mesh.vertices.push(vertex(inner, uv, colour));
    }
    for point in outline {
        let out = (*point - centre).normalized() * (feather * 0.5);
        let outer = *point + out;
        let (colour, uv) = fill.colour_uv(outer, bounds);
        mesh.vertices
            .push(vertex(outer, uv, with_alpha(colour, 0.0)));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.indices.extend([0, 1 + i, 1 + j]);
        mesh.indices
            .extend([1 + i, 1 + n + i, 1 + n + j, 1 + i, 1 + n + j, 1 + j]);
    }
    painter.add(ui::Shape::mesh(mesh));
}

/// A soft shadow: the outline filled at `colour`, fading to nothing over
/// `blur` points beyond it.
pub fn soft_shadow(
    painter: &ui::Painter,
    outline: &[Pos2],
    offset: Vec2,
    blur: f32,
    colour: Color32,
) {
    if outline.len() < 3 {
        return;
    }
    let centre = outline.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / outline.len() as f32;
    let centre = centre.to_pos2() + offset;
    let mut mesh = ui::Mesh::default();
    let n = outline.len() as u32;
    mesh.vertices.push(vertex(centre, Pos2::ZERO, colour));
    for point in outline {
        let p = *point + offset;
        let dir = (p - centre).normalized();
        mesh.vertices
            .push(vertex(p - dir * blur * 0.5, Pos2::ZERO, colour));
    }
    for point in outline {
        let p = *point + offset;
        let dir = (p - centre).normalized();
        mesh.vertices
            .push(vertex(p + dir * blur, Pos2::ZERO, with_alpha(colour, 0.0)));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.indices.extend([0, 1 + i, 1 + j]);
        mesh.indices
            .extend([1 + i, 1 + n + i, 1 + n + j, 1 + i, 1 + n + j, 1 + j]);
    }
    painter.add(ui::Shape::mesh(mesh));
}

/// A closed outline stroked `width` wide.
pub fn stroke_outline(painter: &ui::Painter, outline: &[Pos2], width: f32, colour: Color32) {
    if outline.len() < 2 || width <= 0.0 {
        return;
    }
    let mut points = outline.to_vec();
    points.push(outline[0]);
    painter.add(ui::Shape::line(points, ui::Stroke::new(width, colour)));
}

pub fn rounded(painter: &ui::Painter, rect: Rect, radius: f32, fill: Fill) {
    fill_outline(painter, &rounded_outline(rect, radius), fill, 1.0);
}

/// A centred `cover` rectangle for a texture of `size` over `rect`.
pub fn cover(rect: Rect, size: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    Rect::from_center_size(rect.center(), size * scale)
}

/// A centred `contain` rectangle for an image of `size` inside `rect`.
pub fn contain(rect: Rect, size: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    Rect::from_center_size(rect.center(), size * scale)
}

pub fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0))
}

/// An image quad rotated by `degrees` about the rect's centre.
pub fn image_rotated(
    painter: &ui::Painter,
    texture: ui::TextureId,
    rect: Rect,
    uv: Rect,
    degrees: f32,
    tint: Color32,
) {
    if degrees.abs() < 0.01 {
        painter.image(texture, rect, uv, tint);
        return;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let centre = rect.center();
    let turn = |p: Pos2| {
        let d = p - centre;
        centre + vec2(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
    };
    let mut mesh = ui::Mesh::with_texture(texture);
    let corners = [
        (rect.left_top(), uv.left_top()),
        (rect.right_top(), uv.right_top()),
        (rect.right_bottom(), uv.right_bottom()),
        (rect.left_bottom(), uv.left_bottom()),
    ];
    for (pos, uv) in corners {
        mesh.vertices.push(vertex(turn(pos), uv, tint));
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(ui::Shape::mesh(mesh));
}

/// Text styles used across the menu.
#[derive(Clone, Copy)]
pub enum TextStyle {
    /// Crimson display text with a dark outline and drop: panel and card titles.
    Title,
    /// White display text with a crimson drop: breadcrumbs, toasts, brand.
    Heading,
    /// Plain body text in one colour.
    Plain(Color32),
    /// Display face in one colour, no outline.
    DisplayPlain(Color32),
}

/// Text laid out once and painted at several offsets. A galley carries its
/// colour, so the system face lays out once per colour; the game's bitmap
/// face tints one glyph run.
enum Laid<'a> {
    Galley(Arc<ui::Galley>),
    Bitmap(&'a bitmap_text::Face, &'a bitmap_text::Run),
}

impl Laid<'_> {
    fn paint(&self, painter: &ui::Painter, pos: Pos2, colour: Color32) -> Vec2 {
        match self {
            Self::Galley(galley) => {
                painter.galley(pos, galley.clone(), colour);
                galley.size()
            }
            Self::Bitmap(face, run) => face.paint(painter, pos, run, colour),
        }
    }
}

/// Display text in the game's bitmap face, when it is chosen and maps `text`.
fn bitmap_run(
    ctx: &ui::Context,
    text: &str,
    size: f32,
    style: TextStyle,
) -> Option<(Arc<bitmap_text::Face>, bitmap_text::Run)> {
    match style {
        TextStyle::Plain(_) => None,
        _ => bitmap_text::display_run(ctx, text, size),
    }
}

/// Lay out and paint `text` with its top-left at `pos`; returns its size.
pub fn text(painter: &ui::Painter, pos: Pos2, text: &str, size: f32, style: TextStyle) -> Vec2 {
    let font = match style {
        TextStyle::Plain(_) => body(size),
        _ => display(size),
    };
    let bitmap = bitmap_run(painter.ctx(), text, size, style);
    let bitmap = bitmap.as_ref().map(|(face, run)| (&**face, run));
    let lay = |c: Color32| match bitmap {
        Some((face, run)) => Laid::Bitmap(face, run),
        None => Laid::Galley(painter.layout_no_wrap(text.to_owned(), font.clone(), c)),
    };
    match style {
        TextStyle::Title => {
            let outline = lay(INK);
            let drop = (size * 0.06).max(1.0);
            outline.paint(painter, pos + vec2(0.0, drop * 2.0), INK);
            let stroke = (size * 0.035).clamp(1.0, 2.0);
            for (dx, dy) in [
                (-1.0, 0.0),
                (1.0, 0.0),
                (0.0, -1.0),
                (0.0, 1.0),
                (-0.7, -0.7),
                (0.7, 0.7),
                (-0.7, 0.7),
                (0.7, -0.7),
            ] {
                outline.paint(painter, pos + vec2(dx, dy) * stroke, INK);
            }
            lay(CRIMSON).paint(painter, pos, CRIMSON)
        }
        TextStyle::Heading => {
            lay(CRIMSON_DEEP).paint(painter, pos + vec2(0.0, size * 0.1), CRIMSON_DEEP);
            let glow = Color32::from_rgba_unmultiplied(0, 0, 0, 70);
            lay(glow).paint(painter, pos + vec2(0.0, size * 0.05), glow);
            lay(WHITE).paint(painter, pos, WHITE)
        }
        TextStyle::Plain(c) | TextStyle::DisplayPlain(c) => lay(c).paint(painter, pos, c),
    }
}

/// Size of `text` in the font `style` would use.
pub fn measure(ctx: &ui::Context, text: &str, size: f32, style: TextStyle) -> Vec2 {
    if let Some((_, run)) = bitmap_run(ctx, text, size, style) {
        return run.size();
    }
    let font = match style {
        TextStyle::Plain(_) => body(size),
        _ => display(size),
    };
    ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, INK).size())
}

/// Paint `text` aligned inside `rect` by `align` (0 = start, 0.5 = centre, 1 = end).
pub fn text_in(
    painter: &ui::Painter,
    rect: Rect,
    align: Vec2,
    text_value: &str,
    size: f32,
    style: TextStyle,
) -> Rect {
    let measured = measure(painter.ctx(), text_value, size, style);
    let pos = pos2(
        rect.left() + (rect.width() - measured.x) * align.x,
        rect.top() + (rect.height() - measured.y) * align.y,
    );
    text(painter, pos, text_value, size, style);
    Rect::from_min_size(pos, measured)
}

/// Wrapped body text inside `width`; returns the height used.
pub fn paragraph(
    painter: &ui::Painter,
    pos: Pos2,
    width: f32,
    text_value: &str,
    size: f32,
    colour: Color32,
) -> f32 {
    let galley = painter.layout(text_value.to_owned(), body(size), colour, width);
    let height = galley.size().y;
    painter.galley(pos, galley, colour);
    height
}

/// The largest size ≤ `size` at which `text` fits in `width` (titles shrink
/// to stay on one line).
pub fn fit_size(ctx: &ui::Context, text: &str, size: f32, width: f32, style: TextStyle) -> f32 {
    let mut size = size;
    while size > 8.0 && measure(ctx, text, size, style).x > width {
        size -= 1.0;
    }
    size
}

/// Overshooting ease (CSS `cubic-bezier(.34,1.56,.64,1)`), approximated.
pub fn ease_pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158 * 0.9;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Fast-out ease (CSS `cubic-bezier(.22,1,.36,1)`), approximated.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// `rect` scaled by `scale` about its centre.
pub fn scaled(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}
