//! Exact, tiled CPU text rasterization and its texture cache identity.
use super::*;
use crate::TextColorOverride;

/// Exact raster identity of one text shape at one density. Galleys from the
/// layout cache carry their full immutable layout bytes (source job and
/// paragraph geometry); others fall back to their formatted source job.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct TextLayoutKey {
    layout: LayoutBytes,
    fallback_color: Color32,
    foreground_override: Option<TextColorOverride>,
    density: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum LayoutBytes {
    Identity(Arc<[u8]>),
    Job(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct TextTileKey {
    layout: TextLayoutKey,
    core: TextPixels,
    padded: TextPixels,
}
impl TextTileKey {
    /// Bytes owned by the key itself; shared layout identities are charged
    /// to the CPU layout cache.
    pub(super) fn owned_bytes(&self) -> usize {
        match &self.layout.layout {
            LayoutBytes::Identity(_) => 0,
            LayoutBytes::Job(job) => job.capacity(),
        }
    }
}

pub(super) fn text_layout_cache_key(text: &TextShape, pixels_per_point: f32) -> TextLayoutKey {
    TextLayoutKey {
        layout: match &text.galley.layout_identity {
            Some(identity) => LayoutBytes::Identity(identity.clone()),
            None => LayoutBytes::Job(format!("{:?}", text.galley.job)),
        },
        fallback_color: text.fallback_color,
        foreground_override: text.foreground_override.clone(),
        density: pixels_per_point.to_bits(),
    }
}

pub(super) const TEXT_TILE_SIDE: i64 = 512;

/// Integer physical pixels in the immutable Galley's local coordinate system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TextPixels {
    pub(super) min: [i64; 2],
    pub(super) max: [i64; 2],
}
impl TextPixels {
    fn intersect(self, other: Self) -> Option<Self> {
        let intersection = Self {
            min: [self.min[0].max(other.min[0]), self.min[1].max(other.min[1])],
            max: [self.max[0].min(other.max[0]), self.max[1].min(other.max[1])],
        };
        (intersection.max[0] > intersection.min[0] && intersection.max[1] > intersection.min[1])
            .then_some(intersection)
    }
    pub(super) fn rect(self, scale: f32) -> Rect {
        Rect::from_min_max(
            pos2(self.min[0] as f32 / scale, self.min[1] as f32 / scale),
            pos2(self.max[0] as f32 / scale, self.max[1] as f32 / scale),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextTile {
    pub(super) core: TextPixels,
    pub(super) padded: TextPixels,
}
impl TextTile {
    pub(super) fn uv(self) -> Rect {
        let width = (self.padded.max[0] - self.padded.min[0]) as f32;
        let height = (self.padded.max[1] - self.padded.min[1]) as f32;
        Rect::from_min_max(
            pos2(
                (self.core.min[0] - self.padded.min[0]) as f32 / width,
                (self.core.min[1] - self.padded.min[1]) as f32 / height,
            ),
            pos2(
                (self.core.max[0] - self.padded.min[0]) as f32 / width,
                (self.core.max[1] - self.padded.min[1]) as f32 / height,
            ),
        )
    }
}

/// Bitmap faces are drawn the way GDI draws them: at whole device pixels,
/// truncating a fractional layout origin. Sampling their point-sampled raster at
/// a half-pixel offset would blend each glyph row into its neighbour.
/// Outline text keeps its exact sub-pixel origin.
pub(super) fn drawn_text_origin(text: &TextShape, pixels_per_point: f32) -> Pos2 {
    let bitmap_only = !text.galley.job.sections.is_empty()
        && text.galley.job.sections.iter().all(|section| {
            crate::font::bitmap_for(&section.format.font_id, section.format.italics).is_some()
        });
    if !bitmap_only || !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return text.pos;
    }
    let snap = |value: f32| (value * pixels_per_point + 1.0e-3).floor() / pixels_per_point;
    pos2(snap(text.pos.x), snap(text.pos.y))
}

pub(super) fn text_pixel_bounds(text: &TextShape, scale: f32) -> Option<TextPixels> {
    if !scale.is_finite() || scale <= 0.0 || text.galley.text().is_empty() {
        return None;
    }
    let bounds = text.galley.rect.union(text.galley.ink_rect);
    let edges = [
        (bounds.left() * scale).floor() - 1.0,
        (bounds.top() * scale).floor() - 1.0,
        (bounds.right() * scale).ceil() + 1.0,
        (bounds.bottom() * scale).ceil() + 1.0,
    ];
    if edges
        .iter()
        .any(|edge| !edge.is_finite() || edge.abs() >= i64::MAX as f32 / 2.0)
    {
        return None;
    }
    let pixels = TextPixels {
        min: [edges[0] as i64, edges[1] as i64],
        max: [edges[2] as i64, edges[3] as i64],
    };
    pixels.intersect(pixels)
}

pub(super) fn visible_text_tiles(text: &TextShape, scale: f32, clip: [u32; 4]) -> Vec<TextTile> {
    let Some(full) = text_pixel_bounds(text, scale) else {
        return Vec::new();
    };
    if !text.pos.x.is_finite() || !text.pos.y.is_finite() || clip[2] == 0 || clip[3] == 0 {
        return Vec::new();
    }
    // Round outwards before intersecting the physical scissor. A fractional
    // shape origin can expose samples from either side of its local pixel grid.
    let local = |pixel: u64, origin: f32| pixel as f64 - f64::from(origin) * f64::from(scale);
    let visible = TextPixels {
        min: [
            local(u64::from(clip[0]), text.pos.x).floor() as i64,
            local(u64::from(clip[1]), text.pos.y).floor() as i64,
        ],
        max: [
            local(u64::from(clip[0]) + u64::from(clip[2]), text.pos.x).ceil() as i64,
            local(u64::from(clip[1]) + u64::from(clip[3]), text.pos.y).ceil() as i64,
        ],
    };
    let Some(visible) = full.intersect(visible) else {
        return Vec::new();
    };
    let first_x = (visible.min[0] - full.min[0]) / TEXT_TILE_SIDE;
    let first_y = (visible.min[1] - full.min[1]) / TEXT_TILE_SIDE;
    let last_x = (visible.max[0] - 1 - full.min[0]) / TEXT_TILE_SIDE;
    let last_y = (visible.max[1] - 1 - full.min[1]) / TEXT_TILE_SIDE;
    let mut tiles = Vec::new();
    for y in first_y..=last_y {
        for x in first_x..=last_x {
            let min = [
                full.min[0] + x * TEXT_TILE_SIDE,
                full.min[1] + y * TEXT_TILE_SIDE,
            ];
            let core = TextPixels {
                min,
                max: [
                    (min[0] + TEXT_TILE_SIDE).min(full.max[0]),
                    (min[1] + TEXT_TILE_SIDE).min(full.max[1]),
                ],
            };
            let padded = TextPixels {
                min: [
                    (core.min[0] - 1).max(full.min[0]),
                    (core.min[1] - 1).max(full.min[1]),
                ],
                max: [
                    (core.max[0] + 1).min(full.max[0]),
                    (core.max[1] + 1).min(full.max[1]),
                ],
            };
            tiles.push(TextTile { core, padded });
        }
    }
    tiles
}

pub(super) fn text_tile_cache_key(text: &TextShape, scale: f32, tile: TextTile) -> TextTileKey {
    TextTileKey {
        layout: text_layout_cache_key(text, scale),
        core: tile.core,
        padded: tile.padded,
    }
}

pub(super) fn raster_text_region(
    text: &TextShape,
    pixels_per_point: f32,
    region: TextPixels,
) -> Option<(ColorImage, Rect)> {
    text_pixel_bounds(text, pixels_per_point)?;
    // Outward logical bounds plus a rounding allowance cover whole-pixel
    // outline bounds, one-pixel decorations and large-coordinate f32 error.
    let extent = text.galley.rect.union(text.galley.ink_rect);
    let magnitude = extent.min.y.abs().max(extent.max.y.abs());
    let margin = 2.0
        + 2.0 / f64::from(pixels_per_point)
        + f64::from(magnitude) * f64::from(f32::EPSILON) * 4.0;
    let glyphs = text.galley.raster_glyphs(
        region.min[1] as f64 / f64::from(pixels_per_point) - margin,
        region.max[1] as f64 / f64::from(pixels_per_point) + margin,
    );
    raster_glyphs_region(text, pixels_per_point, region, glyphs)
}

pub(super) fn raster_glyphs_region(
    text: &TextShape,
    pixels_per_point: f32,
    region: TextPixels,
    glyphs: &[crate::paint::PlacedGlyph],
) -> Option<(ColorImage, Rect)> {
    let full = text_pixel_bounds(text, pixels_per_point)?;
    let region = full.intersect(region)?;
    let width = usize::try_from(region.max[0].checked_sub(region.min[0])?).ok()?;
    let height = usize::try_from(region.max[1].checked_sub(region.min[1])?).ok()?;
    if width > 4096
        || height > 4096
        || width.checked_mul(height)?.checked_mul(4)? > MAX_TEXT_IMAGE_BYTES
    {
        return None;
    }
    let rect = region.rect(pixels_per_point);
    let offset = [region.min[0] - full.min[0], region.min[1] - full.min[1]];
    let local_region = TextPixels {
        min: offset,
        max: [offset[0] + width as i64, offset[1] + height as i64],
    };
    let mut image = ColorImage::filled([width, height], Color32::TRANSPARENT);
    image.source_size = rect.size();
    for placement in glyphs {
        let format = placement
            .section
            .map(|index| &text.galley.job.sections[index].format);
        let foreground = text
            .foreground_override
            .as_ref()
            .filter(|replacement| replacement.characters.contains(&placement.char_index))
            .map(|replacement| replacement.color);
        let color =
            foreground.unwrap_or_else(|| format.map_or(text.fallback_color, |format| format.color));
        // Use the same full-raster origin for all outline coordinates. Moving
        // an outline's origin per tile would change fractional coverage at
        // large glyph positions through floating-point cancellation.
        let cell = Rect::from_min_size(
            pos2(
                placement.pos.x * pixels_per_point - full.min[0] as f32,
                placement.top * pixels_per_point - full.min[1] as f32,
            ),
            vec2(
                placement.advance * pixels_per_point,
                placement.line_height * pixels_per_point,
            ),
        );
        // The widget paints the selection background beneath this raster.
        // A selected rich run's ordinary background must not cover it.
        if let Some(format) = format.filter(|_| foreground.is_none()) {
            paint_text_rect_region(&mut image, cell, format.background, offset);
        }
        if !placement.character.is_control() {
            if let Some(bitmap) = crate::font::bitmap_for(&placement.font_id, placement.italic) {
                raster_bitmap_glyph(
                    &mut image,
                    &bitmap,
                    placement,
                    color,
                    pixels_per_point,
                    region,
                );
            } else {
                let font = crate::font::font_for(&placement.font_id, placement.italic)?;
                let glyph = crate::font::glyph_for(&placement.font_id, font, placement.character)
                    .with_scale_and_position(
                        placement.font_id.size * pixels_per_point,
                        point(
                            placement.pos.x * pixels_per_point - full.min[0] as f32,
                            placement.pos.y * pixels_per_point - full.min[1] as f32,
                        ),
                    );
                let blank =
                    crate::font::unmapped_space(&placement.font_id, font, placement.character)
                        .is_some();
                if let Some(outline) = font.outline_glyph(glyph).filter(|_| !blank) {
                    let bounds = outline.px_bounds();
                    // In particular, never run the outline rasterizer for the
                    // thousands of offscreen rows in a retained document.
                    if bounds.max.x > local_region.min[0] as f32
                        && bounds.min.x < local_region.max[0] as f32
                        && bounds.max.y > local_region.min[1] as f32
                        && bounds.min.y < local_region.max[1] as f32
                    {
                        outline.draw(|gx, gy, coverage| {
                            let px = bounds.min.x as i64 + i64::from(gx) - offset[0];
                            let py = bounds.min.y as i64 + i64::from(gy) - offset[1];
                            if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height
                            {
                                blend_text_pixel(
                                    &mut image.pixels[py as usize * width + px as usize],
                                    color,
                                    coverage,
                                );
                            }
                        });
                    }
                }
            }
        }
        if let Some(format) = format {
            for (stroke, y) in [
                (format.underline, placement.pos.y + 1.0),
                (
                    format.strikethrough,
                    placement.pos.y - placement.font_id.size * 0.3,
                ),
            ] {
                if stroke.width > 0.0 && stroke.color.a() > 0 {
                    paint_text_rect_region(
                        &mut image,
                        Rect::from_min_size(
                            pos2(cell.left(), y * pixels_per_point - full.min[1] as f32),
                            vec2(cell.width(), (stroke.width * pixels_per_point).max(1.0)),
                        ),
                        foreground.unwrap_or(stroke.color),
                        offset,
                    );
                }
            }
        }
    }
    Some((image, rect))
}

/// Bitmap cells keep source-pixel identity at the reference scale. Sampling
/// from the full glyph origin also makes cropped tiles and dense outputs agree.
pub(super) fn raster_bitmap_glyph(
    image: &mut ColorImage,
    bitmap: &crate::font::frontend::bitmap::Selection,
    placement: &crate::paint::PlacedGlyph,
    color: Color32,
    pixels_per_point: f32,
    region: TextPixels,
) {
    let scale = bitmap.scale() * pixels_per_point;
    let origin = [
        placement.pos.x * pixels_per_point,
        (placement.pos.y - bitmap.ascent()) * pixels_per_point,
    ];
    let [source_width, source_height] = bitmap.source_size(placement.character);
    let left = (origin[0].floor() as i64).max(region.min[0]);
    let top = (origin[1].floor() as i64).max(region.min[1]);
    let right = ((origin[0] + source_width as f32 * scale).ceil() as i64).min(region.max[0]);
    let bottom = ((origin[1] + source_height as f32 * scale).ceil() as i64).min(region.max[1]);
    let width = image.width();
    for py in top..bottom {
        let sy = ((py as f32 + 0.5 - origin[1]) / scale).floor();
        if sy < 0.0 || sy >= source_height as f32 {
            continue;
        }
        for px in left..right {
            let sx = ((px as f32 + 0.5 - origin[0]) / scale).floor();
            if sx >= 0.0
                && sx < source_width as f32
                && bitmap.pixel(placement.character, sx as usize, sy as usize)
            {
                let index = (py - region.min[1]) as usize * width + (px - region.min[0]) as usize;
                blend_text_pixel(&mut image.pixels[index], color, 1.0);
            }
        }
    }
}

pub(super) fn paint_text_rect_region(
    image: &mut ColorImage,
    rect: Rect,
    color: Color32,
    offset: [i64; 2],
) {
    if color.a() == 0 {
        return;
    }
    // Round in full-raster coordinates, then crop. This preserves exact edge
    // coverage and alpha when a background/decoration crosses a tile boundary.
    let left = (rect.left().floor() as i64 - offset[0]).clamp(0, image.width() as i64) as usize;
    let right = (rect.right().ceil() as i64 - offset[0]).clamp(0, image.width() as i64) as usize;
    let top = (rect.top().floor() as i64 - offset[1]).clamp(0, image.height() as i64) as usize;
    let bottom = (rect.bottom().ceil() as i64 - offset[1]).clamp(0, image.height() as i64) as usize;
    for y in top..bottom {
        for x in left..right {
            let index = y * image.width() + x;
            blend_text_pixel(&mut image.pixels[index], color, 1.0);
        }
    }
}

pub(super) fn blend_text_pixel(target: &mut Color32, source: Color32, coverage: f32) {
    let source_alpha = coverage.clamp(0.0, 1.0) * f32::from(source.a()) / 255.0;
    if source_alpha <= 0.0 {
        return;
    }
    let target_alpha = f32::from(target.a()) / 255.0;
    let remaining = target_alpha * (1.0 - source_alpha);
    let alpha = source_alpha + remaining;
    let blend = |source: u8, target: u8| {
        ((f32::from(source) * source_alpha + f32::from(target) * remaining) / alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    *target = Color32::from_rgba_unmultiplied(
        blend(source.r(), target.r()),
        blend(source.g(), target.g()),
        blend(source.b(), target.b()),
        (alpha * 255.0).round() as u8,
    );
}
