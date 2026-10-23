//! Dialog149's original local-setup composition over the existing retained owners.

use super::*;
use crate::scheme_library::SchemeKind;
use w2_app::ProfileId;
mod list_layout;
// The battle setup remembered between launches.
pub(in crate::desktop) mod memory;
// The modern Play screen's view of this Setup.
pub(in crate::desktop) mod modern;

#[derive(Default)]
pub(super) struct SetupPanel {
    message: String,
    advanced: bool,
    preview_requested: Option<String>,
    options: Option<(ProfileId, String)>,
    weapons: Option<(ProfileId, String)>,
    scheme_paths: [Vec<String>; 2],
    paths_indexed: bool,
    restore_more: bool,
    resume_advanced: bool,
    pending_scheme: bool,
    pending_terrain: bool,
    quick_terrain: bool,
    return_team_focus: Option<Option<usize>>,
    pending_team: bool,
    advanced_from_controls: bool,
    restore_controls: bool,
    memory: memory::PlayMemory,
}

impl SetupPanel {
    pub(super) fn source_changed(&mut self) {
        self.scheme_paths = Default::default();
        self.paths_indexed = false;
        self.preview_requested = None;
        self.options = None;
        self.weapons = None;
        self.pending_scheme = false;
        self.pending_terrain = false;
        self.quick_terrain = false;
        self.pending_team = false;
    }

    fn index_paths(&mut self, source: Option<&NativeDirectory>) {
        if self.paths_indexed {
            return;
        }
        let Some(source) = source else {
            return;
        };
        for info in source.files() {
            let name = info.path.to_ascii_lowercase();
            let index = if name.starts_with("options/") && name.ends_with(".opt") {
                0
            } else if name.starts_with("weapons/") && name.ends_with(".wep") {
                1
            } else {
                continue;
            };
            self.scheme_paths[index].push(info.path.clone());
        }
        for paths in &mut self.scheme_paths {
            paths.sort_by_key(|path| path.to_ascii_lowercase());
        }
        self.paths_indexed = true;
    }
}

fn rect(origin: ui::Pos2, x: f32, y: f32, width: f32, height: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(width, height))
}

