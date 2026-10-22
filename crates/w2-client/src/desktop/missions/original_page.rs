//! The original 2141 coded mission selection page and its modal dialogs.

use super::*;

impl DesktopShell {
    /// Original2141 is a coded selection page;84e enters the same checked
    /// mission factory. Its835 password button is not shown: progress is
    /// saved, and a mission is listed as locked until the one before is won.
    pub(super) fn original_mission_page(&mut self, ui: &mut ui::Ui) {
        use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
        let template = self.menu_panel.original_template(2141).cloned();
        let background = self.menu_panel.original_texture(248).cloned();
        let start_label = self.mission_start_caption();
        let mut selected = self.missions.selected;
        let mut start = false;
        ui.scope(|ui| {
            let declaration = Layout::from_template(template.as_ref(), ui::Pos2::ZERO);
            let (body, canvas) =
                ui.allocate_exact_size(declaration.size([406, 199]), ui::Sense::hover());
            canvas.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::Image, true, "Mission selection page")
            });
            let layout = Layout::from_template(template.as_ref(), body.min);
            layout.apply_font(ui);
            mission_background(ui, body, background.as_ref());
            let bounds = |id, fallback| layout.control(id, fallback);
            layout.capture(ui, 0x50c, |ui| {
                controls::at(
                    ui,
                    bounds(0x50c, [84, 39, 241, 109]),
                    "mission-original-selection",
                    |ui| {
                        let label = ui.label("Mission");
                        ui::ComboBox::from_id_salt("mission-number")
                            .selected_text(format!("Mission {selected}"))
                            .show_ui(ui, |ui| {
                                for value in 1..=45 {
                                    let mission =
                                        MissionId::new(value).expect("bounded mission list");
                                    let progress = &self.missions.progress;
                                    let unlocked = progress.unlocked(mission);
                                    let suffix = if progress.completed(mission) {
                                        " · completed"
                                    } else if !unlocked {
                                        " · locked"
                                    } else {
                                        ""
                                    };
                                    ui.add_enabled_ui(unlocked, |ui| {
                                        ui.selectable_value(
                                            &mut selected,
                                            value,
                                            format!("Mission {value}{suffix}"),
                                        );
                                    });
                                }
                            })
                            .response
                            .labelled_by(label.id);
                        ui.label(format!(
                            "{} of 45 missions completed",
                            self.missions.progress.completed_count()
                        ));
                    },
                );
            });
            //4189cb checks the retained mission controller, not worker state
            //or uploaded pixels. A changed mission/source has no such owner.
            let controller = self.missions.prepared.as_ref().is_some_and(|prepared| {
                prepared.bundle.id().value() == self.missions.selected
                    && self
                        .source
                        .as_ref()
                        .is_some_and(|source| Arc::ptr_eq(source, &prepared.source))
            });
            let preview = ui.interact(
                bounds(0x50c, [84, 39, 241, 109]),
                ui.id().with("mission-landscape-help"),
                ui::Sense::hover(),
            );
            controls::landscape_controller_hint(ui, &preview, &self.menu_panel, controller);
            let human = self
                .missions
                .human
                .and_then(|id| self.missions.teams.team(id).ok())
                .map_or_else(
                    || "Choose a human team".to_owned(),
                    |team| team_name(team.record()),
                );
            ui.put(bounds(0x50e, [84, 157, 104, 8]), ui::Label::new(human));
            ui.put(
                bounds(0x50f, [216, 157, 110, 8]),
                ui::Label::new("Mission opponent"),
            );
            let response = layout.at(ui, 0x84e, [67, 171, 275, 22], |ui| {
                ui.add_enabled(
                    self.missions.human.is_some() && self.missions.credit.is_none(),
                    ui::Button::new(start_label).min_size(ui.available_size()),
                )
            });
            controls::focus(ui, &response);
            layout.track(0x84e, &response);
            start = response.clicked();
            if ui.is_enabled()
                && !start
                && !ui::Popup::is_any_open(ui.ctx())
                && ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Enter))
            {
                match layout.default_button() {
                    Some(0x84e) if response.enabled() => start = true,
                    _ => (),
                }
            }
            layout.finish(ui);
        });
        if selected != self.missions.selected {
            self.missions.selected = selected;
            self.missions.prepared = None;
            self.missions.start_when_prepared = false;
        }
        if start && let Err(error) = self.start_selected_mission() {
            self.missions.message = error;
        }
    }

    pub(super) fn start_selected_mission(&mut self) -> Result<(), String> {
        if self
            .missions
            .prepared
            .as_ref()
            .is_some_and(|prepared| prepared.bundle.id().value() == self.missions.selected)
        {
            self.start_prepared_mission()
        } else {
            self.prepare_selected_mission()?;
            self.missions.start_when_prepared = true;
            Ok(())
        }
    }

    pub(super) fn mission_start_caption(&self) -> String {
        let mission = self.missions.selected;
        self.menu_panel
            .original_string(3003)
            .and_then(|pattern| mission_start_caption(pattern, mission))
            .unwrap_or_else(|| format!("Start mission {mission}"))
    }

    pub(super) fn mission_caption(
        &self,
        dialog: u16,
        control: Option<u32>,
        fallback: &str,
    ) -> String {
        self.menu_panel
            .original_dialog_caption(dialog, control)
            .unwrap_or(fallback)
            .to_owned()
    }

    pub(super) fn close_mission_dialog(&mut self, accepted: bool) {
        let _ = accepted;
        self.missions.dialog = None;
        self.missions.dialog_focus = false;
    }

    pub(super) fn show_mission_dialog(&mut self, ctx: &ui::Context) {
        use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
        let Some(dialog) = self.missions.dialog else {
            return;
        };
        let id = match dialog {
            MissionDialog::Completed => 2144,
            MissionDialog::Final => 2145,
        };
        let template = self.menu_panel.original_template(id).cloned();
        let won = matches!(
            self.missions.resolution,
            Some(MissionResolution::Won { .. })
        );
        let backdrop = match dialog {
            MissionDialog::Completed if !won => 290,
            MissionDialog::Final if self.missions.final_unbroken == Some(true) => 250,
            _ => 248,
        };
        let background = self.menu_panel.original_texture(backdrop).cloned();
        let title = self
            .menu_panel
            .original_string(3000)
            .unwrap_or("Mission result")
            .to_owned();
        let ok = self.mission_caption(id, Some(1), "OK");
        let mut lines = Vec::new();
        match dialog {
            MissionDialog::Completed if won => {
                lines.push((
                    0x854,
                    [7, 7, 172, 8],
                    self.menu_panel
                        .original_string(3009)
                        .unwrap_or("Mission completed.")
                        .to_owned(),
                ));
                let next = match self.missions.resolution {
                    Some(MissionResolution::Won {
                        next: Some(next), ..
                    }) => format!("Mission {} is unlocked.", next.value()),
                    _ => "The next mission is unlocked.".to_owned(),
                };
                lines.push((0x855, [7, 24, 172, 8], next));
                lines.push((0x856, [7, 40, 172, 8], "Your progress is saved.".to_owned()));
            }
            MissionDialog::Completed => {
                lines.push((
                    0x855,
                    [7, 24, 172, 8],
                    self.menu_panel
                        .original_string(3017)
                        .unwrap_or("Mission not completed. Retry the same mission.")
                        .to_owned(),
                ));
            }
            MissionDialog::Final => {
                lines.push((
                    0x858,
                    [7, 16, 283, 8],
                    self.menu_panel
                        .original_string(3019)
                        .unwrap_or("Final mission completed.")
                        .to_owned(),
                ));
                lines.push((
                    0x859,
                    [6, 52, 283, 44],
                    "You have won all 45 missions. Your progress is saved.".to_owned(),
                ));
            }
        }
        let focus = std::mem::take(&mut self.missions.dialog_focus);
        //Single-line edits may consume Enter while relinquishing focus. The
        //dialog still owns its declared default unless a button activated.
        let enter = ctx.input(|input| input.key_pressed(ui::Key::Enter));
        let response =
            ui::Modal::new(ui::Id::new(("original-mission-dialog", id))).show(ctx, |ui| {
                let declaration = Layout::from_template(template.as_ref(), ui::Pos2::ZERO);
                declaration.apply_font(ui);
                ui.label(title);
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(260.0)
                    .show(ui, |ui| {
                        let fallback = match dialog {
                            MissionDialog::Completed => [186, 81],
                            MissionDialog::Final => [297, 141],
                        };
                        let (body, canvas) =
                            ui.allocate_exact_size(declaration.size(fallback), ui::Sense::hover());
                        canvas.widget_info(|| {
                            ui::WidgetInfo::labeled(
                                ui::WidgetType::Image,
                                true,
                                match dialog {
                                    MissionDialog::Completed => "Mission result page",
                                    MissionDialog::Final => "Mission completion page",
                                },
                            )
                        });
                        mission_background(ui, body, background.as_ref());
                        let layout = Layout::from_template(template.as_ref(), body.min);
                        layout.apply_font(ui);
                        let bounds = |control, fallback| layout.control(control, fallback);
                        for (control, fallback, text) in lines {
                            controls::at(
                                ui,
                                bounds(control, fallback),
                                ("mission-dialog-label", control),
                                |ui| {
                                    ui.label(text);
                                },
                            );
                        }
                        let button_bounds = match dialog {
                            MissionDialog::Completed => [106, 60, 73, 14],
                            MissionDialog::Final => [114, 120, 70, 14],
                        };
                        let accept = ui.put(bounds(1, button_bounds), ui::Button::new(ok));
                        if focus {
                            accept.request_focus();
                        }
                        controls::focus(ui, &accept);
                        layout.track(1, &accept);
                        let mut chosen = accept.clicked().then_some(true);
                        if chosen.is_none() && enter {
                            ui.input_mut(|input| {
                                input.consume_key(ui::Modifiers::NONE, ui::Key::Enter);
                            });
                            let default = if template.is_some() {
                                layout.default_button()
                            } else {
                                Some(1)
                            };
                            chosen = match default {
                                Some(1) => Some(true),
                                _ => None,
                            };
                        }
                        layout.finish(ui);
                        chosen
                    })
                    .inner
            });
        if let Some(accepted) = response.inner {
            self.close_mission_dialog(accepted);
        } else if response.should_close()
            && template
                .as_ref()
                .is_none_or(|template| template.cancel_button().is_some())
        {
            self.close_mission_dialog(false);
        }
    }
}
