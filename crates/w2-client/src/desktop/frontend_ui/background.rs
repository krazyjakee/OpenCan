//! Paint an already prepared screen background once, without scaling its
//! source pixels or changing the original composition and interaction geometry.
use super::*;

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
    /// controls::at. The artwork is drawn once and never repeated: the rest of
    /// the painter's clip is black, as around the original 640x480 screen.
    ///
    /// One logical point remains one source pixel; the shared native integer
    /// pixels-per-point policy owns physical scaling. The image sits at the
    /// SAME existing background origin, 23 rows above the 636x431 composition.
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
        let pixels_per_point = painter.ctx().pixels_per_point();
        let clip = painter.clip_rect();
        let anchor = composition_origin - ui::vec2(0.0, 23.0);
        if !clip.is_positive()
            || ![anchor.x, anchor.y, pixels_per_point]
                .into_iter()
                .all(f32::is_finite)
            || pixels_per_point <= 0.0
        {
            return false;
        }
        let rect = ui::Rect::from_min_size(anchor, texture.size_vec2());
        painter.rect_filled(clip, ui::CornerRadius::ZERO, ui::Color32::BLACK);
        painter.image(
            texture.id(),
            ui::Rect::from_min_max(
                (rect.min * pixels_per_point).round() / pixels_per_point,
                (rect.max * pixels_per_point).round() / pixels_per_point,
            ),
            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            ui::Color32::WHITE,
        );
        true
    }
}

impl DesktopShell {
    /// Paint the shared black classic panel, scrollable canvas, centred origin
    /// and tiling backdrop (bitmap 227), then invoke `body(self, ui, origin)`.
    /// `extra_height` reserves space below `baseline` (such as an extension bar)
    /// without participating in vertical centring of `baseline`.
    pub(in crate::desktop) fn show_original_canvas<R>(
        &mut self,
        ui: &mut ui::Ui,
        baseline: ui::Vec2,
        extra_height: f32,
        body: impl FnOnce(&mut Self, &mut ui::Ui, ui::Pos2) -> R,
    ) -> R {
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                let extent = viewport.max(baseline + ui::vec2(0.0, extra_height));
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (space, _) = ui.allocate_exact_size(extent, ui::Sense::hover());
                        let offset = ((viewport - baseline).max(ui::Vec2::ZERO) / 2.0).floor();
                        let origin = space.min + offset;
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        body(self, ui, origin)
                    })
                    .inner
            })
            .inner
    }
}
