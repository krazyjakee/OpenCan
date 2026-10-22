//! The game's Medium white bitmap font as the menu's display face.
//!
//! When chosen (Settings → Display → Menu titles), titles and buttons use
//! `data\fnt\medwht1.fnt` from the player's `Gfx.dir` instead of a system
//! face. Glyphs are packed into one nearest-sampled texture and drawn at a
//! whole number of screen pixels per font pixel; styles tint the white
//! glyphs. Text the font cannot map keeps the system face.

use std::sync::Arc;

use w2_formats::{archive::Directory, palette_registry::PaletteRegistry};
use w2_ui as ui;
use w2_ui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

use crate::desktop::match_ui::{BitmapFont, FontGlyph};
use crate::menu_art::recipes::Rgba;

pub const FONT_ENTRY: &str = r"data\fnt\medwht1.fnt";
/// Scale is matched by capital height: the Medium face's capitals are 15
/// pixels, Lilita One's about 0.7 em.
const CAP_PIXELS: f32 = 15.0;
const CAP_EM: f32 = 0.7;
const COLUMNS: usize = 16;
const MAX_ATLAS_SIDE: usize = 4096;

/// The decoded font and its glyph atlas, built off the UI thread.
pub struct FaceSource {
    font: Arc<BitmapFont>,
    atlas: Rgba,
    uvs: Vec<Rect>,
}

impl FaceSource {
    pub fn decode(directory: &Directory<'_>) -> Option<Self> {
        let entry = directory.get(FONT_ENTRY)?;
        let mut palette = PaletteRegistry::new(1, 255).ok()?;
        let font = BitmapFont::decode_source(entry.data, &mut palette).ok()?;
        let (atlas, uvs) = atlas(&font)?;
        Some(Self { font, atlas, uvs })
    }

    pub fn upload(self, ctx: &ui::Context) -> Face {
        let handle = ctx.load_texture(
            "menu-title-font",
            ui::ColorImage::from_rgba_unmultiplied(
                [self.atlas.width, self.atlas.height],
                &self.atlas.pixels,
            ),
            ui::TextureOptions::NEAREST,
        );
        Face {
            font: self.font,
            texture: handle.id(),
            _handle: Arc::new(handle),
            uvs: self.uvs,
        }
    }
}

