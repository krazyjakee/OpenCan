//! Turns the scene into batched, pixel-snapped textured quads, back to front
//! as `diorama.js` draws them.

use super::scene::{Scene, Worm, js_round};
use super::{GfxTextures, Tex, ThemeTextures};
use crate::menu_art::sprites::{GfxArt, Sheet, ThemeArt};
use w2_ui as ui;
use w2_ui::{Color32, Mesh, Pos2, Rect, TextureId, pos2, vec2};

/// Fallback radial gradient, centre to corners.
const GRADIENT_INNER: Color32 = Color32::from_rgb(0x3a, 0x2a, 0x5a);
const GRADIENT_OUTER: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x1a);

/// Quads in logical pixels, mapped to points by an integer `scale`. Quads
/// that share a texture back to back share a mesh.
pub(super) struct Batch {
    origin: Pos2,
    scale: f32,
    /// Physical pixels per logical pixel; drifting layers snap to this grid.
    grid: f64,
    meshes: Vec<Mesh>,
}

impl Batch {
    pub(super) fn new(origin: Pos2, scale: f32) -> Self {
        Self {
            origin,
            scale,
            grid: 1.0,
            meshes: Vec::new(),
        }
    }

    /// Let drifting layers move by whole physical pixels rather than whole
    /// logical ones, so they glide while each texel stays crisp.
    pub(super) fn on_physical_grid(mut self, pixels_per_point: f32) -> Self {
        let grid = f64::from(self.scale * pixels_per_point);
        if grid.is_finite() && grid >= 1.0 {
            self.grid = grid;
        }
        self
    }

    /// Round a drifting position to the physical pixel grid.
    pub(super) fn glide(&self, value: f64) -> f64 {
        js_round(value * self.grid) / self.grid
    }

    pub(super) fn quad(
        &mut self,
        texture: TextureId,
        at: (f64, f64),
        size: (f64, f64),
        uv: Rect,
        color: Color32,
    ) {
        let min = self.origin + vec2(at.0 as f32, at.1 as f32) * self.scale;
        let rect = Rect::from_min_size(min, vec2(size.0 as f32, size.1 as f32) * self.scale);
        if self
            .meshes
            .last()
            .is_none_or(|mesh| mesh.texture_id != texture)
        {
            self.meshes.push(Mesh::with_texture(texture));
        }
        if let Some(mesh) = self.meshes.last_mut() {
            mesh.add_rect_with_uv(rect, uv, color);
        }
    }

    /// Cell `frame` of `sheet` with its top-left at whole pixel `at`.
    pub(super) fn cell(
        &mut self,
        sheet: &Sheet,
        tex: &Tex,
        frame: usize,
        at: (f64, f64),
        flip: bool,
        color: Color32,
    ) {
        let (cx, cy) = sheet.cell_origin(frame);
        let (cw, ch) = (f64::from(sheet.cell.0), f64::from(sheet.cell.1));
        let (aw, ah) = tex.size;
        let (u0, v0) = (cx as f32 / aw, cy as f32 / ah);
        let (u1, v1) = (
            (cx + sheet.cell.0) as f32 / aw,
            (cy + sheet.cell.1) as f32 / ah,
        );
        let uv = if flip {
            Rect::from_min_max(pos2(u1, v0), pos2(u0, v1))
        } else {
            Rect::from_min_max(pos2(u0, v0), pos2(u1, v1))
        };
        self.quad(tex.handle.id(), at, (cw, ch), uv, color);
    }

    /// `drawFrame`: cell `frame` with its anchor at (`x`, `y`), optionally
    /// mirrored about the anchor.
    pub(super) fn sprite(
        &mut self,
        sheet: &Sheet,
        tex: &Tex,
        frame: usize,
        (x, y): (f64, f64),
        flip: bool,
        color: Color32,
    ) {
        let (ax, ay) = (f64::from(sheet.anchor.0), f64::from(sheet.anchor.1));
        let left = if flip {
            js_round(x) + ax - f64::from(sheet.cell.0)
        } else {
            js_round(x) - ax
        };
        self.cell(sheet, tex, frame, (left, js_round(y) - ay), flip, color);
    }

    /// A drifting sprite (cloud, debris): anchored like `sprite`, unmirrored,
    /// but placed on the physical grid.
    pub(super) fn gliding_sprite(
        &mut self,
        sheet: &Sheet,
        tex: &Tex,
        frame: usize,
        (x, y): (f64, f64),
        color: Color32,
    ) {
        let (ax, ay) = (f64::from(sheet.anchor.0), f64::from(sheet.anchor.1));
        let at = (self.glide(x - ax), self.glide(y - ay));
        self.cell(sheet, tex, frame, at, false, color);
    }

