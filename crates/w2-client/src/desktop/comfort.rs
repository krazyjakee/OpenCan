//! Comfort and accessibility settings: Reduced motion, Reduce
//! flashing, match captions, Smooth motion, Follow action and the modern text
//! size. They are saved with the other display choices, published to every
//! frame (frontend, match, replay and multiplayer) and adopted by each new
//! match, rematch and replay.
//!
//! All of them are presentation accommodations. None changes the rules,
//! tick timing, input or anything another player receives. Settings that
//! would change timing or assistance belong in a declared rule scheme, not
//! here (docs/ACCESSIBILITY_ACCEPTANCE.md, Accommodations and rules).
use super::*;
use crate::desktop::frontend_ui::controls;
use crate::ui_display::Comfort;

pub(in crate::desktop) mod store;
pub(in crate::desktop) use store::ComfortStore;

const SCOPE: &str = "Presentation only: these choices never change the rules, turn timing or \
                     what other players receive. Text size enlarges modern text; UI size \
                     above enlarges the original pages.";

/// The UI context key holding the unscaled text styles, captured once.
fn base_key() -> ui::Id {
    ui::Id::new("comfort-base-text-styles")
}

/// Scale every text style from its captured base, so repeated frames and
/// changes never compound. The original pages draw with their own fixed
/// fonts and keep their look.
fn apply_text_scale(ctx: &ui::Context, percent: u16) {
    let applied = ui::Id::new("comfort-applied-text-percent");
    if ctx.data(|data| data.get_temp::<u16>(applied)) == Some(percent) {
        return;
    }
    let base = ctx
        .data(|data| data.get_temp::<Vec<(ui::TextStyle, ui::FontId)>>(base_key()))
        .unwrap_or_else(|| {
            let base: Vec<_> = ctx
                .style()
                .text_styles
                .iter()
                .map(|(style, font)| (style.clone(), font.clone()))
                .collect();
            ctx.data_mut(|data| data.insert_temp(base_key(), base.clone()));
            base
        });
    let scale = f32::from(percent) / 100.0;
    ctx.all_styles_mut(|style| {
        for (text_style, font) in &base {
            style.text_styles.insert(
                text_style.clone(),
                ui::FontId {
                    size: font.size * scale,
                    family: font.family.clone(),
                },
            );
        }
    });
    ctx.data_mut(|data| data.insert_temp(applied, percent));
}

/// Captions over the immersive match view: the latest match event and
/// sound description, in a dark band below the top instructions, clear of the bottom HUD. Not focusable,
/// so the match keeps its input; one polite live description that changes
/// only when a new line is committed.
pub(in crate::desktop) fn caption_overlay(ui: &mut ui::Ui, area: ui::Rect, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let percent = Comfort::current(ui.ctx()).unwrap_or_default().text_percent;
    let font = ui::FontId::proportional(16.0 * f32::from(percent.clamp(100, 200)) / 100.0);
    let width = (area.width() - 24.0).clamp(1.0, 760.0);
    let galley = ui.painter().layout(
        lines.join("\n"),
        font,
        ui::Color32::WHITE,
        (width - 16.0).max(1.0),
    );
    let height = (galley.size().y + 12.0).min((area.height() - 80.0).max(1.0));
    let band = ui::Rect::from_min_size(
        ui::pos2(area.left() + 12.0, area.top() + 40.0),
        ui::vec2(width, height),
    );
    let painter = ui.painter().with_clip_rect(band.intersect(area));
    painter.rect_filled(band, 4.0, ui::Color32::from_rgba_unmultiplied(0, 0, 0, 200));
    painter.galley(
        band.left_top() + ui::vec2(8.0, 6.0),
        galley,
        ui::Color32::WHITE,
    );
    let text = lines.join(" · ");
    let response = ui.interact(
        band,
        ui::Id::new("comfort-match-captions"),
        ui::Sense::hover(),
    );
    response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Match captions"));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(ui::accesskit::Role::Label);
        node.set_label("Match captions");
        node.set_value(text);
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
}

/// High contrast: white text on black, bright strokes and a thick
/// yellow selection/focus ring on modern controls, from the captured base
/// visuals so switching back restores them exactly.
fn apply_contrast(ctx: &ui::Context, high: bool) {
    let applied = ui::Id::new("comfort-applied-contrast");
    if ctx.data(|data| data.get_temp::<bool>(applied)) == Some(high) {
        return;
    }
    let key = ui::Id::new("comfort-base-visuals");
    let base = ctx
        .data(|data| data.get_temp::<ui::Visuals>(key))
        .unwrap_or_else(|| {
            let base = ctx.style().visuals.clone();
            ctx.data_mut(|data| data.insert_temp(key, base.clone()));
            base
        });
    let visuals = if high {
        high_contrast_visuals(&base)
    } else {
        base
    };
    ctx.all_styles_mut(|style| style.visuals = visuals.clone());
    ctx.data_mut(|data| data.insert_temp(applied, high));
}

