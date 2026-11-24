//! Byte layout recovered from 42b4a0, borrowing the existing prepared font.
//! No Unicode/codepage, font role, alignment or native text-cache policy is
//! inferred here. The actual worm-label owner supplies raw name/health bytes.
use std::sync::{Arc, Mutex};
use w2_ui::{self as ui, Color32, Painter, Pos2, Rect, TextureHandle};

const MAX_TEXT_BYTES: usize = 512;
const MAX_TEXTURE_SIDE: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FontGlyph {
    pub(crate) bounds: [u16; 4],
    pub(crate) indices: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BitmapFont {
    height: i16,
    map: [u8; 256],
    colours: Vec<[u8; 3]>,
    glyphs: Vec<FontGlyph>,
    digest: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlyphPlacement {
    pub(crate) index: usize,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TextRun {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) glyphs: Vec<GlyphPlacement>,
}

///Caller-supplied cache bounds and palette roles from45b8d0. These are
///presentation inputs; a host contrast fallback does not prove original ink.
#[derive(Clone, Copy)]
pub(crate) struct TextCacheStyle {
    pub(crate) limits: [i32; 2],
    pub(crate) background: Option<Color32>,
    pub(crate) border: Option<Color32>,
}

/// Current selector palette plus a few retained alternatives. Fade frames
/// recolour an existing allocation instead of creating a texture per glyph.
struct FontTextures {
    digest: [u8; 32],
    colours: Vec<[u8; 3]>,
    images: Vec<Option<TextureHandle>>,
    /// Allocations from an earlier palette, recoloured only when next drawn.
    recycled: Vec<Option<TextureHandle>>,
    /// Last frame whose shapes reference `images`; queued replacements are
    /// applied before rendering, so a painted variant is never recoloured.
    painted: u64,
    spare: Vec<FontVariant>,
}
struct FontVariant {
    colours: Vec<[u8; 3]>,
    images: Vec<Option<TextureHandle>>,
    recycled: Vec<Option<TextureHandle>>,
    painted: u64,
}
/// Covers the source and one faded palette of the same selector per frame.
const MAX_FONT_VARIANTS: usize = 4;

impl FontTextures {
    fn new(digest: [u8; 32], colours: &[[u8; 3]], glyphs: usize, frame: u64) -> Self {
        Self {
            digest,
            colours: colours.to_vec(),
            images: vec![None; glyphs],
            recycled: vec![None; glyphs],
            painted: frame,
            spare: Vec::new(),
        }
    }
    fn swap_spare(&mut self, index: usize) {
        let spare = &mut self.spare[index];
        std::mem::swap(&mut self.colours, &mut spare.colours);
        std::mem::swap(&mut self.images, &mut spare.images);
        std::mem::swap(&mut self.recycled, &mut spare.recycled);
        std::mem::swap(&mut self.painted, &mut spare.painted);
    }
    /// Make `colours` current without disturbing textures painted in `frame`.
    fn select(&mut self, colours: &[[u8; 3]], frame: u64) {
        if self.colours == colours {
            return;
        }
        if let Some(index) = self.spare.iter().position(|v| v.colours == colours) {
            self.swap_spare(index);
            return;
        }
        if self.painted == frame {
            let reusable = self
                .spare
                .iter()
                .enumerate()
                .filter(|(_, variant)| variant.painted != frame)
                .min_by_key(|(_, variant)| variant.painted)
                .map(|(index, _)| index);
            match reusable {
                Some(index) => self.swap_spare(index),
                None => {
                    // Every retained allocation is drawn this frame. Release the
                    // least recent one; freeing is deferred until after render.
                    if self.spare.len() + 1 >= MAX_FONT_VARIANTS
                        && let Some(oldest) = self
                            .spare
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, variant)| variant.painted)
                            .map(|(index, _)| index)
                    {
                        self.spare.remove(oldest);
                    }
                    let glyphs = self.images.len();
                    self.spare.push(FontVariant {
                        colours: Vec::new(),
                        images: vec![None; glyphs],
                        recycled: vec![None; glyphs],
                        painted: 0,
                    });
                    let last = self.spare.len() - 1;
                    self.swap_spare(last);
                }
            }
        }
        for (image, recycled) in self.images.iter_mut().zip(&mut self.recycled) {
            if let Some(texture) = image.take() {
                *recycled = Some(texture);
            }
        }
        self.colours = colours.to_vec();
    }
}

