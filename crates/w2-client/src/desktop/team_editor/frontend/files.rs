//! Team library/files use the same TeamEditor and source/storage worker.
use super::*;
use crate::desktop::frontend_ui::controls;
use crate::desktop::frontend_ui::controls::portable_button as file_button;

impl DesktopShell {
    pub(super) fn original_team_library_root(&mut self, ui: &mut ui::Ui) {
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                let baseline = ui::vec2(636.0, 431.0);
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (space, _) =
                            ui.allocate_exact_size(viewport.max(baseline), ui::Sense::hover());
                        let origin = ui::pos2(
                            (space.center().x - baseline.x / 2.0).floor(),
                            (space.center().y - baseline.y / 2.0).floor(),
                        );
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        controls::at(
                            ui,
                            ui::Rect::from_min_size(origin, baseline),
                            "original-team-library-root",
                            |ui| {
                                if self.team_panel.frontend_delete.is_some()
                                    || self.team_panel.frontend_reload
                                {
                                    ui.disable();
                                }
                                if let Some(texture) = self.menu_panel.original_texture(227) {
                                    ui.painter().image(
                                        texture.id(),
                                        ui::Rect::from_min_size(
                                            origin + ui::vec2(0.0, -23.0),
                                            ui::vec2(638.0, 454.0),
                                        ),
                                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                                        ui::Color32::WHITE,
                                    );
                                }
                                if controls::button(
                                    ui,
                                    ui::Rect::from_min_size(
                                        origin + ui::vec2(8.0, 5.0),
                                        ui::vec2(66.0, 22.0),
                                    ),
                                    "team-library-back",
                                    "Back",
                                    true,
                                    false,
                                )
                                .clicked()
                                {
                                    self.request_back();
                                }
                                controls::label(
                                    ui,
                                    ui::Rect::from_min_size(
                                        origin + ui::vec2(88.0, 7.0),
                                        ui::vec2(300.0, 20.0),
                                    ),
                                    "Team library",
                                );
                                let panel = ui::Rect::from_min_size(
                                    origin + ui::vec2(12.0, 38.0),
                                    ui::vec2(612.0, 321.0),
                                );
                                controls::bevel(ui.painter(), panel, false, Some(controls::GRAY));
                                controls::at(
                                    ui,
                                    panel.shrink(8.0),
                                    "original-team-library-scroll",
                                    |ui| {
                                        ui::ScrollArea::vertical()
                                            .max_height(panel.height() - 16.0)
                                            .show(ui, |ui| self.original_team_library_files(ui));
                                    },
                                );
                                ui.put(
                                    ui::Rect::from_min_size(
                                        origin + ui::vec2(119.0, 377.0),
                                        ui::vec2(487.0, 44.0),
                                    ),
                                    ui::Label::new(&self.team_panel.message).wrap(),
                                );
                            },
                        );
                    });
            });
        self.original_team_file_choices(ui.ctx());
    }

    pub(super) fn original_team_library_files(&mut self, ui: &mut ui::Ui) {
        let busy = self.worker.busy();
        if self.team_panel.frontend_delete.is_some() || self.team_panel.frontend_reload {
            ui.disable();
        }
        super::super::rankings::draw_library(
            ui,
            self.team_panel.editor.library(),
            &self.menu_panel,
        );
        if let Some(id) = self.team_panel.selected
            && let Ok(team) = self.team_panel.editor.library().team(id)
        {
            super::super::rankings::draw_details(ui, team, &self.menu_panel);
        }
        ui.label("Teams");
        ui.horizontal_wrapped(|ui| {
            if file_button(ui, "New team", !busy).clicked() {
                let result = self
                    .team_panel
                    .commit_fields()
                    .and_then(|()| self.team_panel.editor.create());
                match result {
                    Ok(id) => self.team_panel.select(Some(id)),
                    Err(error) => self.team_panel.message = error,
                }
            }
            if file_button(
                ui,
                "Duplicate team",
                !busy && self.team_panel.selected.is_some(),
            )
            .clicked()
            {
                let id = self.team_panel.selected.unwrap();
                let result = self
                    .team_panel
                    .commit_fields()
                    .and_then(|()| self.team_panel.editor.duplicate(id));
                match result {
                    Ok(id) => self.team_panel.select(Some(id)),
                    Err(error) => self.team_panel.message = error,
                }
            }
            let delete = file_button(
                ui,
                "Delete team…",
                !busy && self.team_panel.selected.is_some(),
            );
            self.restore_original_team_file_focus(&delete);
            if delete.clicked() {
                self.team_panel.frontend_restore_file = Some(delete.id);
                self.team_panel.frontend_delete = self.team_panel.selected;
            }
            if file_button(
                ui,
                "Undo team change",
                !busy && self.team_panel.editor.can_undo(),
            )
            .clicked()
            {
                self.team_panel.editor.undo();
                self.team_panel.select(self.team_panel.selected);
            }
        });
        if self.team_panel.editor.library().teams().is_empty()
            && file_button(ui, "Create starter teams", !busy).clicked()
            && let Err(error) = self.team_panel.add_starter_teams()
        {
            self.team_panel.message = error;
        }
        let teams: Vec<_> = self
            .team_panel
            .editor
            .library()
            .teams()
            .iter()
            .map(|team| (team.id(), self.team_panel.team_label(team.id())))
            .collect();
        ui::ScrollArea::vertical()
            .id_salt("original-team-library-list")
            .max_height(110.0)
            .show(ui, |ui| {
                let mut rows = Vec::new();
                for (id, label) in &teams {
                    let response =
                        controls::list_row(ui, label, self.team_panel.selected == Some(*id), !busy);
                    if response.clicked() {
                        match self.team_panel.commit_fields() {
                            Ok(()) => self.team_panel.select(Some(*id)),
                            Err(error) => self.team_panel.message = error,
                        }
                    }
                    rows.push(response);
                }
                if let Some(index) = controls::list_navigation(ui, &rows) {
                    match self.team_panel.commit_fields() {
                        Ok(()) => self.team_panel.select(Some(teams[index].0)),
                        Err(error) => self.team_panel.message = error,
                    }
                }
                for (index, row) in rows.iter().enumerate() {
                    controls::selection_semantics(
                        ui,
                        row,
                        self.team_panel.selected == Some(teams[index].0),
                        false,
                    );
                }
                controls::list_semantics(ui, "Team library", &rows, false);
            });
        ui.horizontal_wrapped(|ui| {
            if file_button(ui, "Save team library", !busy).clicked() {
                self.save_team_library();
            }
            let open = file_button(ui, "Open saved team library…", !busy);
            self.restore_original_team_file_focus(&open);
            if open.clicked() {
                self.team_panel.frontend_restore_file = Some(open.id);
                self.team_panel.frontend_reload = true;
            }
            if file_button(
                ui,
                "Revert field edits",
                !busy && self.team_panel.selected.is_some(),
            )
            .clicked()
            {
                self.team_panel.select(self.team_panel.selected);
            }
        });
        ui.separator();
        ui.label("Open legacy teams");
        let paths: Vec<_> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter(|file| file.path.to_ascii_lowercase().ends_with(".st1"))
                    .take(128)
                    .map(|file| file.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        if paths.is_empty() {
            ui.label(if self.source.is_some() {
                "No ST1 files were found. Enter a known legacy filename below."
            } else {
                "Choose original data in Settings to add legacy teams."
            });
        }
        let response = ui
            .add_enabled_ui(!busy, |ui| {
                ui::ComboBox::from_id_salt("original-team-files")
                    .selected_text(&self.teams_path)
                    .show_ui(ui, |ui| {
                        for path in paths {
                            ui.selectable_value(&mut self.teams_path, path.clone(), path);
                        }
                    })
                    .response
            })
            .inner;
        response.widget_info(|| {
            controls::choice_info("Legacy team file", response.enabled(), &self.teams_path)
        });
        controls::focus(ui, &response);
        ui.label("Legacy ST1 filename in the selected game-data folder");
        let before = self.teams_path.clone();
        let response = ui.add_enabled(
            !busy,
            ui::TextEdit::singleline(&mut self.teams_path)
                .id_salt("original-team-file-path")
                .char_limit(MAX_PATH_CHARS),
        );
        response.widget_info(|| {
            controls::text_info(
                "Legacy ST1 filename in the selected game-data folder",
                response.enabled(),
                &before,
                &self.teams_path,
            )
        });
        controls::focus(ui, &response);
        if file_button(ui, "Add legacy teams", !busy && self.source.is_some()).clicked() {
            let result = self.worker.teams(
                self.source.as_ref().unwrap().clone(),
                self.teams_path.clone(),
            );
            if result.is_ok() {
                self.worker.bind_owner(self.job_owner_stamp());
                self.remember_frontend_file_job();
            }
            self.team_panel.message = result
                .map(|_| "Importing legacy teams…".to_owned())
                .unwrap_or_else(|error| error);
        }
        if self.shell.view() == View::Editor(EditorKind::Teams) {
            ui.separator();
            ui.label("Match team slots");
            for slot in 0..6 {
                let value = self.team_panel.slots[slot]
                    .and_then(|id| teams.iter().find(|(team, _)| *team == id))
                    .map(|(_, label)| label.as_str())
                    .unwrap_or("No team");
                let response = ui
                    .add_enabled_ui(!busy, |ui| {
                        ui::ComboBox::from_id_salt(("original-library-slot", slot))
                            .selected_text(value)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.team_panel.slots[slot],
                                    None,
                                    "No team",
                                );
                                for (id, label) in &teams {
                                    ui.selectable_value(
                                        &mut self.team_panel.slots[slot],
                                        Some(*id),
                                        label,
                                    );
                                }
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info(&format!("Match team slot {}", slot + 1), !busy, value)
                });
                controls::focus(ui, &response);
            }
        }
        controls::status(ui, &self.team_panel.message);
        controls::status(ui, &self.data_message);
        if busy
            && (self.team_panel.pending.is_some() || self.owns_frontend_file_job())
            && file_button(ui, "Cancel team operation", true).clicked()
        {
            if self.team_panel.pending.is_some() {
                self.worker.cancel();
            } else {
                self.cancel_frontend_file_job();
            }
            self.team_panel.back_after_save = false;
        }
    }

    fn restore_original_team_file_focus(&mut self, response: &ui::Response) {
        if self.team_panel.frontend_delete.is_none()
            && !self.team_panel.frontend_reload
            && !self.worker.busy()
            && self.team_panel.frontend_restore_file == Some(response.id)
        {
            response.request_focus();
            response.scroll_to_me(Some(ui::Align::Center));
            self.team_panel.frontend_restore_file = None;
        }
    }

    pub(super) fn original_team_file_choices(&mut self, ctx: &ui::Context) {
        if let Some(id) = self.team_panel.frontend_delete {
            let response = ui::Modal::new(ui::Id::new("original-team-delete")).show(ctx, |ui| {
                controls::classic_style(ui);
                ui.label(format!(
                    "Delete {} from the working library?",
                    self.team_panel.team_label(id)
                ));
                ui.horizontal(|ui| {
                    let delete = file_button(ui, "Delete selected team", !self.worker.busy());
                    let keep = file_button(ui, "Keep selected team", true);
                    controls::default_focus(ui, &keep);
                    (delete.clicked(), keep.clicked())
                })
                .inner
            });
            if response.inner.0 {
                match self.team_panel.editor.delete(id) {
                    Ok(()) => self.team_panel.select(None),
                    Err(error) => self.team_panel.message = error,
                }
                self.team_panel.frontend_delete = None;
            } else if response.inner.1 || response.should_close() {
                self.team_panel.frontend_delete = None;
            }
        }
        if self.team_panel.frontend_reload {
            let response = ui::Modal::new(ui::Id::new("original-team-reload")).show(ctx, |ui| {
                controls::classic_style(ui);
                ui.label("Open the saved team library? Unsaved working and field edits will be replaced only after a valid load.");
                ui.horizontal(|ui| {
                    let open = file_button(ui, "Open saved teams", !self.worker.busy());
                    let keep = file_button(ui, "Keep current teams", true);
                    controls::default_focus(ui, &keep);
                    (open.clicked(), keep.clicked())
                }).inner
            });
            if response.inner.0 {
                self.team_panel.frontend_reload = false;
                self.load_team_library();
            } else if response.inner.1 || response.should_close() {
                self.team_panel.frontend_reload = false;
            }
        }
    }
}
