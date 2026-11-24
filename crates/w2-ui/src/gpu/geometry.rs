//! Triangle geometry for meshes, rectangles, polygons and polylines.
use super::*;

fn push_draw(geometry: &mut Geometry, image: ImageKey, clip: [u32; 4], start: u32) {
    let end = geometry.vertices.len() as u32;
    if end > start {
        if let Some(last) = geometry.draws.last_mut()
            && last.image == image
            && last.clip == clip
        {
            last.vertices.end = end;
            return;
        }
        geometry.draws.push(Draw {
            image,
            vertices: start..end,
            clip,
        });
    }
}
pub(super) fn append_mesh(mesh: &Mesh, image: ImageKey, clip: [u32; 4], geometry: &mut Geometry) {
    let start = geometry.vertices.len() as u32;
    for triangle in mesh.indices.as_chunks::<3>().0 {
        if let (Some(a), Some(b), Some(c)) = (
            mesh.vertices.get(triangle[0] as usize),
            mesh.vertices.get(triangle[1] as usize),
            mesh.vertices.get(triangle[2] as usize),
        ) {
            geometry.vertices.extend([*a, *b, *c]);
        }
    }
    push_draw(geometry, image, clip, start);
}
pub(super) fn append_rect_with_uv(
    rect: Rect,
    uv: Rect,
    color: Color32,
    image: ImageKey,
    clip: [u32; 4],
    geometry: &mut Geometry,
) {
    let start = geometry.vertices.len() as u32;
    let lt = Vertex {
        pos: rect.left_top(),
        uv: uv.left_top(),
        color,
    };
    let rt = Vertex {
        pos: rect.right_top(),
        uv: uv.right_top(),
        color,
    };
    let rb = Vertex {
        pos: rect.right_bottom(),
        uv: uv.right_bottom(),
        color,
    };
    let lb = Vertex {
        pos: rect.left_bottom(),
        uv: uv.left_bottom(),
        color,
    };
    geometry.vertices.extend([lt, rt, rb, lt, rb, lb]);
    push_draw(geometry, image, clip, start);
}
pub(super) fn append_rect(rect: Rect, fill: Color32, clip: [u32; 4], geometry: &mut Geometry) {
    if !rect.is_positive() || fill.a() == 0 {
        return;
    }
    append_rect_with_uv(
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        fill,
        ImageKey::White,
        clip,
        geometry,
    );
}
pub(super) fn fill_rounded_rect(rect: Rect, radius: CornerRadius, points: &mut Vec<Pos2>) {
    points.clear();
    if radius == CornerRadius::ZERO {
        points.extend_from_slice(&[
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ]);
        return;
    }
    let limit = (rect.width().min(rect.height()) * 0.5).max(0.0);
    points.reserve(28);
    for (corner, radius, first_angle) in [
        (rect.left_top(), radius.nw, std::f32::consts::PI),
        (rect.right_top(), radius.ne, std::f32::consts::PI * 1.5),
        (rect.right_bottom(), radius.se, 0.0),
        (rect.left_bottom(), radius.sw, std::f32::consts::FRAC_PI_2),
    ] {
        let radius = f32::from(radius).min(limit);
        let center = match first_angle {
            a if a == std::f32::consts::PI => corner + vec2(radius, radius),
            a if a == std::f32::consts::PI * 1.5 => corner + vec2(-radius, radius),
            0.0 => corner + vec2(-radius, -radius),
            _ => corner + vec2(radius, -radius),
        };
        if radius == 0.0 {
            points.push(corner);
            continue;
        }
        for step in 0..=6 {
            let angle = first_angle + step as f32 * std::f32::consts::FRAC_PI_2 / 6.0;
            points.push(center + vec2(angle.cos(), angle.sin()) * radius);
        }
    }
}
pub(super) fn append_polygon(
    points: &[Pos2],
    fill: Color32,
    clip: [u32; 4],
    geometry: &mut Geometry,
) {
    if points.len() < 3 || fill.a() == 0 {
        return;
    }
    let start = geometry.vertices.len() as u32;
    let vertex = |pos| Vertex {
        pos,
        uv: Pos2::ZERO,
        color: fill,
    };
    let first = vertex(points[0]);
    geometry.vertices.reserve((points.len() - 2) * 3);
    for pair in points[1..].windows(2) {
        geometry
            .vertices
            .extend([first, vertex(pair[0]), vertex(pair[1])]);
    }
    push_draw(geometry, ImageKey::White, clip, start);
}
pub(super) fn append_polyline(
    points: &[Pos2],
    closed: bool,
    stroke: Stroke,
    clip: [u32; 4],
    geometry: &mut Geometry,
) {
    if stroke.width <= 0.0 || stroke.color.a() == 0 || points.len() < 2 {
        return;
    }
    for index in 0..points.len() - usize::from(!closed) {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        let delta = b - a;
        if delta.length_sq() <= f32::EPSILON {
            continue;
        }
        let normal = vec2(-delta.y, delta.x).normalized() * (stroke.width * 0.5);
        append_polygon(
            &[a + normal, b + normal, b - normal, a - normal],
            stroke.color,
            clip,
            geometry,
        );
    }
}
pub(super) fn scissor(rect: Rect, screen: &ScreenDescriptor) -> Option<[u32; 4]> {
    let ppp = screen.pixels_per_point;
    let [width, height] = screen.size_in_pixels;
    let left = (rect.left() * ppp).floor().clamp(0.0, width as f32) as u32;
    let top = (rect.top() * ppp).floor().clamp(0.0, height as f32) as u32;
    let right = (rect.right() * ppp).ceil().clamp(0.0, width as f32) as u32;
    let bottom = (rect.bottom() * ppp).ceil().clamp(0.0, height as f32) as u32;
    (right > left && bottom > top).then_some([
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    ])
}
pub(super) fn encode_vertices(vertices: &[Vertex], screen: &ScreenDescriptor, bytes: &mut Vec<u8>) {
    let width = screen.size_in_pixels[0] as f32 / screen.pixels_per_point;
    let height = screen.size_in_pixels[1] as f32 / screen.pixels_per_point;
    bytes.clear();
    bytes.reserve(vertices.len() * VERTEX_STRIDE as usize);
    for vertex in vertices {
        for value in [
            vertex.pos.x / width * 2.0 - 1.0,
            1.0 - vertex.pos.y / height * 2.0,
            vertex.uv.x,
            vertex.uv.y,
        ] {
            bytes.extend_from_slice(&value.to_ne_bytes());
        }
        bytes.extend_from_slice(&vertex.color.to_array());
    }
}