impl BitmapFont {
    /// Called only by the existing bounded font reader, after complete source
    /// validation and palette registration. No archive/asset read occurs here.
    pub(crate) fn prepared(
        height: i16,
        map: [u8; 256],
        colours: Vec<[u8; 3]>,
        glyphs: Vec<FontGlyph>,
        digest: [u8; 32],
    ) -> Self {
        Self {
            height,
            map,
            colours,
            glyphs,
            digest,
        }
    }

    ///The prepared source palette remains immutable. The world-label owner
    ///may transform these exact entries without inventing another ink index.
    pub(crate) fn colours(&self) -> &[[u8; 3]] {
        &self.colours
    }

    /// The decoded glyphs, for the menu's own packed texture.
    pub(crate) fn glyphs(&self) -> &[FontGlyph] {
        &self.glyphs
    }

    ///42b480 returns the signed header for space or any mapped raw byte;
    ///an unmapped nonspace byte returns zero without consulting glyph bounds.
    pub(crate) fn height_for_byte(&self, byte: u8) -> i32 {
        if byte == b' ' || self.map[usize::from(byte)] != 0 {
            i32::from(self.height)
        } else {
            0
        }
    }

    /// Exact destination,x,y,text,width-out,height-out traversal. Zero ends
    /// text; a zero map byte has no glyph, and nonzero map bytes are one-based.
    /// No UTF-8 encoding of a displayed replacement character is substituted.
    pub(crate) fn layout(&self, text: &[u8], origin: [i32; 2]) -> Result<TextRun, &'static str> {
        let length = text
            .iter()
            .take(MAX_TEXT_BYTES + 1)
            .position(|&b| b == 0)
            .unwrap_or(text.len());
        if length > MAX_TEXT_BYTES {
            return Err("Font text exceeds its bounded byte length.");
        }
        let mut run = TextRun {
            width: 0,
            height: i32::from(self.height),
            glyphs: Vec::new(),
        };
        for &byte in &text[..length] {
            let mapped = self.map[usize::from(byte)];
            if mapped == 0 {
                // IDIV is signed/truncating, including a negative header word.
                run.width = run.width.wrapping_add(i32::from(self.height) / 5 + 1);
                continue;
            }
            let index = usize::from(mapped - 1);
            let glyph = self
                .glyphs
                .get(index)
                .ok_or("Font character map refers beyond its glyph table.")?;
            let [left, top, right, bottom] = glyph.bounds;
            let width = i32::from(right) - i32::from(left);
            let height = i32::from(bottom) - i32::from(top);
            if width > 0 && height > 0 {
                run.glyphs.push(GlyphPlacement {
                    index,
                    x: origin[0].wrapping_add(run.width),
                    y: origin[1].wrapping_add(i32::from(top)),
                    width,
                    height,
                });
            }
            run.width = run.width.wrapping_add(width.wrapping_add(1));
        }
        Ok(run)
    }

    fn drawable(&self, text: &[u8]) -> Result<TextRun, &'static str> {
        let run = self.layout(text, [0, 0])?;
        if run.glyphs.is_empty() {
            return Err("No drawable glyph is mapped for this label.");
        }
        if run.glyphs.iter().any(|glyph| {
            glyph.width as usize > MAX_TEXTURE_SIDE || glyph.height as usize > MAX_TEXTURE_SIDE
        }) {
            return Err("Original glyph exceeds the presentation texture bound.");
        }
        Ok(run)
    }

    ///Admit every source glyph against the current device before publishing
    ///a cache background or either line of a label. This is a host capability
    ///bound only; it cannot scale, crop or replace original glyph pixels.
    fn drawable_on(&self, painter: &Painter, text: &[u8]) -> Result<TextRun, &'static str> {
        let run = self.drawable(text)?;
        let maximum = painter.ctx().input(|input| input.max_texture_side);
        if run
            .glyphs
            .iter()
            .any(|glyph| glyph.width as usize > maximum || glyph.height as usize > maximum)
        {
            return Err("The graphics device cannot display the original font glyph extent.");
        }
        Ok(run)
    }

    ///The identical cache crop and source indices, with caller-proved colours.
    ///Count validation precedes every background, border and glyph submission.
    pub(crate) fn paint_cached_with_colours(
        &self,
        painter: &Painter,
        selector: u8,
        text: &[u8],
        center: Pos2,
        scale: f32,
        (style, colours): (TextCacheStyle, &[[u8; 3]]),
    ) -> Result<Rect, &'static str> {
        if colours.len() != self.colours.len() {
            return Err("Font presentation colours must match the prepared source palette length.");
        }
        if !scale.is_finite()
            || scale <= 0.0
            || style
                .limits
                .iter()
                .any(|&n| !(1..=MAX_TEXTURE_SIDE as i32).contains(&n))
        {
            return Err("The source text-cache presentation bounds are invalid.");
        }
        if !matches!(selector, 7..=27) {
            return Err("Unproved original font selector.");
        }
        let run = self.drawable_on(painter, text)?;
        self.validate_run_colours(&run, colours)?;
        let framed = style.border.is_some();
        let full_width = run
            .width
            .wrapping_add(if framed { 8 } else { 0 })
            .wrapping_add(1);
        let full_height = run.height.wrapping_add(1);
        let width = full_width.min(style.limits[0]);
        let height = full_height.min(style.limits[1]);
        if width <= 0 || height <= 0 {
            return Err("The source text-cache crop is empty.");
        }
        let size = ui::vec2(width as f32, height as f32) * scale;
        //Saved40cf50 entry truncates the signed crop halves BEFORE scaling.
        //An odd5x13 cache starts at center+[-2,-6], never[-2.5,-6.5].
        let [x, y] = super::compositor::bitmap_crop_offset([0, 0, width, height]);
        let rect = Rect::from_min_size(center + ui::vec2(x as f32, y as f32) * scale, size);
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
        //45b8d0 first resets its cache image to index 0 through slot 16
        //(43e890), so zero outer corner pixels remain transparent. Do not fill a rounded
        //modern rectangle behind them or use a glyph's palette as a box colour.
        let mut cache_pixels = ui::Mesh::default();
        if let Some(background) = style.background {
            let mut add_rect = |x: i32, y: i32, w: i32, h: i32| {
                if w > 0 && h > 0 {
                    cache_pixels.add_colored_rect(
                        Rect::from_min_size(
                            rect.min + ui::vec2(x as f32, y as f32) * scale,
                            ui::vec2(w as f32, h as f32) * scale,
                        ),
                        background,
                    );
                }
            };
            if !framed {
                add_rect(0, 0, width, height);
            } else {
                let cap_end = width.min(full_width - 1);
                add_rect(1, 0, cap_end - 1, 1);
                let mid_end = height.min(full_height - 1);
                add_rect(0, 1, width, mid_end - 1);
                if full_height > 1 && height == full_height {
                    add_rect(1, full_height - 1, cap_end - 1, 1);
                }
            }
        }
        if let Some(border) = style.border {
            let mut add_rect = |x: i32, y: i32, w: i32, h: i32| {
                if w > 0 && h > 0 {
                    cache_pixels.add_colored_rect(
                        Rect::from_min_size(
                            rect.min + ui::vec2(x as f32, y as f32) * scale,
                            ui::vec2(w as f32, h as f32) * scale,
                        ),
                        border,
                    );
                }
            };
            let horiz_end = width.min(full_width - 1);
            let vert_end = height.min(full_height - 1);
            add_rect(1, 0, horiz_end - 1, 1);
            if full_height > 1 && height == full_height {
                add_rect(1, full_height - 1, horiz_end - 1, 1);
            }
            add_rect(0, 1, 1, vert_end - 1);
            if full_width > 1 && width == full_width {
                add_rect(full_width - 1, 1, 1, vert_end - 1);
            }
            let corner_xs = [Some(1), (full_width - 2 != 1).then_some(full_width - 2)];
            let corner_ys = [Some(1), (full_height - 2 != 1).then_some(full_height - 2)];
            for cy in corner_ys.into_iter().flatten() {
                if cy < 0 || cy >= height {
                    continue;
                }
                for cx in corner_xs.into_iter().flatten() {
                    if cx < 0 || cx >= width {
                        continue;
                    }
                    let on_edge = ((cy == 0 || cy == full_height - 1)
                        && cx > 0
                        && cx < full_width - 1)
                        || ((cx == 0 || cx == full_width - 1) && cy > 0 && cy < full_height - 1);
                    if !on_edge {
                        add_rect(cx, cy, 1, 1);
                    }
                }
            }
        }
        //Each cell is an original bitmap pixel. Preserve the published
        //pixel-quad contract through the native renderer without edge feathering.
        if !cache_pixels.is_empty() {
            painter.add(ui::Shape::mesh(cache_pixels));
        }
        let text_origin = rect.min + ui::vec2(if framed { 4.0 } else { 0.0 }, 0.0) * scale;
        let text_center = text_origin + ui::vec2(run.width as f32, run.height as f32) * scale / 2.0;
        self.paint_run_with_colours(&painter, selector, run, text_center, scale, colours)?;
        Ok(rect)
    }

    /// Scale the completed source layout through the admitted presentation
    /// surface. Glyph advances and byte decoding remain original pixel values.
    pub(crate) fn paint_scaled(
        &self,
        painter: &Painter,
        selector: u8,
        text: &[u8],
        center: Pos2,
        scale: f32,
    ) -> Result<Rect, &'static str> {
        self.paint_scaled_with_colours(painter, selector, text, center, scale, &self.colours)
    }

    ///Paint the identical source indices/layout with caller-proved colours.
    ///The same replaceable selector cache owns one current palette; changing
    ///fade colours cannot create an unbounded set of per-palette cache keys.
    pub(crate) fn paint_scaled_with_colours(
        &self,
        painter: &Painter,
        selector: u8,
        text: &[u8],
        center: Pos2,
        scale: f32,
        colours: &[[u8; 3]],
    ) -> Result<Rect, &'static str> {
        if colours.len() != self.colours.len() {
            return Err("Font presentation colours must match the prepared source palette length.");
        }
        if !scale.is_finite() || scale <= 0.0 {
            return Err("The font presentation scale is invalid.");
        }
        if !matches!(selector, 7..=27) {
            return Err("Unproved original font selector.");
        }
        let run = self.drawable_on(painter, text)?;
        self.paint_run_with_colours(painter, selector, run, center, scale, colours)
    }

    fn validate_run_colours(&self, run: &TextRun, colours: &[[u8; 3]]) -> Result<(), &'static str> {
        for placement in &run.glyphs {
            let glyph = &self.glyphs[placement.index];
            for &index in &glyph.indices {
                if index != 0 && colours.get(usize::from(index - 1)).is_none() {
                    return Err("Font glyph index has no registered source colour.");
                }
            }
        }
        Ok(())
    }

    fn paint_run_with_colours(
        &self,
        painter: &Painter,
        selector: u8,
        run: TextRun,
        center: Pos2,
        scale: f32,
        colours: &[[u8; 3]],
    ) -> Result<Rect, &'static str> {
        // Preflight every glyph colour index before touching the shared cache.
        self.validate_run_colours(&run, colours)?;
        let id = ui::Id::new(("round67-prepared-font-textures", selector));
        // Twelve proved replaceable selector caches; changed external font data
        // cannot retain stale glyphs. The prepared font/pixels remain immutable.
        let frame = painter.ctx().cumulative_frame_nr();
        let slot = painter.ctx().data_mut(|data| {
            if let Some(existing) = data.get_temp::<Arc<Mutex<FontTextures>>>(id) {
                return existing;
            }
            let created = Arc::new(Mutex::new(FontTextures::new(
                self.digest,
                colours,
                self.glyphs.len(),
                frame,
            )));
            data.insert_temp(id, Arc::clone(&created));
            created
        });
        let mut cache = slot.lock().unwrap_or_else(|e| e.into_inner());
        if cache.digest != self.digest {
            *cache = FontTextures::new(self.digest, colours, self.glyphs.len(), frame);
        }
        cache.select(colours, frame);
        // Preflight every missing glyph before changing any retained texture.
        let mut images = Vec::new();
        for placement in &run.glyphs {
            if cache.images[placement.index].is_some()
                || images.iter().any(|(index, _)| *index == placement.index)
            {
                continue;
            }
            let glyph = &self.glyphs[placement.index];
            let width = placement.width as usize;
            let height = placement.height as usize;
            let mut rgba = Vec::with_capacity(glyph.indices.len() * 4);
            for &index in &glyph.indices {
                if index == 0 {
                    rgba.extend_from_slice(&[0, 0, 0, 0]);
                } else {
                    let rgb = colours
                        .get(usize::from(index - 1))
                        .ok_or("Font glyph index has no registered source colour.")?;
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
            }
            images.push((
                placement.index,
                ui::ColorImage::from_rgba_unmultiplied([width, height], &rgba),
            ));
        }
        for (index, image) in images {
            let texture = match cache.recycled[index].take() {
                Some(mut texture) => {
                    texture.set(image, ui::TextureOptions::NEAREST);
                    texture
                }
                None => painter.ctx().load_texture(
                    format!("original-label-{selector}-{index}"),
                    image,
                    ui::TextureOptions::NEAREST,
                ),
            };
            cache.images[index] = Some(texture);
        }
        cache.painted = frame;
        let origin = center - ui::vec2(run.width as f32 / 2.0, run.height as f32 / 2.0) * scale;
        let mut bounds = Rect::from_min_size(
            origin,
            ui::vec2(run.width.max(0) as f32, run.height.max(0) as f32) * scale,
        );
        for placement in run.glyphs {
            let rect = Rect::from_min_size(
                origin + ui::vec2(placement.x as f32, placement.y as f32) * scale,
                ui::vec2(placement.width as f32, placement.height as f32) * scale,
            );
            bounds = bounds.union(rect);
            painter.image(
                cache.images[placement.index]
                    .as_ref()
                    .expect("admitted glyph")
                    .id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, ui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Ok(bounds)
    }
}

/// Use the existing host anchor for two proved text roles, without assigning
/// this face to the unproved HUD clock/banner/Results roles. Both lines are
/// preflighted before painting. Modern badge/anchor policy remains explicit;
/// it is separate from the exact byte traversal and source glyph pixels.
pub(crate) fn paint_name_health(
    painter: &Painter,
    font: &BitmapFont,
    selector: u8,
    name: &[u8],
    health: &[u8],
    anchor: Pos2,
    background: Option<Color32>,
) -> Result<Rect, &'static str> {
    if !matches!(selector, 9..=16 | 24..=27) {
        return Err("Unproved original font selector.");
    }
    let name_run = font.drawable_on(painter, name)?;
    let health_run = font.drawable_on(painter, health)?;
    font.validate_run_colours(&name_run, &font.colours)?;
    font.validate_run_colours(&health_run, &font.colours)?;
    if !(1..=MAX_TEXTURE_SIDE as i32).contains(&name_run.height) {
        return Err("Original font height is outside the supported label presentation.");
    }
    let height = name_run.height as f32;
    let name_center = anchor - ui::vec2(0.0, height * 1.5);
    let health_center = anchor - ui::vec2(0.0, height * 0.5);
    let bounds = |run: &TextRun, center: Pos2| {
        let origin = center - ui::vec2(run.width as f32 / 2.0, run.height as f32 / 2.0);
        run.glyphs.iter().fold(
            Rect::from_min_size(
                origin,
                ui::vec2(run.width.max(0) as f32, run.height.max(0) as f32),
            ),
            |rect, glyph| {
                rect.union(Rect::from_min_size(
                    origin + ui::vec2(glyph.x as f32, glyph.y as f32),
                    ui::vec2(glyph.width as f32, glyph.height as f32),
                ))
            },
        )
    };
    let rect = bounds(&name_run, name_center).union(bounds(&health_run, health_center));
    if let Some(background) = background {
        painter.rect_filled(rect.expand(2.0), 2.0, background);
    }
    font.paint_run_with_colours(painter, selector, name_run, name_center, 1.0, &font.colours)?;
    font.paint_run_with_colours(
        painter,
        selector,
        health_run,
        health_center,
        1.0,
        &font.colours,
    )?;
    Ok(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_glyph_font(pixel_index: u8, colours: Vec<[u8; 3]>, digest_byte: u8) -> BitmapFont {
        let mut map = [0_u8; 256];
        map[usize::from(b'A')] = 1;
        BitmapFont::prepared(
            4,
            map,
            colours,
            vec![FontGlyph {
                bounds: [0, 0, 2, 2],
                indices: vec![pixel_index; 4],
            }],
            [digest_byte; 32],
        )
    }

    #[test]
    fn failed_glyph_colour_preflight_does_not_mutate_cached_font_textures_or_paint_box() {
        let ctx = ui::Context::default();
        let selector = 9_u8;
        let valid_colours = vec![[255, 0, 0]];
        let valid_font = single_glyph_font(1, valid_colours.clone(), 1);
        let malformed_font = single_glyph_font(2, vec![[0, 255, 0]], 2);

        ctx.run_ui(ui::RawInput::default(), |ui| {
            let painter = ui.painter();
            valid_font
                .paint_scaled(painter, selector, b"A", ui::pos2(20.0, 20.0), 1.0)
                .unwrap();
        });

        let cache_id = ui::Id::new(("round67-prepared-font-textures", selector));
        let slot = ctx
            .data(|data| data.get_temp::<Arc<Mutex<FontTextures>>>(cache_id))
            .expect("valid paint populates font texture cache");
        let before_frame = slot.lock().unwrap().painted;

        let output = ctx.run_ui(ui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let err = malformed_font
                .paint_cached_with_colours(
                    painter,
                    selector,
                    b"A",
                    ui::pos2(20.0, 20.0),
                    1.0,
                    (
                        TextCacheStyle {
                            limits: [64, 64],
                            background: Some(Color32::BLACK),
                            border: Some(Color32::WHITE),
                        },
                        &[[0, 255, 0]],
                    ),
                )
                .unwrap_err();
            assert_eq!(err, "Font glyph index has no registered source colour.");
        });

        assert!(
            output.shapes.is_empty(),
            "failed preflight must not emit background or border quads"
        );
        let cache = slot.lock().unwrap();
        assert_eq!(cache.digest, [1; 32]);
        assert_eq!(cache.colours, valid_colours);
        assert!(cache.images[0].is_some());
        assert!(cache.spare.is_empty());
        assert_eq!(cache.painted, before_frame);
    }
}
