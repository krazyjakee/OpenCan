//! Geometry of the pinned 96-DPI MS Sans Serif 8 dialog baseline.
//!
//! The cached 424x265-DU outer client is636x431 source pixels. Independently,
//! dialog131's321x173 client is482x281 and its[5,11,74,14] name edit
//! is[8,18,111,23] in the native capture. Both bind base units6x13.
//! This selects source control rectangles; it does not scale font advances,
//! assert GDI raster parity or replace the host's integer UI scale policy.
use w2_ui as ui;

fn mul_div(value: i32, numerator: i64, denominator: i64) -> f32 {
    let product = i64::from(value) * numerator;
    let magnitude = (product.abs() + denominator / 2) / denominator;
    (if product < 0 { -magnitude } else { magnitude }) as f32
}

pub(in crate::desktop) fn rect(origin: ui::Pos2, units: [i32; 4]) -> ui::Rect {
    ui::Rect::from_min_size(
        origin + ui::vec2(mul_div(units[0], 6, 4), mul_div(units[1], 13, 8)),
        ui::vec2(mul_div(units[2], 6, 4), mul_div(units[3], 13, 8)),
    )
}

/// A selected external template on the retained reference canvas. Fallback
/// rectangles are pinned source declarations for older data-only imports;
/// they are never scaled from the current text size or guessed from labels.
pub(in crate::desktop) struct Layout {
    template: Option<crate::frontend_menu::DialogTemplate>,
    origin: ui::Pos2,
    bindings: std::cell::RefCell<Vec<(u32, ui::Id)>>,
}

impl Layout {
    pub(in crate::desktop) fn new(panel: &super::MenuPanel, id: u16, origin: ui::Pos2) -> Self {
        Self::from_template(panel.original_template(id), origin)
    }

    /// Other original executables have independent resource identifiers.
    /// Borrow their checked metadata without aliasing frontend dialog IDs.
    pub(in crate::desktop) fn from_template(
        template: Option<&crate::frontend_menu::DialogTemplate>,
        origin: ui::Pos2,
    ) -> Self {
        Self {
            template: template.cloned(),
            origin,
            bindings: Default::default(),
        }
    }
    pub(in crate::desktop) fn size(&self, fallback: [i32; 2]) -> ui::Vec2 {
        let [width, height] = self.template.as_ref().map_or(fallback, |template| {
            [
                i32::from(template.bounds.width),
                i32::from(template.bounds.height),
            ]
        });
        rect(ui::Pos2::ZERO, [0, 0, width, height]).size()
    }
    pub(in crate::desktop) fn control(&self, id: u32, fallback: [i32; 4]) -> ui::Rect {
        let units = self
            .template
            .as_ref()
            .and_then(|template| template.controls.get(&id))
            .map_or(fallback, |r| {
                [
                    i32::from(r.x),
                    i32::from(r.y),
                    i32::from(r.width),
                    i32::from(r.height),
                ]
            });
        rect(self.origin, units)
    }
    /// A COMBOBOX's resource height includes its popup. The closed face uses
    /// the recovered14-DU height, while its popup keeps its own bounded owner.
    pub(in crate::desktop) fn closed_control(
        &self,
        id: u32,
        fallback: [i32; 4],
        height: i32,
    ) -> ui::Rect {
        let area = self.control(id, fallback);
        ui::Rect::from_min_size(
            area.min,
            ui::vec2(
                area.width(),
                rect(ui::Pos2::ZERO, [0, 0, 0, height]).height(),
            ),
        )
    }
    pub(in crate::desktop) fn item(&self, index: usize, fallback: [i32; 4]) -> ui::Rect {
        let units = self
            .template
            .as_ref()
            .and_then(|template| template.ordered_controls.get(index))
            .map_or(fallback, |control| {
                let r = control.bounds;
                [
                    i32::from(r.x),
                    i32::from(r.y),
                    i32::from(r.width),
                    i32::from(r.height),
                ]
            });
        rect(self.origin, units)
    }
    pub(in crate::desktop) fn apply_font(&self, ui: &mut ui::Ui) {
        super::controls::font_roles::template_font(
            ui,
            self.template
                .as_ref()
                .and_then(|template| template.font.as_ref()),
        );
        super::controls::classic_style(ui);
    }
    pub(in crate::desktop) fn track(&self, control: u32, response: &ui::Response) {
        if response.enabled() && response.sense.focusable {
            self.bindings.borrow_mut().push((control, response.id));
        }
    }
    pub(in crate::desktop) fn capture<R>(
        &self,
        ui: &mut ui::Ui,
        control: u32,
        draw: impl FnOnce(&mut ui::Ui) -> R,
    ) -> R {
        let before = ui.ctx().declared_focus_ids();
        let result = draw(ui);
        self.bindings.borrow_mut().extend(
            ui.ctx()
                .declared_focus_ids()
                .into_iter()
                .filter(|id| !before.contains(id))
                .map(|id| (control, id)),
        );
        result
    }
    pub(in crate::desktop) fn at<R>(
        &self,
        ui: &mut ui::Ui,
        control: u32,
        fallback: [i32; 4],
        draw: impl FnOnce(&mut ui::Ui) -> R,
    ) -> R {
        let area = self.control(control, fallback);
        self.capture(ui, control, |ui| {
            super::controls::at(ui, area, ("dialog-template-control", control), |ui| {
                ui.spacing_mut().interact_size.y = area.height();
                ui.spacing_mut().button_padding.y = 0.0;
                draw(ui)
            })
        })
    }
    pub(in crate::desktop) fn finish(&self, ui: &ui::Ui) {
        let Some(template) = &self.template else {
            return;
        };
        let mut bindings = self.bindings.borrow().clone();
        // Existing portable list children remain contiguous and in row order.
        // Accessible extra stops use source item order even when the original
        // control omitted WS_TABSTOP; the native flag is retained in metadata.
        bindings.sort_by_key(|(control, _)| {
            template
                .ordered_controls
                .iter()
                .position(|item| item.id == *control)
                .unwrap_or(usize::MAX)
        });
        ui.ctx()
            .order_focus_group(&bindings.into_iter().map(|(_, id)| id).collect::<Vec<_>>());
    }
    pub(in crate::desktop) fn default_button(&self) -> Option<u32> {
        self.template
            .as_ref()
            .and_then(|template| template.default_button())
    }
    pub(in crate::desktop) fn cancel_button(&self) -> Option<u32> {
        self.template
            .as_ref()
            .and_then(|template| template.cancel_button())
    }
}
