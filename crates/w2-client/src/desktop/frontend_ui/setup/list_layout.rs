//! Fixed source list geometry with explicit native-provider header allowance.
use super::*;

/// Dialog149 metadata owns original controls; older imports retain their
/// established pixel fallback. Runtime headings and native bitmap ink keep
/// their separate recovered roles.
pub(super) struct Dialog {
    pub layout: super::super::dialog_geometry::Layout,
    supplied: bool,
    origin: ui::Pos2,
}

impl Dialog {
    pub fn new(panel: &MenuPanel, origin: ui::Pos2) -> Self {
        Self {
            layout: super::super::dialog_geometry::Layout::new(
                panel,
                149,
                origin + ui::vec2(3.0, 25.0),
            ),
            supplied: panel.original_template(149).is_some(),
            origin,
        }
    }

    pub fn control(&self, id: u32) -> ui::Rect {
        let (units, pixels) = match id {
            1033 => ([13, 11, 185, 71], [23.0, 45.0, 276.0, 113.0]),
            1032 => ([9, 125, 349, 72], [17.0, 228.0, 524.0, 117.0]),
            1039 => ([218, 103, 86, 185], [330.0, 192.0, 131.0, 23.0]),
            1037 => ([314, 103, 93, 185], [478.0, 192.0, 133.0, 23.0]),
            1262 => ([211, 11, 196, 71], [324.0, 46.0, 286.0, 110.0]),
            1038 => ([12, 100, 77, 22], [23.0, 191.0, 112.0, 31.0]),
            1034 => ([113, 100, 77, 22], [175.0, 191.0, 112.0, 31.0]),
            1065 => ([9, 2, 194, 85], [17.0, 35.0, 289.0, 131.0]),
            1265 => ([207, 2, 204, 85], [315.0, 35.0, 303.0, 131.0]),
            1166 => ([310, 92, 101, 29], [473.0, 181.0, 143.0, 43.0]),
            1167 => ([214, 92, 94, 29], [325.0, 181.0, 141.0, 43.0]),
            1066 => ([364, 134, 47, 55], [550.0, 244.0, 70.0, 88.0]),
            1296 => ([14, 89, 77, 8], [25.0, 170.0, 111.0, 17.0]),
            1297 => ([114, 89, 77, 8], [175.0, 170.0, 115.0, 17.0]),
            1298 => ([92, 100, 16, 22], [142.0, 191.0, 31.0, 31.0]),
            1299 => ([193, 100, 16, 22], [295.0, 191.0, 23.0, 31.0]),
            _ => unreachable!("selected Setup149 control"),
        };
        if self.supplied {
            self.layout.control(id, units)
        } else {
            rect(self.origin, pixels[0], pixels[1], pixels[2], pixels[3])
        }
    }

    pub fn bounds(&self) -> ui::Rect {
        ui::Rect::from_min_size(
            self.origin + ui::vec2(3.0, 25.0),
            self.layout.size([419, 199]),
        )
    }

    pub fn combo_width(&self, id: u32) -> f32 {
        (self.closed(id).width() - if self.supplied { 0.0 } else { 2.0 }).max(1.0)
    }

    pub fn combo(
        &self,
        ui: &mut ui::Ui,
        id: u32,
        draw: impl FnOnce(&mut ui::Ui) -> ui::Response,
    ) -> ui::Response {
        if self.supplied {
            ui.add_sized(self.closed(id).size(), draw)
        } else {
            draw(ui)
        }
    }

    pub fn group(&self, id: u32) -> ui::Rect {
        let bounds = self.control(id);
        if self.supplied {
            ui::Rect::from_min_max(bounds.min + ui::vec2(0.0, 6.0), bounds.max)
        } else {
            bounds
        }
    }

    pub fn closed(&self, id: u32) -> ui::Rect {
        let bounds = self.control(id);
        if self.supplied {
            ui::Rect::from_min_size(
                bounds.min,
                ui::vec2(
                    bounds.width(),
                    super::super::dialog_geometry::rect(ui::Pos2::ZERO, [0, 0, 0, 14]).height(),
                ),
            )
        } else {
            bounds
        }
    }

    pub fn slider(&self, id: u32) -> ui::Rect {
        if self.supplied {
            self.control(id)
        } else {
            rect(
                self.origin,
                if id == 1038 { 31.0 } else { 182.0 },
                198.0,
                97.0,
                19.0,
            )
        }
    }

    pub fn roster_frame(&self) -> ui::Rect {
        let bounds = self.control(1033);
        if self.supplied {
            bounds
        } else {
            bounds.expand(1.0)
        }
    }

    pub fn terrain_ink(&self) -> ui::Rect {
        let bounds = self.control(1262);
        if self.supplied {
            bounds.shrink(2.0)
        } else {
            bounds
        }
    }

    pub fn terrain_frame(&self) -> ui::Rect {
        let bounds = self.control(1262);
        if self.supplied {
            bounds
        } else {
            bounds.expand(2.0)
        }
    }

    pub fn library(&self) -> ui::Rect {
        let bounds = self.control(1032);
        ui::Rect::from_min_max(
            bounds.min + ui::vec2(5.0, 4.0),
            bounds.max - ui::vec2(5.0, 4.0),
        )
    }

    pub fn go_ink(&self) -> ui::Rect {
        ui::Rect::from_min_size(self.control(1066).min, ui::vec2(70.0, 88.0))
    }

