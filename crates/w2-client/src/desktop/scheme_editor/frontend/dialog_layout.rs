//! Dialog102/155/200 geometry at the pinned MS Sans Serif 8 reference units.
//! The page inset and compact list client are corroborated by the retained
//! 636x431 weapon-editor capture. Native glyph rasterization is a separate gate.
use super::*;
use crate::desktop::frontend_ui::dialog_geometry;

pub(super) fn tools_rect(origin: ui::Pos2) -> ui::Rect {
    // Outside the original431px canvas; at640x480 this is y455..477.
    rect(origin, 0.0, 431.0, 636.0, 22.0)
}

pub(super) fn preset_rect(
    panel: &crate::desktop::frontend_ui::MenuPanel,
    origin: ui::Pos2,
    kind: SchemeKind,
    part: usize,
) -> ui::Rect {
    // COMBOBOX template heights include their dropdown. Only the closed
    // control uses14DU here; the existing popup retains its own bounded owner.
    let units = match kind {
        SchemeKind::Options => [
            [11, 169, 122, 8],
            [11, 181, 124, 14],
            [144, 181, 87, 14],
            [234, 181, 87, 14],
            [324, 181, 87, 14],
        ],
        SchemeKind::Weapons => [
            [13, 168, 126, 8],
            [13, 181, 126, 14],
            [150, 180, 80, 14],
            [236, 180, 80, 14],
            [322, 180, 80, 14],
        ],
    };
    let (dialog, ids) = match kind {
        SchemeKind::Options => (155, [2243, 2121, 2120, 2102, 2235]),
        SchemeKind::Weapons => (200, [1300, 1266, 1002, 1003, 1267]),
    };
    let layout = dialog_geometry::Layout::new(panel, dialog, origin + ui::vec2(3.0, 25.0));
    if part == 1 {
        layout.closed_control(ids[part], units[part], 14)
    } else {
        layout.control(ids[part], units[part])
    }
}

pub(super) fn group(ui: &mut ui::Ui, area: ui::Rect, title: &str) {
    // A native GroupBox's external top includes its12px caption band;
    // the horizontal rule runs six source pixels below that external top.
    let border = ui::Rect::from_min_max(area.min + ui::vec2(0.0, 6.0), area.max);
    controls::bevel(ui.painter(), border.shrink(1.0), true, None);
    let galley = ui.painter().layout_no_wrap(
        title.to_owned(),
        controls::font_roles::current(ui),
        ui::Color32::BLACK,
    );
    // Native group captions begin at the left inset, not at the box centre.
    let caption = ui::Rect::from_min_size(
        ui::pos2(area.left() + 7.0, border.top() - galley.size().y / 2.0),
        galley.size() + ui::vec2(6.0, 0.0),
    );
    ui.painter().rect_filled(caption, 0.0, controls::GRAY);
    controls::label(ui, caption, title);
}

pub(super) fn weapon_row(ui: &mut ui::Ui, row: usize, label: &str, selected: bool) -> ui::Response {
    let (area, _) = ui.allocate_exact_size(
        ui::vec2((ui.available_width() - 16.0).max(1.0), 13.0),
        ui::Sense::hover(),
    );
    //The caller owns one enabled scope for the whole list, so each row stays
    //a direct child of the Weapons ListBox; a per-row scope would interpose
    //a generic container between the list and its options.
    let response = ui.interact(area, ui.id().with(("weapon-row", row)), ui::Sense::click());
    let visuals = ui.visuals();
    if selected {
        ui.painter()
            .rect_filled(area, 0.0, visuals.selection.bg_fill);
    }
    let ink = if selected {
        visuals.selection.stroke.color
    } else if response.enabled() {
        ui::Color32::BLACK
    } else {
        visuals.widgets.noninteractive.fg_stroke.color
    };
    let galley = ui::WidgetText::from(ui::RichText::new(label).color(ink)).into_galley(
        ui,
        Some(ui::TextWrapMode::Truncate),
        (area.width() - 4.0).max(0.0),
        ui::TextStyle::Body,
    );
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .galley(
            ui::pos2(area.left() + 2.0, area.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
    response.widget_info(|| controls::selected_info(label, &response, selected));
    controls::selection_semantics(ui, &response, selected, false);
    controls::selection_focus(ui, &response, selected);
    response.on_hover_text(label).on_disabled_hover_text(label)
}

#[derive(Clone, Copy)]
struct PendingTab {
    kind: SchemeKind,
    target: EditorKind,
}

impl DesktopShell {
    pub(super) fn request_scheme_tab(
        &mut self,
        ctx: &ui::Context,
        kind: SchemeKind,
        target: EditorKind,
    ) {
        ctx.data_mut(|data| {
            data.insert_temp(
                ui::Id::new("scheme-tab-continuation"),
                PendingTab { kind, target },
            )
        });
        // Existing Apply/Discard/Continue is the sole dirty transaction owner.
        self.request_back();
    }

    pub(super) fn finish_scheme_tab(&mut self, ctx: &ui::Context, kind: SchemeKind) {
        let key = ui::Id::new("scheme-tab-continuation");
        let pending = ctx.data_mut(|data| data.get_temp::<PendingTab>(key));
        let Some(pending) = pending else {
            return;
        };
        if pending.kind != kind {
            ctx.data_mut(|data| data.remove::<PendingTab>(key));
            return;
        }
        if self.shell.view() == View::Setup {
            ctx.data_mut(|data| data.remove::<PendingTab>(key));
            self.open_frontend_editor(pending.target);
        } else if !self.scheme_panel.option_prompt && self.weapon_back.is_none() {
            // Continue editing, a rejected return, or a different navigation
            // cancels this intent. It can never activate on an unrelated visit.
            ctx.data_mut(|data| data.remove::<PendingTab>(key));
        }
    }
}