fn scheme_label(selection: &Option<(ProfileId, String)>, current: Option<ProfileId>) -> String {
    match (selection, current) {
        (Some((id, path)), Some(current)) if *id == current => Path::new(path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        (_, Some(_)) => "Custom".to_owned(),
        _ => "Choose a scheme".to_owned(),
    }
}

impl DesktopShell {
    pub(in crate::desktop) fn request_quick_terrain(&mut self) {
        self.menu_panel.setup.quick_terrain = true;
    }

    pub(in crate::desktop) fn maintain_quick_terrain(&mut self) {
        if !self.menu_panel.setup.quick_terrain
            || self.shell.view() != View::Setup
            || self.worker.busy()
            || self.quick_start.requested_teams.is_some()
        {
            return;
        }
        self.menu_panel.setup.quick_terrain = false;
        let result =
            Self::terrain_frontend_factor().and_then(|factor| self.reset_quick_terrain(factor));
        match result {
            Ok(()) => self.menu_panel.setup.pending_terrain = true,
            Err(error) => self.menu_panel.setup.message = error,
        }
    }

    /// Project the terrain owner's completed transaction before optional audio
    /// can take the now-idle worker. Setup retains its own readable result.
    pub(in crate::desktop) fn finish_original_setup_terrain_request(&mut self) {
        if self.menu_panel.setup.pending_terrain
            && !self.worker.busy()
            && !self.terrain_setup_regeneration_active()
        {
            self.menu_panel.setup.pending_terrain = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
    }

    pub(in crate::desktop) fn frontend_scheme_paths(&mut self, kind: SchemeKind) -> Vec<String> {
        self.menu_panel.setup.index_paths(self.source.as_deref());
        self.menu_panel.setup.scheme_paths[if kind == SchemeKind::Options { 0 } else { 1 }].clone()
    }
    pub(in crate::desktop) fn remember_frontend_scheme(&mut self, kind: SchemeKind, path: &str) {
        let (current, destination) = match kind {
            SchemeKind::Options => (
                self.shell.app().draft().options,
                &mut self.menu_panel.setup.options,
            ),
            SchemeKind::Weapons => (
                self.shell.app().draft().weapons,
                &mut self.menu_panel.setup.weapons,
            ),
        };
        if let Some(current) = current {
            *destination = Some((current, path.to_owned()));
            self.menu_panel.setup.pending_scheme = false;
            self.menu_panel.setup.message =
                "Selected scheme imported. Other setup choices retained.".to_owned();
        }
    }

    pub(in crate::desktop) fn open_frontend_editor(&mut self, kind: EditorKind) {
        if self.shell.open_editor(kind).is_err() {
            return;
        }
        match kind {
            EditorKind::Options | EditorKind::Weapons => self.open_scheme_editor(kind),
            EditorKind::Teams => {
                self.open_team_editor();
                self.install_team_bank_picker(crate::desktop::bank_editor::draw_picker);
            }
            EditorKind::SoundBanks => self.open_bank_editor(),
            EditorKind::Terrain => self.open_terrain_editor(),
        }
    }

    pub(in crate::desktop) fn original_setup_back(&mut self) -> bool {
        self.menu_panel.setup.quick_terrain = false;
        if self.terrain_setup_regeneration_active() {
            self.cancel_setup_terrain_regeneration();
            return true;
        }
        if self.shell.view() != View::Setup || self.menu_panel.original_texture(248).is_none() {
            return false;
        }
        if self.menu_panel.setup.advanced {
            self.menu_panel.setup.advanced = false;
            self.menu_panel.setup.restore_more = !self.menu_panel.setup.advanced_from_controls;
            self.menu_panel.setup.restore_controls = self.menu_panel.setup.advanced_from_controls;
            return true;
        }
        self.menu_panel.setup.pending_scheme = false;
        self.menu_panel.setup.pending_team = false;
        self.cancel_original_team_request();
        self.back();
        if self.shell.view() == View::Play {
            self.back();
        }
        true
    }

    pub(in crate::desktop) fn original_setup(&mut self, ui: &mut ui::Ui) -> bool {
        if self.menu_panel.original_texture(248).is_none() {
            return false;
        }
        self.finish_original_team_request();
        if self.menu_panel.setup.pending_team && !self.worker.busy() {
            self.menu_panel.setup.pending_team = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        if self.shell.view() != View::Setup {
            return false;
        }
        if self.menu_panel.setup.pending_scheme && !self.worker.busy() {
            self.menu_panel.setup.pending_scheme = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        self.menu_panel.setup.index_paths(self.source.as_deref());
        if std::mem::take(&mut self.menu_panel.setup.resume_advanced) {
            self.menu_panel.setup.advanced = true;
        }
        self.prepare_initial_team_setup();
        self.maintain_play_setup();
        if self.quick_start.enabled {
            self.maintain_quick_start();
        }
        self.maintain_quick_terrain();
        let banks_ready = self.ensure_bank_audio_loaded();
        if self.scene.is_none()
            && !self.worker.busy()
            && self.source.is_some()
            && self.menu_panel.setup.preview_requested.as_deref()
                != Some(self.scene_landscape_path.as_str())
        {
            self.menu_panel.setup.preview_requested = Some(self.scene_landscape_path.clone());
            self.load_scene();
        }
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (space, _) =
                            ui.allocate_exact_size(viewport.max(MENU_SIZE), ui::Sense::hover());
                        let origin = ui::pos2(
                            (space.center().x - MENU_SIZE.x / 2.0).floor(),
                            (space.center().y - MENU_SIZE.y / 2.0).floor(),
                        );
                        let area = ui::Rect::from_min_size(origin, MENU_SIZE);
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        controls::at(ui, area, "original-local-setup", |ui| {
                            self.original_setup_contents(ui, origin, banks_ready);
                        });
                    });
            });
        if self.menu_panel.setup.advanced {
            self.original_setup_advanced(ui.ctx());
        }
        true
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

    fn original_setup_contents(&mut self, ui: &mut ui::Ui, origin: ui::Pos2, banks_ready: bool) {
        if self.menu_panel.setup.advanced {
            ui.disable();
        }
        self.menu_panel
            .image(ui.painter(), 227, origin + ui::vec2(0.0, -23.0));
        self.menu_panel
            .image(ui.painter(), 248, origin + ui::vec2(3.0, 5.0));
        let mut help = None;
        for (index, ((label, x, width), kind)) in controls::EDITOR_TABS
            .into_iter()
            .zip([
                None,
                Some(EditorKind::Options),
                Some(EditorKind::Weapons),
                Some(EditorKind::Terrain),
            ])
            .enumerate()
        {
            let restore = !self.menu_panel.setup.advanced
                && !self.worker.busy()
                && ((kind.is_some() && self.focus_editor == kind)
                    || (kind.is_none() && self.menu_panel.setup.restore_controls));
            let tab = rect(origin, x, controls::TAB_Y, width, controls::TAB_HEIGHT);
            // Setup is the original Game controls page: its tab shows checked.
            let response = if kind.is_none() {
                controls::setup_heading_button(
                    ui,
                    tab,
                    label,
                    self.menu_panel.original_string(161).unwrap_or(label),
                    !self.worker.busy(),
                    restore,
                )
            } else {
                controls::setup_tab_button(ui, tab, label, label, !self.worker.busy(), restore)
            };
            if restore {
                if kind.is_some() {
                    self.focus_editor = None;
                } else {
                    self.menu_panel.setup.restore_controls = false;
                }
            }
            self.original_root_tab_hint(ui, &response, 283 + index as u16);
            if controls::button_press(ui, &response) {
                self.request_frontend_control_waveform(24);
            }
            if response.clicked() {
                if let Some(kind) = kind {
                    self.open_frontend_editor(kind);
                } else {
                    self.menu_panel.setup.advanced_from_controls = true;
                    self.menu_panel.setup.advanced = true;
                }
            }
            if response.hovered() || response.has_focus() {
                help = Some(label.to_owned());
            }
        }
        let back = controls::bitmap_button(
            ui,
            &self.menu_panel,
            rect(origin, 554.0, 0.0, 80.0, 25.0),
            [451, 452, 451],
            "Back",
            true,
            false,
        );
        if back.clicked() {
            self.original_setup_back();
        }
        if back.hovered() || back.has_focus() {
            help = Some("Return to the main menu. Your setup is retained.".to_owned());
        }

        let geometry = list_layout::Dialog::new(&self.menu_panel, origin);
        let terrain = ui.scope(|ui| {
        geometry.layout.apply_font(ui);
        let body = ui.interact(geometry.bounds(), ui.id().with("setup149-bounds"), ui::Sense::hover());
        body.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Game controls dialog"));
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
        let roster = geometry.control(1033);
        controls::bevel(
            ui.painter(),
            geometry.roster_frame(),
            true,
            Some(ui::Color32::WHITE),
        );
        let roster_surface = ui.interact(
            roster,
            ui.id().with("selected-team-roster-help"),
            ui::Sense::hover(),
        );
        roster_surface.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Selected team roster"));
        controls::resource_hint(ui, &roster_surface, self.menu_panel.original_string(120));
        geometry.layout.capture(ui, 1033, |ui| controls::at(ui, roster.shrink(2.0), "selected-team-roster", |ui| {
            if self.worker.busy() {
                ui.disable();
            }
            ui::ScrollArea::vertical().id_salt("roster-scroll").show(ui, |ui| {
                let selected = self.original_setup_teams();
                let mut rows = Vec::new();
                for selector in self.shell.team_selectors().into_iter().filter(|selector| *selector >= 0) {
                    let Some((index, name, _, cpu)) = selected.iter().find(|(index, _, _, _)| *index == selector as usize) else { continue; };
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (bounds, _) = ui.allocate_exact_size(ui::vec2(ui.available_width(), 17.0), ui::Sense::hover());
                    let icon = self.menu_panel.original_icon_texture(244).and_then(|texture| crate::desktop::team_editor::rankings::controller_icon(*cpu).map(|frame| (texture,frame)));
                    let response = list_layout::team_row(ui, bounds, ("setup169-selected", index), name, true, !self.worker.busy(), icon);
                    response.widget_info(|| controls::selected_info(&format!("Remove team {name}"), &response, true));
                    controls::selection_semantics(ui, &response, true, false);
                    controls::resource_hint(ui, &response, self.menu_panel.original_string(46));
                    if response.clicked() { self.toggle_original_setup_team(*index); }
                    if controls::edit_requested(ui, &response) { self.edit_original_setup_team(Some(*index)); }
                    if response.hovered() || response.has_focus() {
                        help = Some(format!("Click {name} to remove it. Right click, F2 or Shift+F10 edits its details."));
                    }
                    rows.push(response);
                }
                // List navigation moves focus; selection changes only through
                // the same pointer/Enter/controller activation transaction.
                let _ = controls::list_navigation(ui, &rows);
                controls::list_semantics(ui, self.menu_panel.original_string(39).unwrap_or("Player roster"), &rows, true);
            });
        }));

        let terrain_rect = geometry.control(1262);
        let terrain_ink = geometry.terrain_ink();
        controls::bevel(
            ui.painter(),
            geometry.terrain_frame(),
            true,
            Some(ui::Color32::from_rgb(0, 160, 240)),
        );
        if let Some(texture) = &self.scene_texture {
            // This is the prepared authoritative landscape's existing texture;
            // no fake preview, second decode or changed terrain mask is used.
            ui.painter().image(
                texture.id(),
                terrain_ink,
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        } else {
            controls::label(
                ui,
                terrain_rect,
                if self.worker.busy() {
                    "Preparing selected terrain…"
                } else {
                    "Choose terrain"
                },
            );
        }
        let restore_terrain = self.focus_scene && !self.menu_panel.setup.advanced;
        let can_regenerate = self.can_regenerate_selected_terrain();
        if restore_terrain {
            self.focus_scene = false;
        }
        let terrain = controls::at(ui, terrain_rect, "choose-terrain", |ui| {
            if self.worker.busy() {
                ui.disable();
            }
            let response = ui.interact(terrain_rect, ui.id().with("button"), ui::Sense::click());
            if restore_terrain {
                response.request_focus();
            }
            // The secondary editor action remains available independently of
            // regeneration capability, including for assistive technology.
            response.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::Button, ui.is_enabled(), "Choose terrain")
            });
            ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(if can_regenerate {
                "Regenerate from the retained type preference. Show context menu opens Terrain editor."
            } else {
                "Regeneration unavailable. Show context menu opens Terrain editor."
            }));
            controls::focus(ui, &response);
            response
        });
        geometry.layout.track(1262, &terrain);
        controls::resource_hint(ui, &terrain, self.menu_panel.original_string(371));
        // Original 418e64 activates the retained landscape property page on
        // a secondary hit. Its final argument 9 selects the TeamDrop audio cue.
        let edit_terrain = controls::edit_requested(ui, &terrain);
        if edit_terrain && !self.worker.busy() {
            self.open_frontend_editor(EditorKind::Terrain);
            if self.shell.view() == View::Editor(EditorKind::Terrain) {
                self.request_frontend_waveform(9);
            }
        } else if terrain.clicked() && !self.worker.busy() {
            if can_regenerate {
                match Self::terrain_frontend_factor()
                    .and_then(|factor| self.regenerate_selected_terrain(factor))
                {
                    Ok(()) => {
                        self.menu_panel.setup.pending_terrain = true;
                        self.request_frontend_waveform(9);
                    }
                    Err(error) => self.menu_panel.setup.message = error,
                }
            } else {
                self.menu_panel.setup.message = "The selected terrain controller is unavailable. Open Terrain editor to inspect or choose terrain.".to_owned();
            }
        }
        if terrain.hovered() || terrain.has_focus() {
            help = Some(if can_regenerate {
            "Regenerate from the retained terrain type preference. Right click, F2 or Shift+F10 opens its editor."
        } else {
            "The selected terrain controller is unavailable. Right click, F2 or Shift+F10 opens Terrain editor."
        }.to_owned());
        }

        // Statics 1296/1297 are SS_CENTER in dialog 149.
        let worm_caption = self
            .menu_panel
            .original_string(360)
            .unwrap_or("Worms in team")
            .to_owned();
        let worm_label = controls::centred_label_with_font(
            ui,
            geometry.control(1296),
            worm_caption.as_str(),
            controls::font_roles::setup_heading_font_id(),
        );
        controls::bevel(
            ui.painter(),
            geometry.control(1038),
            true,
            Some(controls::GRAY),
        );
        controls::at(
            ui,
            geometry.slider(1038),
            "setup-worm-count",
            |ui| {
                let selected_teams = self.shell.app().draft().teams.len().clamp(2, 6);
                let maximum = [8, 6, 4, 3, 3][selected_teams - 2];
                let mut worms = self.hotseat_options.worms_per_team[0];
                geometry.slider_style(ui, 1038);
                let response = ui
                    .add_enabled(
                        !self.worker.busy(),
                        ui::Slider::new(&mut worms, 1..=maximum)
                            .clamping(ui::SliderClamping::Edits)
                            .show_value(false),
                    )
                    .labelled_by(worm_label.id);
                geometry.layout.track(1038, &response);
                response.widget_info(|| {
                    ui::WidgetInfo::slider(
                        response.enabled(),
                        f64::from(worms),
                        worm_caption.as_str(),
                    )
                });
                controls::focus(ui, &response);
                if response.changed() {
                    self.hotseat_options.worms_per_team =
                        core::array::from_fn(|team| if team < selected_teams { worms } else { 0 });
                    self.request_frontend_control_waveform(16);
                }
                if response.hovered() || response.has_focus() {
                    help = Some(
                        "Choose how many worms enter for each selected team, within the original per-team and eighteen-worm limits.".to_owned(),
                    );
                }
            },
        );
        let registered = self.shell.app().draft().teams.len().min(6);
        let counts = &self.hotseat_options.worms_per_team[..registered];
        let count = if counts
            .iter()
            .all(|count| *count == self.hotseat_options.worms_per_team[0])
        {
            self.hotseat_options.worms_per_team[0].to_string()
        } else {
            "Mixed".to_owned()
        };
        controls::label(ui, geometry.control(1298), count);
        let victory_caption = self
            .menu_panel
            .original_string(361)
            .unwrap_or("Victories required")
            .to_owned();
        let victory_label = controls::centred_label_with_font(
            ui,
            // Static 1297: x 114, cx 77 dialog units.
            geometry.control(1297),
            victory_caption.as_str(),
            controls::font_roles::setup_heading_font_id(),
        );
        controls::bevel(
            ui.painter(),
            geometry.control(1034),
            true,
            Some(controls::GRAY),
        );
        //478caa configures1034's range1..9;479683 copies63c intoGAMEc51.
        let mut victories = self.hotseat.victory_target.get();
        controls::at(
            ui,
            geometry.slider(1034),
            "setup-victory-target",
            |ui| {
                geometry.slider_style(ui, 1034);
                let response = ui
                    .add_enabled(
                        !self.worker.busy(),
                        ui::Slider::new(&mut victories, 1..=9)
                            .clamping(ui::SliderClamping::Edits)
                            .show_value(false),
                    )
                    .labelled_by(victory_label.id);
                geometry.layout.track(1034, &response);
                response.widget_info(|| {
                    ui::WidgetInfo::slider(
                        response.enabled(),
                        f64::from(victories),
                        victory_caption.as_str(),
                    )
                });
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_description("Choose one through nine round victories for the next local series. Missions retain their separate one-win rule."));
                controls::focus(ui, &response);
                if response.changed() {
                    self.hotseat.victory_target =
                        w2_app::round_series::OriginalVictoryTarget::new(victories)
                            .expect("bounded original1034 slider");
                    self.request_frontend_control_waveform(16);
                }
                if response.hovered() || response.has_focus() {
                    help = Some("Choose how many round victories win the next local series. This value stays fixed until returning to setup.".to_owned());
                }
            },
        );
        controls::label(
            ui,
            geometry.control(1299),
            victories.to_string(),
        );
        self.original_scheme_picker(ui, &geometry, SchemeKind::Weapons, &mut help);
        self.original_scheme_picker(ui, &geometry, SchemeKind::Options, &mut help);

        geometry.layout.capture(ui, 1032, |ui| self.original_setup_team_table(ui, geometry.library(), &mut help));
        let mission_team = self.original_setup_mission_team_index();
        let idle = self.hotseat.preparation.is_none() && !self.worker.busy();
        let can_start = if mission_team.is_some() {
            idle && !self.has_active_hotseat()
        } else {
            idle && self.hotseat.factory.is_some()
                && banks_ready
                && (2..=6).contains(&self.shell.app().draft().teams.len())
        };
        let restore_start = self.hotseat.focus_start && can_start;
        let button_bounds = geometry.control(1066);
        let start = if mission_team.is_some() && self.menu_panel.original_texture(238).is_none() {
            //Old data-only bundles remain usable without inventing original art.
            controls::button(
                ui,
                button_bounds,
                "original-setup-missions",
                "Missions",
                can_start,
                restore_start,
            )
        } else {
            controls::bitmap_button_with_ink(
                ui,
                &self.menu_panel,
                (button_bounds, geometry.go_ink()),
                if mission_team.is_some() {
                    [238, 239, 238]
                } else {
                    [235, 237, 236]
                },
                if mission_team.is_some() {
                    "Missions"
                } else {
                    "Start match"
                },
                can_start,
                restore_start,
            )
        };
        geometry.layout.track(1066, &start);
        if restore_start {
            self.hotseat.focus_start = false;
        }
        controls::resource_hint(
            ui,
            &start,
            self.menu_panel
                .original_string(if mission_team.is_some() { 380 } else { 267 }),
        );
        if let Some(event) = controls::control_press_cue(ui, &start, 1066) {
            self.request_frontend_control_waveform(event);
        }
        if start.clicked() {
            let result = if let Some(index) = mission_team {
                let record = self
                    .shell
                    .imported_teams()
                    .and_then(|pool| pool.pool().record(index).ok())
                    .map(|record| record.raw_bytes().to_vec());
                match record {
                    Some(record) => self.open_missions_from_setup_for_team(&record),
                    None => Err(
                        "Selected human team is no longer available. Choose it again.".to_owned(),
                    ),
                }
            } else {
                self.start_hotseat()
            };
            self.hotseat.message = result.err().unwrap_or_default();
        }
        if start.hovered() || start.has_focus() {
            help = Some(if mission_team.is_some() {
                self.menu_panel
                    .original_string(380)
                    .unwrap_or("Play Missions with the selected human team.")
                    .to_owned()
            } else if can_start {
                "Start the match using the selected teams, landscape and schemes.".to_owned()
            } else if self.shell.app().draft().teams.len() < 2 {
                "Choose one human team for Missions, or at least two teams for a local match."
                    .to_owned()
            } else if self.hotseat.factory.is_none() {
                ENGINE_UNAVAILABLE.to_owned()
            } else {
                "Finish preparing data before starting the match.".to_owned()
            });
        }
        geometry.layout.finish(ui);
        terrain
        }).inner;
        let more = controls::button(
            ui,
            rect(origin, 379.0, 2.0, 116.0, 22.0),
            "more-setup",
            "More setup options",
            true,
            self.menu_panel.setup.restore_more,
        );
        self.menu_panel.setup.restore_more = false;
        if more.clicked() {
            self.menu_panel.setup.advanced_from_controls = false;
            self.menu_panel.setup.advanced = true;
        }
        if more.hovered() || more.has_focus() {
            help = Some(
                "Seed, saved setup, speech banks, terrain preview and other match choices."
                    .to_owned(),
            );
        }
        let message = if self.menu_panel.setup.pending_terrain {
            Some(self.data_message.clone())
        } else if terrain.has_focus() && !self.menu_panel.setup.message.is_empty() {
            Some(self.menu_panel.setup.message.clone())
        } else {
            help.or_else(|| {
                if !self.hotseat.message.is_empty() {
                    Some(self.hotseat.message.clone())
                } else if !self.menu_panel.setup.message.is_empty() {
                    Some(self.menu_panel.setup.message.clone())
                } else if self.worker.busy() {
                    Some(self.data_message.clone())
                } else {
                    None
                }
            })
        };
        const KEYBOARD: &str = "Right click, F2 or Shift+F10 edits the focused team.";
        // With nothing else to report, the original idle footer is
        // string 31, drawn by dialog 102's SS_CENTER static 1003 in the
        // System raster role. Its keyboard alternative stays accessible.
        if message.is_none()
            && controls::context_hint(ui).is_none()
            && ui.is_enabled()
            && let Some(original) = self.menu_panel.original_string(31).map(str::to_owned)
        {
            self.original_setup_footer(ui, origin, &original, KEYBOARD);
            return;
        }
        let message = message.unwrap_or_else(|| format!("Click a team to add it. {KEYBOARD}"));
        controls::hint_status_at(
            ui,
            rect(origin, 119.0, 376.0, 487.0, 46.0),
            "original-setup-help",
            &message,
            ui::FontId::proportional(13.0),
        );
    }

    /// Static 1003's dialog units (79,228)+(325,30) map to the pixels
    /// (119,371)-(606,419). DrawText centres each line in whole pixels and steps one
    /// System cell (16 px) per line, so the empty middle line leaves 32 px.
    fn original_setup_footer(&self, ui: &mut ui::Ui, origin: ui::Pos2, text: &str, keyboard: &str) {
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

    //47a086 uses the separate human count: one CPU is never Missions.
    fn original_setup_mission_team_index(&self) -> Option<usize> {
        let mut selected = self
            .shell
            .team_selectors()
            .into_iter()
            .filter(|id| *id >= 0);
        let index = usize::try_from(selected.next()?).ok()?;
        if selected.next().is_some() {
            return None;
        }
        (self
            .shell
            .imported_teams()?
            .pool()
            .record(index)
            .ok()?
            .negated_cpu_low_byte()
            == 0)
            .then_some(index)
    }

    fn original_setup_teams(&self) -> Vec<(usize, String, bool, i32)> {
        let selectors = self.shell.team_selectors();
        self.shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .enumerate()
                    .map(|(index, record)| {
                        (
                            index,
                            crate::team_library::display_narrow(
                                record.team_name().unwrap_or(record.team_name_window()),
                            ),
                            selectors.contains(&(index as i32)),
                            record.cpu_raw(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn toggle_original_setup_team(&mut self, index: usize) {
        if self.worker.busy() {
            return;
        }
        if !self
            .shell
            .imported_teams()
            .is_some_and(|pool| index < pool.pool().len())
        {
            self.menu_panel.setup.message = "This team is no longer in the setup pool.".to_owned();
            return;
        }
        let previous = self.shell.team_selectors();
        let counts = self.hotseat_options.worms_per_team;
        let mut selectors = previous;
        if let Some(slot) = selectors.iter().position(|value| *value == index as i32) {
            selectors[slot..].rotate_left(1);
            selectors[5] = -1;
        } else if let Some(slot) = selectors.iter().position(|value| *value == -1) {
            selectors[slot] = index as i32;
        } else {
            self.menu_panel.setup.message =
                "All six team slots are occupied. Remove a team first.".to_owned();
            return;
        }
        match self.shell.select_imported_teams(selectors) {
            Ok(()) => {
                self.team_choices = selectors;
                //Keep per-team choices with the same selected source identity.
                //An explicit add receives the current uniform choice; removal
                //clears unused cells without changing another team's count.
                let registered = selectors.iter().filter(|selector| **selector >= 0).count();
                let maximum = crate::hotseat_match::SupportedMatchOptions::worm_maximum(registered);
                let selected = selectors
                    .into_iter()
                    .filter(|selector| *selector >= 0)
                    .collect::<Vec<_>>();
                self.hotseat_options.worms_per_team = core::array::from_fn(|team| {
                    let Some(selected) = selected.get(team) else {
                        return 0;
                    };
                    previous
                        .iter()
                        .filter(|selector| **selector >= 0)
                        .position(|selector| selector == selected)
                        .map_or(counts[0].clamp(1, maximum), |old| counts[old])
                });
                //Kept counts can exceed the new team count's limit (two
                //teams of eight, then a third: #49). The slider only offers
                //uniform values within it, so fall back to the highest one
                //that still fits every team.
                if registered >= 2 && self.hotseat_options.check_worm_counts(registered).is_err() {
                    let worms = counts[0].clamp(1, maximum);
                    self.hotseat_options.worms_per_team =
                        core::array::from_fn(|team| if team < registered { worms } else { 0 });
                }
                self.menu_panel.setup.message.clear();
            }
            Err(error) => self.menu_panel.setup.message = error,
        }
    }

    fn edit_original_setup_team(&mut self, index: Option<usize>) {
        match self.open_original_team_details(index) {
            Ok(()) => {
                self.menu_panel.setup.return_team_focus = Some(index);
                self.menu_panel.setup.pending_team =
                    self.shell.view() == View::Setup && self.worker.busy();
                if self.menu_panel.setup.pending_team {
                    self.menu_panel.setup.message = self.data_message.clone();
                }
            }
            Err(error) => self.menu_panel.setup.message = error,
        }
    }

    fn original_setup_team_table(
        &mut self,
        ui: &mut ui::Ui,
        area: ui::Rect,
        help: &mut Option<String>,
    ) {
        let restore =
            self.focus_editor == Some(EditorKind::Teams) && !self.menu_panel.setup.advanced;
        let target =
            self.original_team_return_index()
                .or(self.menu_panel.setup.return_team_focus.flatten());
        if restore {
            self.focus_editor = None;
        }
        // Dialog149 list1032 maps to outer[17,228,524,117]. The existing
        // content starts at[22,232], retaining its5x4 native client gutters.
        let outer =
            ui::Rect::from_min_max(area.min - ui::vec2(5.0, 4.0), area.max + ui::vec2(5.0, 4.0));
        controls::bevel(ui.painter(), outer, true, Some(ui::Color32::WHITE));
        let marker = ui.interact(
            outer,
            ui.id().with("setup169-list-outer"),
            ui::Sense::hover(),
        );
        marker.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Available team table")
        });
        //46b65b clears the footer over empty list space. Register the
        //surface before its children so a hovered row can supply31/41.
        controls::resource_hint(ui, &marker, None);
        controls::at(ui, area, "setup-team-library", |ui| {
            ui.spacing_mut().item_spacing = ui::Vec2::ZERO;
            let columns = list_layout::Columns::new(ui, area.width());
            let ranking_id = ui.id().with("original-team-ranking");
            let mut ranking = ui.ctx().data_mut(|data| {
                data.get_temp::<crate::team_library::TeamRankingColumn>(ranking_id)
            });
            let (head, _) =
                ui.allocate_exact_size(ui::vec2(columns.total(), 18.0), ui::Sense::hover());
            for (i, column) in crate::team_library::TeamRankingColumn::ALL
                .into_iter()
                .enumerate()
            {
                let response = list_layout::header(
                    ui,
                    columns.rect(head.min, i, 18.0),
                    column,
                    ranking == Some(column),
                );
                if response.clicked() {
                    ranking = Some(column);
                }
            }
            if let Some(column) = ranking {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(ranking_id, column));
            }
            let mut team_rows = self.original_setup_teams();
            let ranking_pool = self.competition_ranking_pool();
            if let Some(column) = ranking
                && let Some(imported) = &ranking_pool
            {
                let order = column.rank_pool(imported.pool());
                team_rows.sort_by_key(|(index, _, _, _)| {
                    order.iter().position(|physical| physical == index)
                });
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ui::ScrollArea::vertical().max_height(area.height()-18.0).id_salt("team-library-scroll").show(ui, |ui| {
                let (bounds, _) = ui.allocate_exact_size(ui::vec2(columns.total(), 17.0), ui::Sense::hover());
                let create = list_layout::team_row(ui, columns.rect(bounds.min, 0, 17.0), "setup169-create", "Create new team", false, !self.worker.busy(), self.menu_panel.original_icon_texture(244).map(|texture| (texture, 4)));
                if restore && target.is_none() { create.request_focus(); create.scroll_to_me(Some(ui::Align::Center)); }
                create.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, create.enabled(), "Create new team"));
                controls::resource_hint(ui, &create, self.menu_panel.original_string(41));
                if create.clicked() { self.edit_original_setup_team(None); }
                if create.hovered() || create.has_focus() { *help = Some("Create a team using the retained team editor. Cancel leaves the current setup intact.".to_owned()); }
                let mut rows = vec![create];
                for (index, name, selected, cpu) in team_rows {
                    let (bounds, _) = ui.allocate_exact_size(ui::vec2(columns.total(), 17.0), ui::Sense::hover());
                    //45cd01/46af5e choose244 by full CPU difficulty word.
                    let icon = self.menu_panel.original_icon_texture(244).and_then(|texture| crate::desktop::team_editor::rankings::controller_icon(cpu).map(|frame| (texture,frame)));
                    let row = list_layout::team_row(ui, columns.rect(bounds.min, 0, 17.0), ("setup169-team", index), &name, selected, !self.worker.busy(), icon);
                    if restore && target == Some(index) { row.request_focus(); row.scroll_to_me(Some(ui::Align::Center)); }
                    controls::selection_focus(ui, &row, selected);
                    if row.clicked() { self.toggle_original_setup_team(index); }
                    if controls::edit_requested(ui, &row) { self.edit_original_setup_team(Some(index)); }
                    let selected = self.shell.team_selectors().contains(&(index as i32));
                    row.widget_info(|| controls::selected_info(&format!("{} team {name}", if selected { "Remove" } else { "Add" }), &row, selected));
                    controls::selection_semantics(ui, &row, selected, false);
                    controls::resource_hint(ui, &row, self.menu_panel.original_string(31));
                    ui.ctx().accesskit_node_builder(row.id, |node| {
                        node.set_description(if cpu < 0 { "Unsupported negative computer difficulty. No original controller icon is inferred; stored value is retained." } else if cpu != 0 { "Computer-controlled team. The original difficulty-band icon is shown when available." } else { "Human-controlled team. The original human controller icon is shown when available." });
                    });
                    if row.hovered() || row.has_focus() { *help = Some(format!("Click {name} to {} it. Right click or F2 edits it. Column headers sort the saved team history.", if selected { "remove" } else { "add" })); }
                    if let Some(record) = ranking_pool.as_ref().and_then(|pool| pool.pool().record(index).ok()) {
                        let history = crate::team_library::TeamCompetitionHistory::from_record(record);
                        list_layout::history_row(ui, bounds.min, &columns, &name, history);
                    }
                    rows.push(row);
                }
                let _ = controls::list_navigation(ui, &rows);
                controls::list_semantics(ui, "Available teams", &rows[1..], true);
            });
        });
    }

    fn original_scheme_picker(
        &mut self,
        ui: &mut ui::Ui,
        geometry: &list_layout::Dialog,
        kind: SchemeKind,
        help: &mut Option<String>,
    ) {
        let (group, control, title, selection, current) = match kind {
            SchemeKind::Weapons => (
                // Dialog 149 control 1167: x 214, cx 94 dialog units.
                1167,
                1039,
                "Weapon scheme",
                &self.menu_panel.setup.weapons,
                self.shell.app().draft().weapons,
            ),
            SchemeKind::Options => (
                1166,
                1037,
                "Option scheme",
                &self.menu_panel.setup.options,
                self.shell.app().draft().options,
            ),
        };
        let display_title = self
            .menu_panel
            .original_string(if kind == SchemeKind::Weapons {
                139
            } else {
                101
            })
            .unwrap_or(title)
            .to_owned();
        let selected = scheme_label(selection, current);
        let current_path = selection
            .as_ref()
            .filter(|(id, _)| Some(*id) == current)
            .map(|(_, path)| path.as_str());
        controls::group_with_font(
            ui,
            geometry.group(group),
            display_title.as_str(),
            controls::font_roles::setup_heading_font_id(),
        );
        let choices =
            &self.menu_panel.setup.scheme_paths[if kind == SchemeKind::Options { 0 } else { 1 }];
        let mut request = None;
        controls::at(ui, geometry.closed(control), title, |ui| {
            ui.add_enabled_ui(!self.worker.busy(), |ui| {
                let response = geometry.combo(ui, control, |ui| ui::ComboBox::from_id_salt(title).width(geometry.combo_width(control)).selected_text(&selected)
                    .show_ui(ui, |ui| {
                        for path in choices {
                            let label = Path::new(&path).file_stem().unwrap_or_default().to_string_lossy();
                            if ui.selectable_label(current_path == Some(path.as_str()), label.as_ref()).clicked() { request = Some(path.clone()); }
                        }
                        if choices.is_empty() {
                            ui.label(if self.source.is_none() { "Choose original data in Settings first." }
                                else { "No supplied schemes in this data root. Open the editor to create or load a user scheme." });
                        }
                    }).response);
                geometry.layout.track(control, &response);
                response.widget_info(|| controls::choice_info(display_title.as_str(), response.enabled(), &selected));
                controls::focus(ui, &response);
                if response.hovered() || response.has_focus() { *help = Some(format!("Choose the {title}. Failed imports preserve the previously selected scheme.")); }
            });
        });
        if let (Some(path), Some(source)) = (request, self.source.clone()) {
            let result = match kind {
                SchemeKind::Options => self.worker.options(source, path.clone()),
                SchemeKind::Weapons => self.worker.weapons(source, path.clone()),
            };
            match result {
                Ok(()) => {
                    match kind {
                        SchemeKind::Options => self.options_path = path,
                        SchemeKind::Weapons => self.weapon_path = path,
                    }
                    // The owner stamp covers the path: bind after changing it.
                    self.worker.bind_owner(self.job_owner_stamp());
                    self.menu_panel.setup.message = format!(
                        "Loading {title}… Previous selection retained until validation succeeds."
                    );
                    self.menu_panel.setup.pending_scheme = true;
                }
                Err(error) => self.menu_panel.setup.message = error,
            }
        }
    }

    fn original_setup_advanced(&mut self, ctx: &ui::Context) {
        let response = ui::Modal::new(ui::Id::new("original-setup-more-options")).show(ctx, |ui| {
            controls::classic_style(ui);
            ui.set_max_width((ctx.content_rect().width() - 40.0).clamp(240.0, 680.0));
            ui.heading("More setup options");
            ui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 130.0).max(120.0))
                .show(ui, |ui| self.setup_details(ui));
            let back = ui.button("Return to game controls");
            controls::default_focus(ui, &back);
            back.clicked()
        });
        if response.inner || response.should_close() || self.shell.view() != View::Setup {
            self.menu_panel.setup.advanced = false;
            self.menu_panel.setup.restore_more =
                self.shell.view() == View::Setup && !self.menu_panel.setup.advanced_from_controls;
            self.menu_panel.setup.restore_controls =
                self.shell.view() == View::Setup && self.menu_panel.setup.advanced_from_controls;
            self.menu_panel.setup.resume_advanced =
                matches!(self.shell.view(), View::Editor(_) | View::ScenePreview);
        }
    }
}