    #[cfg(test)]
    pub(super) fn into_meshes(self) -> Vec<Mesh> {
        self.meshes
    }

    pub(super) fn finish(self, painter: &ui::Painter) {
        for mesh in self.meshes {
            painter.add(mesh);
        }
    }
}

/// Everything one frame draws from.
pub(super) struct Frame<'a> {
    pub scene: &'a Scene,
    pub gfx: &'a GfxArt,
    pub gfx_tex: &'a GfxTextures,
    pub theme: &'a ThemeArt,
    pub theme_tex: &'a ThemeTextures,
    pub island: &'a Tex,
    /// Eased parallax, -1..1.
    pub look: (f64, f64),
}

pub(super) fn draw(batch: &mut Batch, frame: &Frame<'_>) {
    let scene = frame.scene;
    let (w, h) = (scene.w as f64, scene.h as f64);
    let (look_x, look_y) = frame.look;
    let ticks = scene.ticks;
    let full = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    // Sky: the theme's gradient strip, stretched over the view.
    match &frame.theme_tex.sky {
        Some(sky) => batch.quad(sky.handle.id(), (0.0, 0.0), (w, h), full, Color32::WHITE),
        None => batch.quad(
            TextureId::default(),
            (0.0, 0.0),
            (w, h),
            full,
            GRADIENT_OUTER,
        ),
    }
    // Drifting clouds, far back.
    if let (Some(cloud), Some(tex)) = (
        frame.gfx.fx.get("cloud-large"),
        frame.gfx_tex.fx.get("cloud-large"),
    ) {
        for i in 0..4_i64 {
            let fi = i as f64;
            let span = w + 300.0;
            let x = ((fi * span) / 4.0 + ticks as f64 * (0.08 + fi * 0.03) - look_x * 3.0) % span
                - 150.0;
            let f = cloud.frame_at(ticks / 4 + i * 5, true);
            let y = h * (0.12 + 0.07 * (i % 3) as f64);
            batch.gliding_sprite(cloud, tex, f, (x, y), Color32::WHITE);
        }
    }
    // Distant background scenery, repeated, slow parallax.
    if let (Some(back), Some(tex)) = (&frame.theme.back, &frame.theme_tex.back) {
        let (bw, bh) = (f64::from(back.cell.0), f64::from(back.cell.1));
        let by = batch.glide(scene.water_y - bh + 18.0 - look_y * 2.0);
        let mut x = -((look_x * 3.0) % bw) - bw;
        while x < w {
            batch.cell(back, tex, 0, (batch.glide(x), by), false, Color32::WHITE);
            x += bw;
        }
    }
    waves(batch, frame, 0, 2);
    // Island, mid parallax.
    let (ox, oy) = island_offset(frame.look);
    let island_size = (scene.land.width as f64, scene.land.height as f64);
    batch.quad(
        frame.island.handle.id(),
        (scene.land_x + ox, oy),
        island_size,
        full,
        Color32::WHITE,
    );
    for worm in &scene.worms {
        draw_worm(batch, frame, worm, ox, oy);
    }
    for effect in &scene.effects {
        let t = ticks - effect.start;
        if let (true, Some(sheet), Some(tex)) = (
            t >= 0,
            frame.gfx.fx.get(effect.kind),
            frame.gfx_tex.fx.get(effect.kind),
        ) {
            let f = (t / 2) as usize % sheet.frame_count().max(1);
            batch.sprite(
                sheet,
                tex,
                f,
                (effect.x + ox, effect.y + oy),
                false,
                Color32::WHITE,
            );
        }
    }
    // Debris (leaves, snow, sparks) over everything but the front waves.
    if let (Some(sheet), Some(tex)) = (&frame.theme.debris, &frame.theme_tex.debris) {
        let count = sheet.frame_count().max(1);
        for d in &scene.debris {
            let alpha = ((0.5 + d.depth * 0.5) * 255.0).round() as u8;
            let f = (d.frame as usize + (ticks / 2) as usize) % count;
            let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
            batch.gliding_sprite(sheet, tex, f, (d.x - look_x * 8.0 * d.depth, d.y), tint);
        }
    }
    waves(batch, frame, 2, 5);
}

