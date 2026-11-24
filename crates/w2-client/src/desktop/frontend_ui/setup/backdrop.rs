//! Read-only Setup backdrop painting (for the inset team dialog) and idle
//! System-font footer.

use super::*;

impl DesktopShell {
    /// Draw the bold "Player roster" and "Selected terrain" group frames shared
    /// by the interactive Setup page and the read-only inset backdrop.
    pub(super) fn paint_setup_roster_and_terrain_groups(
        &self,
        ui: &mut ui::Ui,
        geometry: &list_layout::Dialog,
    ) {
        controls::group_with_font(
            ui,
            geometry.group(1065),
            self.menu_panel
                .original_string(39)
                .unwrap_or("Player roster"),
            controls::font_roles::setup_heading_font_id(),
        );
        controls::group_with_font(
            ui,
            geometry.group(1265),
            self.menu_panel
                .original_string(162)
                .unwrap_or("Selected terrain"),
            controls::font_roles::setup_heading_font_id(),
        );
    }

    /// Read-only retained Setup backdrop for the original inset team form.
    /// No widgets, preparation, input dispatch, worker activity or draft writes.
    pub(in crate::desktop) fn paint_setup_editor_backdrop(
        &self,
        ui: &mut ui::Ui,
        origin: ui::Pos2,
    ) {
        self.menu_panel
            .image(ui.painter(), 227, origin + ui::vec2(0.0, -23.0));
        self.menu_panel
            .image(ui.painter(), 248, origin + ui::vec2(3.0, 5.0));
        let geometry = list_layout::Dialog::new(&self.menu_panel, origin);
        ui.scope(|ui| {
            geometry.layout.apply_font(ui);
            let ink = ui::Color32::BLACK;
            let font = controls::font_roles::current(ui);
            for (caption, x, width) in controls::EDITOR_TABS {
                let bounds = rect(origin, x, controls::TAB_Y, width, controls::TAB_HEIGHT);
                if caption == "Game controls" {
                    // Setup is the original Game controls property page.
                    controls::checked_face(ui, bounds.shrink(0.5));
                } else {
                    controls::bevel(
                        ui.painter(),
                        bounds.shrink(0.5),
                        false,
                        Some(controls::GRAY),
                    );
                }
                ui.painter().text(
                    bounds.center(),
                    ui::Align2::CENTER_CENTER,
                    if caption == "Game controls" {
                        self.menu_panel.original_string(161).unwrap_or(caption)
                    } else {
                        caption
                    },
                    // Every Setup tab caption uses the observed bold role.
                    controls::font_roles::setup_heading_font_id(),
                    ink,
                );
            }
            self.menu_panel
                .image(ui.painter(), 451, origin + ui::vec2(554.0, 0.0));
            self.paint_setup_roster_and_terrain_groups(ui, &geometry);
            let roster = geometry.control(1033);
            controls::bevel(
                ui.painter(),
                geometry.roster_frame(),
                true,
                Some(ui::Color32::WHITE),
            );
            let teams = self.original_setup_teams();
            for (row, (_, name, _, cpu)) in teams
                .iter()
                .filter(|(_, _, selected, _)| *selected)
                .enumerate()
            {
                let y = roster.top() + 2.0 + row as f32 * 17.0;
                let painter = ui
                    .painter()
                    .with_clip_rect(roster.intersect(ui.clip_rect()));
                if let Some((icon, frame)) =
                    self.menu_panel
                        .original_icon_texture(244)
                        .and_then(|texture| {
                            crate::desktop::team_editor::rankings::controller_icon(*cpu)
                                .map(|frame| (texture, frame))
                        })
                {
                    list_layout::paint_icon(
                        &painter,
                        icon,
                        frame,
                        ui::pos2(roster.left() + 2.0, y),
                    );
                }
                painter.text(
                    ui::pos2(roster.left() + 36.0, y),
                    ui::Align2::LEFT_TOP,
                    name,
                    font.clone(),
                    ink,
                );
            }
            let terrain = geometry.terrain_ink();
            controls::bevel(
                ui.painter(),
                geometry.terrain_frame(),
                true,
                Some(ui::Color32::from_rgb(0, 160, 240)),
            );
            if let Some(texture) = &self.scene_texture {
                ui.painter().image(
                    texture.id(),
                    terrain,
                    ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                    ui::Color32::WHITE,
                );
            }
            // Statics 1296/1297 are SS_CENTER in dialog 149.
            for (caption, id) in [
                (
                    self.menu_panel
                        .original_string(360)
                        .unwrap_or("Worms in team"),
                    1296,
                ),
                (
                    self.menu_panel
                        .original_string(361)
                        .unwrap_or("Victories required"),
                    1297,
                ),
            ] {
                let font = controls::font_roles::setup_heading_font_id();
                let text_width = ui
                    .painter()
                    .layout_no_wrap(caption.to_owned(), font.clone(), ink)
                    .size()
                    .x;
                let bounds = geometry.control(id);
                let left = ((bounds.left() + bounds.right() - text_width) * 0.5).floor();
                ui.painter().text(
                    ui::pos2(left, bounds.top()),
                    ui::Align2::LEFT_TOP,
                    caption,
                    font,
                    ink,
                );
            }
            for (group, control, title, selection, current) in [
                (
                    // Dialog 149 control 1167: x 214, cx 94 dialog units.
                    1167,
                    1039,
                    "Weapon scheme",
                    &self.menu_panel.setup.weapons,
                    self.shell.app().draft().weapons,
                ),
                (
                    1166,
                    1037,
                    "Option scheme",
                    &self.menu_panel.setup.options,
                    self.shell.app().draft().options,
                ),
            ] {
                controls::group_with_font(
                    ui,
                    geometry.group(group),
                    self.menu_panel
                        .original_string(if title == "Weapon scheme" { 139 } else { 101 })
                        .unwrap_or(title),
                    controls::font_roles::setup_heading_font_id(),
                );
                let bounds = geometry.closed(control);
                controls::bevel(
                    ui.painter(),
                    bounds.shrink(0.5),
                    true,
                    Some(ui::Color32::WHITE),
                );
                let value = scheme_label(selection, current);
                ui.painter()
                    .with_clip_rect(bounds.shrink(3.0).intersect(ui.clip_rect()))
                    .text(
                        bounds.left_center() + ui::vec2(4.0, 0.0),
                        ui::Align2::LEFT_CENTER,
                        value,
                        font.clone(),
                        ink,
                    );
            }
            let library = geometry.library();
            controls::bevel(
                ui.painter(),
                ui::Rect::from_min_max(
                    library.min - ui::vec2(5.0, 4.0),
                    library.max + ui::vec2(5.0, 4.0),
                ),
                true,
                Some(ui::Color32::WHITE),
            );
            let painter = ui
                .painter()
                .with_clip_rect(library.intersect(ui.clip_rect()));
            painter.text(
                library.min + ui::vec2(4.0, 1.0),
                ui::Align2::LEFT_TOP,
                "Team name",
                font.clone(),
                ink,
            );
            if let Some(icon) = self.menu_panel.original_icon_texture(244) {
                list_layout::paint_icon(&painter, icon, 4, library.min + ui::vec2(2.0, 18.0));
            }
            painter.text(
                library.min + ui::vec2(36.0, 20.0),
                ui::Align2::LEFT_TOP,
                "Create new team",
                font.clone(),
                ink,
            );
            for (i, (_, name, _, cpu)) in teams.iter().take(4).enumerate() {
                let position = library.min + ui::vec2(4.0, 35.0 + i as f32 * 17.0);
                if let Some((icon, frame)) =
                    self.menu_panel
                        .original_icon_texture(244)
                        .and_then(|texture| {
                            crate::desktop::team_editor::rankings::controller_icon(*cpu)
                                .map(|frame| (texture, frame))
                        })
                {
                    list_layout::paint_icon(&painter, icon, frame, position - ui::vec2(2.0, 0.0));
                }
                painter.text(
                    position + ui::vec2(32.0, 2.0),
                    ui::Align2::LEFT_TOP,
                    name,
                    font.clone(),
                    ink,
                );
            }
            self.menu_panel.image(
                ui.painter(),
                if self.original_setup_mission_team_index().is_some() {
                    238
                } else {
                    235
                },
                geometry.go_ink().min,
            );
        });
    }

    /// Static 1003's dialog units (79,228)+(325,30) map to the pixels
    /// (119,371)-(606,419). DrawText centres each line in whole pixels and steps one
    /// System cell (16 px) per line, so the empty middle line leaves 32 px.
    pub(super) fn original_setup_footer(
        &self,
        ui: &mut ui::Ui,
        origin: ui::Pos2,
        text: &str,
        keyboard: &str,
    ) {
        const CELL: f32 = 16.0;
        let font = controls::font_roles::setup_footer_font_id();
        let mut status = None;
        for (index, line) in text.lines().enumerate().take(3) {
            if line.is_empty() {
                continue;
            }
            let response = controls::centred_label_with_font(
                ui,
                rect(origin, 119.0, 371.0 + index as f32 * CELL, 487.0, CELL),
                line,
                font.clone(),
            );
            status.get_or_insert(response.id);
        }
        if let Some(id) = status {
            let label = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let description = keyboard.to_owned();
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
                node.set_label(label);
                node.set_description(description);
            });
        }
    }
}
