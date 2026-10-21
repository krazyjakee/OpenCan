//! Extend an already prepared screen background without scaling its source
//! pixels or changing the original composition and interaction geometry.
use super::*;
use std::ops::Range;

// A complete source tile is retained even at the viewport edges. The bound is
// checked before painting, so pathological surfaces cannot create an unbounded
// draw list. Ordinary checked227 artwork is638x454 source pixels.
const MAX_BACKGROUND_TILES: usize = 4096;

struct Tiles {
    anchor: ui::Pos2,
    size: ui::Vec2,
    columns: Range<i32>,
    rows: Range<i32>,
}

impl Tiles {
    fn new(viewport: ui::Rect, anchor: ui::Pos2, size: ui::Vec2) -> Option<Self> {
        if !viewport.is_positive()
            || ![
                viewport.min.x,
                viewport.min.y,
                viewport.max.x,
                viewport.max.y,
                anchor.x,
                anchor.y,
                size.x,
                size.y,
            ]
            .into_iter()
            .all(f32::is_finite)
            || size.x <= 0.0
            || size.y <= 0.0
        {
            return None;
        }
        fn axis(min: f32, max: f32, anchor: f32, size: f32) -> Option<Range<i32>> {
            let first = ((f64::from(min) - f64::from(anchor)) / f64::from(size)).floor();
            let end = ((f64::from(max) - f64::from(anchor)) / f64::from(size)).ceil();
            if first < f64::from(i32::MIN) || end > f64::from(i32::MAX) || end <= first {
                return None;
            }
            Some(first as i32..end as i32)
        }
        let columns = axis(viewport.min.x, viewport.max.x, anchor.x, size.x)?;
        let rows = axis(viewport.min.y, viewport.max.y, anchor.y, size.y)?;
        let width = usize::try_from(i64::from(columns.end) - i64::from(columns.start)).ok()?;
        let height = usize::try_from(i64::from(rows.end) - i64::from(rows.start)).ok()?;
        if width.checked_mul(height)? > MAX_BACKGROUND_TILES {
            return None;
        }
        Some(Self {
            anchor,
            size,
            columns,
            rows,
        })
    }

    fn rect(&self, column: i32, row: i32) -> ui::Rect {
        ui::Rect::from_min_size(
            self.anchor + ui::vec2(column as f32 * self.size.x, row as f32 * self.size.y),
            self.size,
        )
    }
}

impl MenuPanel {
    /// One common modern frontend-menu content frame. Its palette,8-point
    /// inset and child identity are the existing native CentralPanel defaults;
    /// only the enclosing size/position changes when prepared artwork exists.
    /// The caller owns the unchanged header/content/footer and scroll policy.
    /// ResourceViewer and ScenePreview keep their independent full viewport.
    pub(in crate::desktop) fn menu_content(&self, ui: &mut ui::Ui) -> Option<ui::Ui> {
        let viewport = ui.max_rect().intersect(ui.clip_rect());
        if !viewport.is_positive() {
            return None;
        }
        let size = viewport.size().min(ui::vec2(640.0, 480.0));
        let frame = ui::Rect::from_min_size((viewport.center() - size * 0.5).floor(), size);
        let composition_origin = (viewport.center() - MENU_SIZE * 0.5).floor();
        if !self.paint_background(ui.painter(), 227, composition_origin) {
            return None;
        }
        ui.painter()
            .rect_filled(frame, ui::CornerRadius::ZERO, ui.visuals().panel_fill);
        let mut child = ui.new_child(
            ui::UiBuilder::new()
                .id(ui.id().with("central-panel"))
                .max_rect(frame.shrink(8.0)),
        );
        child.set_clip_rect(frame.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(viewport);
        Some(child)
    }

    /// Paint at the screen's root/scroll layer BEFORE its canvas is clipped by
    /// controls::at. Existing black fallback frames may remain: this admission
    /// follows that frame, while the original controls still paint above it.
    ///
    /// One logical point remains one source pixel; the shared native integer
    /// pixels-per-point policy owns physical scaling. Tiling is anchored to the
    /// SAME existing background origin,23 rows above the636x431 composition.
    /// Missing prepared artwork or an unsupported surface paints nothing and
    /// preserves the caller's existing fallback and resource diagnostics.
    pub(in crate::desktop) fn paint_background(
        &self,
        painter: &ui::Painter,
        resource: u16,
        composition_origin: ui::Pos2,
    ) -> bool {
        let Some(texture) = self.original_texture(resource) else {
            return false;
        };
        let Some(tiles) = Tiles::new(
            painter.clip_rect(),
            composition_origin - ui::vec2(0.0, 23.0),
            texture.size_vec2(),
        ) else {
            return false;
        };
        let pixels_per_point = painter.ctx().pixels_per_point();
        if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
            return false;
        }
        for row in tiles.rows.clone() {
            for column in tiles.columns.clone() {
                painter.image(
                    texture.id(),
                    {
                        let rect = tiles.rect(column, row);
                        ui::Rect::from_min_max(
                            (rect.min * pixels_per_point).round() / pixels_per_point,
                            (rect.max * pixels_per_point).round() / pixels_per_point,
                        )
                    },
                    ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                    ui::Color32::WHITE,
                );
            }
        }
        true
    }
}
