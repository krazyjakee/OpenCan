//! Dialog149's original local-setup composition over the existing retained owners.

use super::*;
use crate::scheme_library::SchemeKind;
use controls::rect;
use w2_app::ProfileId;

mod backdrop;
mod list_layout;
// The battle setup remembered between launches.
pub(in crate::desktop) mod memory;
// The modern Play screen's view of this Setup.
pub(in crate::desktop) mod modern;
mod roster;
mod widgets;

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

    /// Shared per-frame upkeep for both the Classic and Modern Setup screens.
    /// Returns `Some(banks_ready)` while `View::Setup` is active, else `None`.
    pub(super) fn maintain_setup(&mut self, resume_advanced: bool) -> Option<bool> {
        self.finish_original_team_request();
        if self.menu_panel.setup.pending_team && !self.worker.busy() {
            self.menu_panel.setup.pending_team = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        if self.shell.view() != View::Setup {
            return None;
        }
        if self.menu_panel.setup.pending_scheme && !self.worker.busy() {
            self.menu_panel.setup.pending_scheme = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        self.menu_panel.setup.index_paths(self.source.as_deref());
        if resume_advanced {
            if std::mem::take(&mut self.menu_panel.setup.resume_advanced) {
                self.menu_panel.setup.advanced = true;
            }
        } else {
            // "More setup options" belongs to the original dialog only.
            self.menu_panel.setup.resume_advanced = false;
            self.menu_panel.setup.advanced = false;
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
        Some(banks_ready)
    }

    pub(in crate::desktop) fn original_setup(&mut self, ui: &mut ui::Ui) -> bool {
        if self.menu_panel.original_texture(248).is_none() {
            return false;
        }
        let Some(banks_ready) = self.maintain_setup(true) else {
            return false;
        };
        self.show_original_canvas(ui, MENU_SIZE, 0.0, |this, ui, origin| {
            let area = ui::Rect::from_min_size(origin, MENU_SIZE);
            controls::at(ui, area, "original-local-setup", |ui| {
                this.original_setup_contents(ui, origin, banks_ready);
            });
        });
        if self.menu_panel.setup.advanced {
            self.original_setup_advanced(ui.ctx());
        }
        true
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
        let terrain = ui
            .scope(|ui| {
                geometry.layout.apply_font(ui);
                let body = ui.interact(
                    geometry.bounds(),
                    ui.id().with("setup149-bounds"),
                    ui::Sense::hover(),
                );
                body.widget_info(|| {
                    ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Game controls dialog")
                });
                self.paint_setup_roster_and_terrain_groups(ui, &geometry);
                self.original_setup_roster_box(ui, &geometry, &mut help);
                let terrain = self.original_setup_terrain_box(ui, &geometry, &mut help);
                self.original_setup_sliders(ui, &geometry, &mut help);
                self.original_scheme_picker(ui, &geometry, SchemeKind::Weapons, &mut help);
                self.original_scheme_picker(ui, &geometry, SchemeKind::Options, &mut help);

                geometry.layout.capture(ui, 1032, |ui| {
                    self.original_setup_team_table(ui, geometry.library(), &mut help)
                });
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
                let start =
                    if mission_team.is_some() && self.menu_panel.original_texture(238).is_none() {
                        // Old data-only bundles remain usable without inventing original art.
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
                                "Selected human team is no longer available. Choose it again."
                                    .to_owned(),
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
                        "Start the match using the selected teams, landscape and schemes."
                            .to_owned()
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
            })
            .inner;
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
}