    pub fn slider_style(&self, ui: &mut ui::Ui, id: u32) {
        if self.supplied {
            let size = self.control(id).size();
            ui.spacing_mut().slider_width = size.x;
            ui.spacing_mut().interact_size.y = size.y;
        } else {
            ui.spacing_mut().slider_width = 95.0;
        }
    }
}

pub(super) struct Columns {
    pub widths: [f32; 8],
}

impl Columns {
    pub fn new(ui: &ui::Ui, available: f32) -> Self {
        // Captured native list starts with a146px name column, six50px
        // statistic columns and a68px final column. Preserve those targets.
        // A substitute provider may need more room for a complete header;
        // borrow that room from names, never squeeze its glyph advances.
        let mut widths: [f32; 8] = [146.0, 50.0, 50.0, 50.0, 50.0, 50.0, 50.0, 68.0];
        for (index, column) in crate::team_library::TeamRankingColumn::ALL
            .iter()
            .enumerate()
            .skip(1)
        {
            let text = ui.painter().layout_no_wrap(
                column.label().to_owned(),
                controls::font_roles::current(ui),
                ui::Color32::BLACK,
            );
            widths[index] = widths[index].max(text.size().x.ceil() + 8.0);
        }
        widths[0] = (available - widths[1..].iter().sum::<f32>()).max(96.0);
        Self { widths }
    }

    pub fn total(&self) -> f32 {
        self.widths.iter().sum()
    }

    pub fn rect(&self, origin: ui::Pos2, column: usize, height: f32) -> ui::Rect {
        let x = self.widths[..column].iter().sum::<f32>();
        ui::Rect::from_min_size(
            origin + ui::vec2(x, 0.0),
            ui::vec2(self.widths[column], height),
        )
    }
}

pub(super) fn header(
    ui: &mut ui::Ui,
    bounds: ui::Rect,
    column: crate::team_library::TeamRankingColumn,
    selected: bool,
) -> ui::Response {
    let response = ui.interact(
        bounds,
        ui.id().with(("team169-heading", column.label())),
        ui::Sense::click(),
    );
    response.widget_info(|| {
        ui::WidgetInfo::labeled(
            ui::WidgetType::Button,
            response.enabled(),
            format!("Sort available teams by {}", column.label()),
        )
    });
    controls::selection_semantics(ui, &response, selected, true);
    let font = controls::font_roles::current(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(column.label().to_owned(), font, ui::Color32::BLACK);
    ui.painter()
        .with_clip_rect(bounds.intersect(ui.clip_rect()))
        .galley(bounds.min + ui::vec2(4.0, 3.0), galley, ui::Color32::BLACK);
    ui.painter().line_segment(
        [bounds.right_top(), bounds.right_bottom()],
        ui::Stroke::new(1.0, ui::Color32::from_rgb(128, 128, 128)),
    );
    controls::focus(ui, &response);
    response.on_hover_text(column.label())
}

pub(super) fn team_row(
    ui: &mut ui::Ui,
    bounds: ui::Rect,
    identity: impl std::hash::Hash,
    name: &str,
    selected: bool,
    enabled: bool,
    icon: Option<(&ui::TextureHandle, u8)>,
) -> ui::Response {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.interact(bounds, ui.id().with(identity), ui::Sense::click())
        })
        .inner;
    let painter = ui
        .painter()
        .with_clip_rect(bounds.intersect(ui.clip_rect()));
    let selection = controls::classic_selection(ui);
    if selected {
        painter.rect_filled(bounds, 0.0, selection.bg_fill);
    }
    let text_x = if let Some((icon, frame)) = icon {
        paint_icon(
            &painter,
            icon,
            frame,
            ui::pos2(bounds.left() + 2.0, bounds.center().y - 8.0),
        );
        36.0
    } else {
        4.0
    };
    let ink = if selected {
        selection.stroke.color
    } else {
        ui::Color32::BLACK
    };
    let text = painter.layout_no_wrap(name.to_owned(), controls::font_roles::current(ui), ink);
    painter.galley(
        ui::pos2(
            bounds.left() + text_x,
            bounds.center().y - text.size().y / 2.0,
        ),
        text,
        ink,
    );
    controls::focus(ui, &response);
    response.on_hover_text(name)
}

pub(super) fn paint_icon(
    painter: &ui::Painter,
    texture: &ui::TextureHandle,
    frame: u8,
    position: ui::Pos2,
) {
    if frame >= 5 {
        return;
    }
    let left = f32::from(frame) / 5.0;
    painter.image(
        texture.id(),
        ui::Rect::from_min_size(position.floor(), ui::vec2(32.0, 16.0)),
        ui::Rect::from_min_max(ui::pos2(left, 0.0), ui::pos2(left + 0.2, 1.0)),
        ui::Color32::WHITE,
    );
}

pub(super) fn history_row(
    ui: &mut ui::Ui,
    origin: ui::Pos2,
    columns: &Columns,
    name: &str,
    history: crate::team_library::TeamCompetitionHistory,
) {
    for (i, (column, value)) in crate::team_library::TeamRankingColumn::ALL[1..]
        .iter()
        .zip(history.columns())
        .enumerate()
    {
        let bounds = columns.rect(origin, i + 1, 17.0);
        let text = crate::desktop::team_editor::rankings::history_text(value, history.played);
        let response = controls::label(ui, bounds, &text);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(format!("Saved team {name}: {}", column.label()));
            node.set_value(text.clone());
            node.set_description("Read-only saved competition history. Credits remain owned by accepted result transactions.");
        });
    }
}