/// The island layer's whole-pixel parallax offset.
pub(super) fn island_offset(look: (f64, f64)) -> (f64, f64) {
    (js_round(-look.0 * 6.0), js_round(-look.1 * 4.0))
}

fn draw_worm(batch: &mut Batch, frame: &Frame<'_>, worm: &Worm, ox: f64, oy: f64) {
    let anims = &frame.gfx.anims;
    let pose = worm.draw_animation();
    let name = if anims.contains_key(pose) {
        pose
    } else if anims.contains_key(worm.anim) {
        worm.anim
    } else {
        "idle-breathe"
    };
    let (Some(sheet), Some(tex)) = (anims.get(name), frame.gfx_tex.anims.get(name)) else {
        return;
    };
    let age = frame.scene.ticks - worm.start;
    let looped = !matches!(worm.anim, "jump" | "land");
    let f = sheet.frame_at(
        if worm.anim == "walk" {
            age
        } else {
            age.div_euclid(2)
        },
        looped,
    );
    let feet = match sheet.frames.get(f) {
        Some(box_) if box_.h > 0 => i64::from(box_.y + box_.h),
        _ => i64::from(sheet.cell.1),
    } - i64::from(sheet.anchor.1);
    let y = worm.y - feet as f64 + 1.0;
    batch.sprite(
        sheet,
        tex,
        f,
        (worm.x + ox, y + oy),
        worm.flip,
        Color32::WHITE,
    );
}

/// Wave rows `from..to`: staggered rows of the wave strip over a flat fill.
/// Rows 0–1 go behind the island and 2–4 in front.
fn waves(batch: &mut Batch, frame: &Frame<'_>, from: i64, to: i64) {
    let (Some(sheet), Some(tex)) = (&frame.theme.waves, &frame.theme_tex.waves) else {
        return;
    };
    let scene = frame.scene;
    let (w, h) = (scene.w as f64, scene.h as f64);
    let (look_x, look_y) = frame.look;
    let ticks = scene.ticks as f64;
    let (ww, wh) = (f64::from(sheet.cell.0), f64::from(sheet.cell.1));
    for row in from..to {
        let r = row as f64;
        let y = scene.water_y - 14.0 + r * 9.0 - look_y * (1.0 + r);
        let shift = (ticks * (0.3 + r * 0.12) + r * 70.0 - look_x * (2.0 + r * 2.0)) % ww;
        let f = ((scene.ticks / 3 + row * 3) as usize) % sheet.frame_count().max(1);
        let mut x = -shift - ww;
        while x < w {
            batch.cell(
                sheet,
                tex,
                f,
                (batch.glide(x), batch.glide(y)),
                false,
                Color32::WHITE,
            );
            x += ww;
        }
        if (row == to - 1 || row == 4)
            && let Some(fill) = &frame.theme_tex.fill
        {
            // A repeating tile, aligned to the view's origin like a canvas pattern.
            let top = batch.glide(y + wh - 4.0);
            let (fw, fh) = (f64::from(fill.size.0), f64::from(fill.size.1));
            let uv = Rect::from_min_max(
                pos2(0.0, (top / fh) as f32),
                pos2((w / fw) as f32, (h / fh) as f32),
            );
            batch.quad(
                fill.handle.id(),
                (0.0, top),
                (w, h - top),
                uv,
                Color32::WHITE,
            );
        }
    }
}

/// The plain backdrop: a radial gradient from the centre to the corners, at
/// `alpha` (for cross-fades).
pub(super) fn fallback(painter: &ui::Painter, rect: Rect, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let outer = GRADIENT_OUTER.gamma_multiply(alpha);
    let inner = GRADIENT_INNER.gamma_multiply(alpha);
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(rect, outer);
    // A fan to an ellipse through the corners: colour is linear in radius.
    let centre = rect.center();
    let radius = rect.size() * (std::f32::consts::SQRT_2 / 2.0);
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(ui::Vertex {
        pos: centre,
        uv: Pos2::ZERO,
        color: inner,
    });
    const SEGMENTS: u32 = 64;
    for i in 0..SEGMENTS {
        let a = i as f32 * std::f32::consts::TAU / SEGMENTS as f32;
        mesh.vertices.push(ui::Vertex {
            pos: centre + vec2(a.cos() * radius.x, a.sin() * radius.y),
            uv: Pos2::ZERO,
            color: outer,
        });
        let next = (i + 1) % SEGMENTS;
        mesh.indices.extend([base, base + 1 + i, base + 1 + next]);
    }
    painter.add(mesh);
}