pub(in crate::desktop) fn high_contrast_visuals(base: &ui::Visuals) -> ui::Visuals {
    let mut visuals = base.clone();
    let white = ui::Color32::WHITE;
    let yellow = ui::Color32::from_rgb(255, 221, 0);
    visuals.override_text_color = Some(white);
    visuals.panel_fill = ui::Color32::BLACK;
    visuals.window_fill = ui::Color32::BLACK;
    visuals.extreme_bg_color = ui::Color32::BLACK;
    visuals.faint_bg_color = ui::Color32::from_gray(24);
    visuals.selection.bg_fill = ui::Color32::from_rgb(0, 64, 160);
    visuals.selection.stroke = ui::Stroke::new(3.0, yellow);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.bg_fill = ui::Color32::BLACK;
        widget.weak_bg_fill = ui::Color32::BLACK;
        widget.fg_stroke = ui::Stroke::new(widget.fg_stroke.width.max(1.5), white);
        widget.bg_stroke = ui::Stroke::new(widget.bg_stroke.width.max(1.5), white);
    }
    visuals.widgets.hovered.bg_stroke = ui::Stroke::new(2.0, yellow);
    visuals.widgets.active.bg_stroke = ui::Stroke::new(3.0, yellow);
    visuals
}

impl DesktopShell {
    pub(in crate::desktop) fn configure_comfort(
        &mut self,
        store: Result<Option<ComfortStore>, String>,
    ) {
        let loaded = store.and_then(|store| {
            self.comfort_store = store;
            let Some(store) = &self.comfort_store else {
                return Ok(None);
            };
            self.user_storage_allowed(store.directory())?;
            store.load()
        });
        match loaded {
            Ok(Some(saved)) => match self.comfort.changed(saved) {
                Ok(comfort) => {
                    self.comfort = comfort;
                    self.text_scale = f32::from(comfort.text_percent) / 100.0;
                }
                Err(error) => self.set_display_message(error),
            },
            Ok(None) => {}
            Err(error) => self.set_display_message(format!(
                "Comfort choices not loaded: {error}. Defaults retained."
            )),
        }
    }

    /// Save first; only a stored (or storage-free) choice is adopted.
    pub(in crate::desktop) fn apply_comfort(&mut self, next: Comfort) -> Result<(), String> {
        let next = self.comfort.changed(next)?;
        if let Some(store) = &self.comfort_store {
            self.user_storage_allowed(store.directory())?;
            store.save(next)?;
        }
        self.comfort = next;
        self.text_scale = f32::from(next.text_percent) / 100.0;
        Ok(())
    }

    /// Every frame: publish the choices and the modern text size.
    pub(in crate::desktop) fn publish_comfort(&self, ctx: &ui::Context) {
        let percent = ((self.text_scale * 100.0).round() as u16).clamp(100, 200);
        Comfort {
            text_percent: percent,
            ..self.comfort
        }
        .publish(ctx);
        apply_text_scale(ctx, percent);
        apply_contrast(ctx, self.comfort.high_contrast);
    }

    /// The "Comfort and accessibility" section of the Display settings page.
    pub(in crate::desktop) fn comfort_settings(&mut self, ui: &mut ui::Ui) {
        let mut next = self.comfort;
        next.text_percent = ((self.text_scale * 100.0).round() as u16).clamp(100, 200);
        ui.separator();
        ui.label("Comfort and accessibility");
        for (value, label) in [
            (
                &mut next.reduced_motion,
                "Reduced motion (no camera shake or glide)",
            ),
            (
                &mut next.reduce_flashing,
                "Reduce flashing (steady clock, banners and mines; no whiteouts)",
            ),
            (
                &mut next.captions,
                "Show sound and match captions during play",
            ),
            (&mut next.smooth_motion, "Smooth motion"),
            (&mut next.follow_action, "Follow action with the camera"),
            (&mut next.high_contrast, "High contrast controls"),
        ] {
            let response = ui.checkbox(value, label);
            controls::focus(ui, &response);
        }
        ui.label("Text size");
        let combo = ui::ComboBox::from_label("Text size")
            .width(160.0)
            .selected_text(format!("{}%", next.text_percent))
            .show_ui(ui, |ui| {
                for percent in Comfort::TEXT_PERCENTS {
                    ui.selectable_value(&mut next.text_percent, percent, format!("{percent}%"));
                }
            });
        controls::focus(ui, &combo.response);
        ui.add(ui::Label::new(SCOPE).wrap());
        let current = Comfort {
            text_percent: ((self.text_scale * 100.0).round() as u16).clamp(100, 200),
            ..self.comfort
        };
        if next != current {
            let message = match self.apply_comfort(next) {
                Ok(()) if self.comfort_store.is_some() => "Comfort choices saved.".to_owned(),
                Ok(()) => "Comfort choices apply for this run.".to_owned(),
                Err(error) => {
                    format!("Comfort choices not applied: {error}. Current choices retained.")
                }
            };
            self.set_display_message(message);
        }
    }
}