/// Every glyph in a 16-column grid with a transparent pixel around each, in
/// the font's own colours (white with dark anti-aliasing).
fn atlas(font: &BitmapFont) -> Option<(Rgba, Vec<Rect>)> {
    let size = |glyph: &FontGlyph| {
        let [left, top, right, bottom] = glyph.bounds;
        (
            usize::from(right.saturating_sub(left)),
            usize::from(bottom.saturating_sub(top)),
        )
    };
    let glyphs = font.glyphs();
    let cell_w = glyphs.iter().map(|g| size(g).0).max()? + 2;
    let cell_h = glyphs.iter().map(|g| size(g).1).max()? + 2;
    let (width, height) = (COLUMNS * cell_w, glyphs.len().div_ceil(COLUMNS) * cell_h);
    if width > MAX_ATLAS_SIDE || height > MAX_ATLAS_SIDE {
        return None;
    }
    let mut pixels = vec![0; width * height * 4];
    let mut uvs = Vec::with_capacity(glyphs.len());
    for (index, glyph) in glyphs.iter().enumerate() {
        let (w, h) = size(glyph);
        if glyph.indices.len() != w * h {
            return None;
        }
        let (x0, y0) = ((index % COLUMNS) * cell_w + 1, (index / COLUMNS) * cell_h + 1);
        for (at, &source) in glyph.indices.iter().enumerate() {
            if source == 0 {
                continue;
            }
            let rgb = font.colours().get(usize::from(source) - 1)?;
            let to = ((y0 + at / w) * width + x0 + at % w) * 4;
            pixels[to..to + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        uvs.push(Rect::from_min_size(
            pos2(x0 as f32 / width as f32, y0 as f32 / height as f32),
            vec2(w as f32 / width as f32, h as f32 / height as f32),
        ));
    }
    Some((Rgba::new(width, height, pixels)?, uvs))
}

/// The uploaded face.
pub struct Face {
    font: Arc<BitmapFont>,
    texture: ui::TextureId,
    _handle: Arc<ui::TextureHandle>,
    uvs: Vec<Rect>,
}

/// Laid-out text: glyph cells in font pixels and the points per font pixel.
#[derive(Debug)]
pub struct Run {
    glyphs: Vec<(usize, Rect)>,
    cells: Vec2,
    scale: f32,
}

impl Run {
    /// Size in points; drawing covers exactly this box.
    pub fn size(&self) -> Vec2 {
        self.cells * self.scale
    }
}

impl Face {
    pub fn layout(&self, text: &str, size: f32, pixels_per_point: f32) -> Option<Run> {
        layout(&self.font, text, size, pixels_per_point)
    }

    /// Paint `run` with its top-left at `pos`, tinted; returns its size.
    pub fn paint(&self, painter: &ui::Painter, pos: Pos2, run: &Run, tint: Color32) -> Vec2 {
        let ppp = valid_ppp(painter.ctx().pixels_per_point());
        // Whole screen pixels keep the nearest-sampled glyphs crisp.
        let origin = pos2((pos.x * ppp).round() / ppp, (pos.y * ppp).round() / ppp);
        let mut mesh = ui::Mesh::with_texture(self.texture);
        for (index, cell) in &run.glyphs {
            if let Some(uv) = self.uvs.get(*index) {
                let rect = Rect::from_min_size(
                    origin + cell.min.to_vec2() * run.scale,
                    cell.size() * run.scale,
                );
                mesh.add_rect_with_uv(rect, *uv, tint);
            }
        }
        painter.add(ui::Shape::mesh(mesh));
        run.size()
    }
}

/// Lay out `text` for a display face of `size` points; `None` when a byte
/// has no glyph. The font's code page is unknown, so only ASCII is mapped.
fn layout(font: &BitmapFont, text: &str, size: f32, pixels_per_point: f32) -> Option<Run> {
    if !text
        .bytes()
        .all(|byte| byte.is_ascii() && font.height_for_byte(byte) != 0)
    {
        return None;
    }
    let laid = font.layout(text.as_bytes(), [0, 0]).ok()?;
    if laid.height <= 0 || laid.width < 0 {
        return None;
    }
    let ppp = valid_ppp(pixels_per_point);
    let pixels = (size * ppp * CAP_EM / CAP_PIXELS).round().max(1.0);
    Some(Run {
        glyphs: laid
            .glyphs
            .iter()
            .map(|glyph| {
                let min = pos2(glyph.x as f32, glyph.y as f32);
                let size = vec2(glyph.width as f32, glyph.height as f32);
                (glyph.index, Rect::from_min_size(min, size))
            })
            .collect(),
        cells: vec2(laid.width as f32, laid.height as f32),
        scale: pixels / ppp,
    })
}

fn valid_ppp(ppp: f32) -> f32 {
    if ppp.is_finite() && ppp > 0.0 { ppp } else { 1.0 }
}

fn key() -> ui::Id {
    ui::Id::new("menu-bitmap-title-face")
}

/// Make `face` the display face for this frame on (`None`: system face).
pub fn publish(ctx: &ui::Context, face: Option<Arc<Face>>) {
    ctx.data_mut(|data| data.insert_temp(key(), face));
}

/// The published face, if any.
pub fn active(ctx: &ui::Context) -> Option<Arc<Face>> {
    ctx.data(|data| data.get_temp::<Option<Arc<Face>>>(key()))
        .flatten()
}

/// Lay out display text in the published face, when there is one.
pub fn display_run(ctx: &ui::Context, text: &str, size: f32) -> Option<(Arc<Face>, Run)> {
    let face = active(ctx)?;
    let run = face.layout(text, size, ctx.pixels_per_point())?;
    Some((face, run))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 'A' is 3x4 from row 2, 'B' 2x5 from row 1, in a 6-pixel cell.
    fn font() -> BitmapFont {
        let mut map = [0; 256];
        map[usize::from(b'A')] = 1;
        map[usize::from(b'B')] = 2;
        let glyphs = vec![
            FontGlyph {
                bounds: [0, 2, 3, 6],
                indices: vec![1; 12],
            },
            FontGlyph {
                bounds: [0, 1, 2, 6],
                indices: vec![1; 10],
            },
        ];
        BitmapFont::prepared(6, map, vec![[255; 3]], glyphs, [0; 32])
    }

    #[test]
    fn measured_box_holds_every_glyph_at_whole_pixels() {
        let font = font();
        for ppp in [1.0, 1.25, 2.0] {
            for size in [12.0, 20.0, 41.0] {
                let run = layout(&font, "AB A", size, ppp).unwrap();
                // Advances are width + 1; the space is height / 5 + 1.
                assert_eq!(run.cells, vec2(4.0 + 3.0 + 2.0 + 4.0, 6.0));
                let pixels = run.scale * ppp;
                assert!((pixels - pixels.round()).abs() < 1e-4 && pixels >= 1.0);
                let bounds = Rect::from_min_size(Pos2::ZERO, run.size());
                for (_, cell) in &run.glyphs {
                    let drawn = Rect::from_min_size(
                        cell.min * run.scale,
                        cell.size() * run.scale,
                    );
                    assert!(bounds.contains_rect(drawn), "{drawn:?} outside {bounds:?}");
                }
            }
        }
        assert!(layout(&font, "A\u{e9}", 20.0, 1.0).is_none());
        assert!(layout(&font, "AC", 20.0, 1.0).is_none());
        let (atlas, uvs) = atlas(&font).unwrap();
        assert_eq!((atlas.width, uvs.len()), (COLUMNS * 5, 2));
    }
}
