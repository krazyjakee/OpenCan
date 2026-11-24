//! Classic Setup interactive sub-controls: roster box, terrain preview/regenerate
//! button, worm/victory sliders, scheme pickers and the More Setup Options modal.

use super::*;

impl DesktopShell {
    pub(super) fn original_setup_roster_box(
        &mut self,
        ui: &mut ui::Ui,
        geometry: &list_layout::Dialog,
        help: &mut Option<String>,
    ) {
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
        roster_surface.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Selected team roster")
        });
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
                        *help = Some(format!("Click {name} to remove it. Right click, F2 or Shift+F10 edits its details."));
                    }
                    rows.push(response);
                }
                // List navigation moves focus; selection changes only through
                // the same pointer/Enter/controller activation transaction.
                let _ = controls::list_navigation(ui, &rows);
                controls::list_semantics(ui, self.menu_panel.original_string(39).unwrap_or("Player roster"), &rows, true);
            });
        }));
    }

    pub(super) fn original_setup_terrain_box(
        &mut self,
        ui: &mut ui::Ui,
        geometry: &list_layout::Dialog,
        help: &mut Option<String>,
    ) -> ui::Response {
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
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(if can_regenerate {
                    "Regenerate from the retained type preference. Show context menu opens Terrain editor."
                } else {
                    "Regeneration unavailable. Show context menu opens Terrain editor."
                })
            });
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
            *help = Some(
                if can_regenerate {
                    "Regenerate from the retained terrain type preference. Right click, F2 or Shift+F10 opens its editor."
                } else {
                    "The selected terrain controller is unavailable. Right click, F2 or Shift+F10 opens Terrain editor."
                }
                .to_owned(),
            );
        }
        terrain
    }

    pub(super) fn original_setup_sliders(
        &mut self,
        ui: &mut ui::Ui,
        geometry: &list_layout::Dialog,
        help: &mut Option<String>,
    ) {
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
        controls::at(ui, geometry.slider(1038), "setup-worm-count", |ui| {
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
                ui::WidgetInfo::slider(response.enabled(), f64::from(worms), worm_caption.as_str())
            });
            controls::focus(ui, &response);
            if response.changed() {
                self.hotseat_options.worms_per_team =
                    core::array::from_fn(|team| if team < selected_teams { worms } else { 0 });
                self.request_frontend_control_waveform(16);
            }
            if response.hovered() || response.has_focus() {
                *help = Some(
                    "Choose how many worms enter for each selected team, within the original per-team and eighteen-worm limits.".to_owned(),
                );
            }
        });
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
        // 478caa configures 1034's range 1..9; 479683 copies 63c into GAME c51.
        let mut victories = self.hotseat.victory_target.get();
        controls::at(ui, geometry.slider(1034), "setup-victory-target", |ui| {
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
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description("Choose one through nine round victories for the next local series. Missions retain their separate one-win rule.")
            });
            controls::focus(ui, &response);
            if response.changed() {
                self.hotseat.victory_target =
                    w2_app::round_series::OriginalVictoryTarget::new(victories)
                        .expect("bounded original1034 slider");
                self.request_frontend_control_waveform(16);
            }
            if response.hovered() || response.has_focus() {
                *help = Some("Choose how many round victories win the next local series. This value stays fixed until returning to setup.".to_owned());
            }
        });
        controls::label(ui, geometry.control(1299), victories.to_string());
    }

    pub(super) fn original_scheme_picker(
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

    pub(super) fn original_setup_advanced(&mut self, ctx: &ui::Context) {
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
