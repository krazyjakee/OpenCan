//! Hotseat setup start button and the in-match menu and HUD panels.

use super::*;

impl DesktopShell {
    pub(in crate::desktop) fn hotseat_start_button(&mut self, ui: &mut ui::Ui) {
        // A scroll parent's minimum width can already exceed its viewport.
        // Bound each fresh row and each text galley to the actual visible width;
        // setting that parent's maximum width cannot shrink its minimum rect.
        let viewport = ui.clip_rect().intersect(ui.ctx().content_rect());
        let width = (viewport.right() - ui.cursor().left())
            .min(ui.available_width())
            .max(1.0);
        let bounded_label = |ui: &mut ui::Ui, text: &str| {
            let galley = ui::WidgetText::from(text).into_galley(
                ui,
                Some(ui::TextWrapMode::Wrap),
                width,
                ui::TextStyle::Body,
            );
            ui.add(ui::Label::new(galley))
        };
        bounded_label(
            ui,
            "Preview rules: calm wind, no initial hazards, one shot per turn and a 30-minute round.",
        );
        let mut victories = self.hotseat.victory_target.get();
        let response = ui.add_enabled(
            !self.worker.busy(),
            ui::Slider::new(&mut victories, 1..=9).text("Victories required"),
        );
        if response.changed() {
            self.hotseat.victory_target =
                w2_app::round_series::OriginalVictoryTarget::new(victories)
                    .expect("bounded local victory slider");
            self.request_frontend_control_waveform(16);
        }
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            for (label, health) in [("Use preview rules", 100), ("Use quick match rules", 1)] {
                let preset = ui.add_enabled(!self.worker.busy(), ui::Button::new(label).wrap());
                scroll_focused(&preset);
                if preset.clicked() {
                    let result = crate::hotseat_match::SupportedMatchOptions::preview_rules(health)
                        .and_then(|options| self.shell.import_options(options));
                    match result {
                        Ok(()) => {
                            self.options_summary = format!(
                                "Preview rules selected: {health} health, 60-second turns, calm wind, 30-minute round, no water rise or energy reduction.");
                            self.hotseat.message.clear();
                        }
                        Err(error) => self.hotseat.message = error,
                    }
                }
            }
        });
        let team_count = self.shell.app().draft().teams.len().min(6);
        let max_worms = match team_count {
            2 => 8,
            3 => 6,
            4 => 4,
            5 | 6 => 3,
            _ => 8,
        };
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            for team in 0..team_count {
                let label = ui.label(format!("Team {} worms", team + 1));
                let value = ui.add(
                    ui::DragValue::new(&mut self.hotseat_options.worms_per_team[team])
                        .range(1..=max_worms)
                        .clamp_existing_to_range(false),
                );
                scroll_focused(&value.labelled_by(label.id));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            let label = bounded_label(ui, "Starting team");
            let order = ui::ComboBox::from_id_salt("hotseat-starting-team")
                .selected_text(if self.hotseat_options.first_team == 0 {
                    "Original order".to_owned()
                } else {
                    format!("Starting team {}", self.hotseat_options.first_team)
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.hotseat_options.first_team, 0, "Original order");
                    for team in 1..=team_count {
                        ui.selectable_value(
                            &mut self.hotseat_options.first_team,
                            team as u8,
                            format!("Starting team {team}"),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
            scroll_focused(&order);
        });
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            let label = bounded_label(ui, "Initial grenade fuse (seconds)");
            let value =
                ui.add(ui::DragValue::new(&mut self.hotseat_options.fuse_seconds).range(1..=5));
            scroll_focused(&value.labelled_by(label.id));
        });
        let banks_ready = self.ensure_bank_audio_loaded();
        let can_start = self.hotseat.factory.is_some()
            && self.hotseat.preparation.is_none()
            && !self.worker.busy()
            && banks_ready;
        let start = ui.add_enabled(can_start, ui::Button::new("Start match"));
        if self.hotseat.focus_start && can_start {
            start.request_focus();
            start.scroll_to_me(Some(ui::Align::Center));
            self.hotseat.focus_start = false;
        }
        scroll_focused(&start);
        let clicked = start.clicked();
        if clicked {
            self.hotseat.message = self.start_hotseat().err().unwrap_or_default();
        }
        if self.hotseat.factory.is_none() {
            bounded_label(ui, ENGINE_UNAVAILABLE);
        }
        if !self.hotseat.message.is_empty() {
            ui.push_id("hotseat-start-status", |ui| {
                let message = bounded_label(ui, &self.hotseat.message);
                // The stable node stays polite/atomic; unchanged text produces
                // no value change on redraw or simulation ticks.
                ui.ctx().accesskit_node_builder(message.id, |node| {
                    node.set_live(ui::accesskit::Live::Polite);
                    node.set_live_atomic();
                });
                if clicked {
                    ui.scroll_to_rect(start.rect.union(message.rect), Some(ui::Align::Center));
                }
            });
        }
    }

    fn hotseat_menu_ui(&mut self, ui: &mut ui::Ui, hud: &HotseatHud, faulted: bool) {
        if let Some(owner) = self.hotseat.active.as_ref().map(|active| active.id) {
            let before = crate::desktop::match_ui::match_menu_is_open(ui.ctx(), owner);
            let draw_enabled = self
                .hotseat
                .active
                .as_ref()
                .is_some_and(|active| active.runtime.draw_request_available());
            let sudden_death_enabled = self
                .hotseat
                .active
                .as_ref()
                .is_some_and(|active| active.runtime.sudden_death_request_available());
            // The modern menu draws the immersive match's menu (menu/match_menu.rs).
            let request =
                if self.menu.enabled && self.game_input.immersive && !self.game_input.controls_open
                {
                    let wins = crate::desktop::menu::match_menu_wins(
                        self.shell.app().round_series(),
                        &hud.teams,
                    );
                    self.modern_match_menu(
                        ui,
                        owner,
                        !faulted,
                        draw_enabled,
                        sudden_death_enabled,
                        wins,
                    )
                } else {
                    crate::desktop::match_ui::match_menu(
                        ui,
                        owner,
                        !faulted,
                        draw_enabled,
                        sudden_death_enabled,
                        self.shell.app().round_series(),
                        &hud.teams,
                    )
                };
            if let Some(marker) = crate::desktop::match_ui::match_menu_marker(ui.ctx(), owner)
                && let Some(active) = &mut self.hotseat.active
            {
                let painter = ui
                    .ctx()
                    .layer_painter(marker.layer)
                    .with_clip_rect(marker.clip);
                match active
                    .runtime
                    .draw_match_menu_marker(&painter, marker.position)
                {
                    Ok(true) => ui
                        .ctx()
                        .set_hover_cursor(marker.response, ui::CursorIcon::Hidden),
                    Ok(false) => {}
                    Err(error) => {
                        self.hotseat.message =
                            format!("Original menu cursor is unavailable: {error}")
                    }
                }
            }
            let after = crate::desktop::match_ui::match_menu_is_open(ui.ctx(), owner);
            if before != after
                && let Some(active) = self.hotseat.active.as_mut()
                && let Err(error) = active.runtime.match_menu_changed(after)
            {
                crate::desktop::match_ui::close_match_menu(ui.ctx(), owner);
                self.hotseat.message = error;
                //446f8b: a refused menu entry plays the gain-scaled WarningBeep.
                if after {
                    self.presentation_effect([0x54, 8, 0x10000, 0x10000, 0]);
                }
            }
            if let Some(words) = crate::desktop::match_ui::take_match_menu_cue(ui.ctx(), owner) {
                self.presentation_effect(words);
            }
            if let Some(request) = request
                && self.hotseat.active.as_ref().map(|active| active.id) == Some(request.owner)
            {
                match request.command {
                    crate::desktop::match_ui::MatchMenuCommand::SuddenDeath => {
                        self.hotseat_action(HotseatAction::RequestSuddenDeath)
                    }
                    crate::desktop::match_ui::MatchMenuCommand::Draw => {
                        self.hotseat_action(HotseatAction::ForceDraw)
                    }
                    crate::desktop::match_ui::MatchMenuCommand::Quit => self.back(),
                }
            }
        }
    }

    fn immersive_hotseat_ui(&mut self, root: &mut ui::Ui, hud: &HotseatHud) {
        self.classic_overlays_ui(root, hud);
        ui::CentralPanel::default().frame(ui::Frame::NONE).show(root, |ui| {
            if self.action_replay_ui(ui) { return; }
            let rect = ui.available_rect_before_wrap();
            let id = ui::Id::new((self.shell.app().session().map(FrozenSession::id), "gameplay-world"));
            let mut response = ui.interact(rect, id, ui::Sense::focusable_noninteractive());
            // worms2.exe hides the OS pointer (ShowCursor(FALSE)) and draws
            // its own world pointers. Over the live battlefield hide it too;
            // pointer-driven weapon/chat panels and menus keep the arrow.
            if self.game_input.world_active
                && !self.game_input.classic_ui.weapons
                && !self.game_input.classic_ui.chat
            {
                response = response.on_hover_cursor(ui::CursorIcon::Hidden);
            }
            self.game_input.focus = Some(id);
            if self.game_input.world_active && !ui.ctx().text_edit_focused() {
                response.request_focus();
            }
            response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Image, true, "Match landscape; game controls active. Escape opens the match menu; Ctrl+F10 opens command navigation."));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.remove_action(ui::accesskit::Action::Click);
            });
            if let Some(active) = &mut self.hotseat.active { active.runtime.draw(ui); }
            self.hotseat_menu_ui(ui, hud, false);
            let painter = ui.painter();
            if response.has_focus()
                && self.game_input.world_active
                && self.shell.app().session().is_some_and(|session| {
                    !crate::desktop::match_ui::match_menu_is_open(ui.ctx(), session.id())
                })
                && !self.game_input.classic_ui.weapons
                && !self.game_input.classic_ui.chat
            {
                // A two-tone outer edge identifies the actual world focus
                // without covering the original HUD or adding a focus stop.
                for (width, colour) in
                    [(2.0, ui::Color32::BLACK), (1.0, ui::Color32::WHITE)]
                {
                    painter.rect_stroke(
                        rect, 0.0, ui::Stroke::new(width, colour), ui::StrokeKind::Inside,
                    );
                }
            }
            painter.text(rect.right_top() + ui::vec2(-12.0, 10.0), ui::Align2::RIGHT_TOP,
                "Esc: menu   Ctrl+F10: controls", ui::FontId::proportional(13.0), ui::Color32::WHITE);
            if !self.hotseat.message.is_empty() {
                painter.text(rect.left_bottom() + ui::vec2(12.0, -12.0), ui::Align2::LEFT_BOTTOM,
                    &self.hotseat.message, ui::FontId::proportional(15.0), ui::Color32::WHITE);
            }
            // Comfort captions: sound and match descriptions in play.
            if crate::ui_display::Comfort::current(ui.ctx()).is_some_and(|comfort| comfort.captions)
                && let Some(active) = &self.hotseat.active
            {
                crate::desktop::comfort::caption_overlay(ui, rect, &active.captions.overlay_lines());
            }
        });
    }

    pub(in crate::desktop) fn hotseat_ui(&mut self, ui: &mut ui::Ui) {
        let Some(active) = &self.hotseat.active else {
            return;
        };
        let hud = active.hud.clone();
        let result = active.result.clone();
        let is_results = result.is_some();
        let faulted = active.faulted;
        let immersive = self.game_input.immersive && !self.game_input.controls_open && !is_results;
        ui.ctx()
            .data_mut(|data| data.insert_temp(ui::Id::new("immersive-match"), immersive));
        // The modern menu draws Results while it is on (menu/results.rs).
        if is_results && self.modern_menu(ui) {
            return;
        }
        if immersive && !faulted {
            self.immersive_hotseat_ui(ui, &hud);
            return;
        }
        if !is_results && !faulted {
            self.classic_overlays_ui(ui, &hud);
        }
        let central = ui::CentralPanel::default();
        let reviewing = self
            .action_replay_status()
            .is_some_and(|status| status.viewing);
        let central = if (is_results && !self.mission_active()) || reviewing {
            central.frame(ui::Frame::NONE)
        } else {
            central
        };
        central.show(ui, |ui| {
            let phase_id = if is_results {
                "hotseat-results-content"
            } else {
                "hotseat-match-content"
            };
            ui.push_id(phase_id, |ui| {
                // Active playback keeps input/drawing priority. Its idle
                // history controls belong inside the Results details page.
                if !faulted
                    && (!is_results || self.action_replay_status().is_some_and(|status| status.viewing))
                    && self.action_replay_ui(ui) {
                    return;
                }
                //Keep current projectile, hazard and weapon status visible
                //while keyboard/controller focus scrolls the action list.
                if !is_results
                    && !faulted
                    && let Some(active) = &mut self.hotseat.active
                {
                    ui::ScrollArea::vertical()
                        .id_salt("hotseat-status")
                        .max_height((ui.available_height() * 0.4).max(ui.spacing().interact_size.y))
                        .min_scrolled_height(0.0)
                        .show(ui, |ui| {
                    active.runtime.draw_status(ui);
                    ui.add(ui::Label::new(format!("Time: {}", hud.time)).wrap());
                    ui.horizontal_wrapped(|ui| {
                        for text in [
                            format!("Wind: {}", hud.wind),
                            format!("Aim: {}", hud.aim),
                            format!(
                                "{}: {}",
                                if hud
                                    .selected_weapon
                                    .is_some_and(|weapon| matches!(weapon.value(), 9..=12))
                                {
                                    "Shots"
                                } else {
                                    "Charge"
                                },
                                hud.charge
                            ),
                            format!("Fuse: {}", hud.fuse),
                        ] {
                            let label = ui.label(&text);
                            if text.starts_with("Fuse:") {
                                ui.ctx().accesskit_node_builder(label.id, |node| {
                                    node.set_live(ui::accesskit::Live::Polite);
                                    node.set_live_atomic();
                                });
                            }
                        }
                    });
                    });
                }
                        if let Some(result) = result {
                            if self.mission_active() {
                                // Preserve the mission owner's existing independent presentation.
                                ui::ScrollArea::vertical().id_salt(phase_id)
                                    .min_scrolled_height(ui.spacing().interact_size.y).show(ui, |ui| {
                                        self.mission_results_status(ui);
                                        if hotseat_button(ui, "Back to mission menu").clicked() { self.back(); }
                                    });
                                return;
                            }
                            let Some(session) = self.shell.app().session() else {
                                ui.label("The completed session is absent. Results are retained.");
                                return;
                            };
                            let owner = crate::desktop::match_ui::ResultsOwner {
                                session: session.id(),
                                report: result.report,
                            };
                            let request: Option<crate::desktop::match_ui::ResultsRequest> =
                                crate::desktop::match_ui::results_controls(
                                    ui,
                                    Some(&self.menu_panel),
                                    crate::desktop::match_ui::ResultsView {
                                        owner,
                                        continuation: if self.multiplayer.in_match() {None} else {self.shell.imported_teams().and_then(|pool|pool.selected(self.shell.team_selectors()).ok()).map(|selected|crate::desktop::match_ui::BetweenRoundView {
                                            terrain:self.scene_texture.as_ref(),
                                            cpu_words:std::array::from_fn(|index|selected.get(index).zip(self.shell.app().draft().teams.get(index)).map(|(team,selection)|(selection.team,team.record.cpu_raw()))),
                                        })},
                                        hud: &hud,
                                        result: &result,
                                        series: self.shell.app().round_series(),
                                        completed_seed: session.seed().value,
                                        factory_available: self.hotseat.factory.is_some()
                                            && !self.multiplayer.in_match(),
                                        resource_busy: self.worker.busy() || self.hotseat.preparation.is_some(),
                                        message: &self.hotseat.message,
                                        restore_focus: std::mem::take(
                                            &mut self.hotseat.focus_results,
                                        ),
                                        captions: self
                                            .hotseat
                                            .active
                                            .as_ref()
                                            .map(|active| &active.captions),
                                    },
                                    &mut self.hotseat.rematch_seed,
                                );
                            if let Some(event)=crate::desktop::match_ui::take_between_round_cue(ui.ctx(),owner) {self.request_frontend_control_waveform(event);}
                            // Read-only diagnostics and their existing save retry live only
                            // in the deliberately selected details viewport, after snapshot
                            // borrows end. They never push the report down the screen.
                            crate::desktop::match_ui::results_details(ui, owner, |ui| {
                                if !faulted { self.action_replay_ui(ui); }
                                self.competition_results_status(ui);
                                crate::round_series::stockpiling::draw_supplies(ui, &self.shell);
                                if let Some(series) = self.shell.app().round_series() {
                                    let names = hud.teams.iter().map(|team| (team.id, team.name.as_str()))
                                        .collect::<Vec<_>>();
                                    crate::round_series::draw_history(ui, series, &names);
                                }
                                if let Some(active) = &self.hotseat.active { active.captions.draw(ui); }
                            });
                            if let Some(request) = request {
                                self.dispatch_results_request(ui.ctx(), request);
                            }
                        } else {
                ui::ScrollArea::vertical()
                    .id_salt(phase_id)
                    // The status header can leave less than egui's default64pt
                    // minimum. Keep the viewport within the actual space while
                    // retaining enough height for one complete action button.
                    .min_scrolled_height(ui.spacing().interact_size.y)
                    .show(ui, |ui| {
                            // The ordinary world, including its committed HUD,
                            // precedes the accessible command controls. It no
                            // longer starts below the complete weapon list.
                            if !faulted {
                                if !self.hotseat.active.as_ref().is_some_and(|active| {
                                    crate::desktop::match_ui::match_menu_is_open(ui.ctx(), active.id)
                                }) {
                                    self.game_control_focus(ui);
                                }
                                if let Some(active) = &mut self.hotseat.active {
                                    ui.push_id("hotseat-world", |ui| active.runtime.draw(ui));
                                }
                                if let Some(captions) = self.hotseat_captions() {
                                    ui.push_id("hotseat-captions", |ui| captions.draw(ui));
                                }
                            }
                            ui.push_id("hotseat-navigation", |ui| self.hotseat_menu_ui(ui, &hud, faulted));
                            ui.heading("Local hotseat");
                            if self.shell.option_projection().is_some_and(|options| options.projection().artillery_flag()) {
                                ui.label("Artillery: ground walking and jumps are disabled. Weapons, tools and forced movement keep their normal rules.");
                            }
                            for (index, team) in hud.teams.iter().enumerate() {
                                ui.label(format!(
                                    "Team {}: {} · Health: {}",
                                    index + 1,
                                    team.name,
                                    team.health
                                ));
                            }
                            if let Some(active) = &hud.active {
                                let team = hud
                                    .teams
                                    .iter()
                                    .find(|team| team.id == active.team)
                                    .unwrap();
                                ui.label(format!(
                                    "Active worm: {} · Team: {} · Health: {}",
                                    active.name, team.name, active.health
                                ));
                            }
                            if !self.hotseat.turn_notice.is_empty() {
                                ui.push_id("hotseat-turn-notice", |ui| {
                                    let notice = ui.label(&self.hotseat.turn_notice);
                                    ui.ctx().accesskit_node_builder(notice.id, |node| {
                                        node.set_live(ui::accesskit::Live::Polite);
                                        node.set_live_atomic();
                                    });
                                });
                            }
                            self.bank_panel.draw_match_audio_notice(ui);
                            let menu_open = self.hotseat.active.as_ref().is_some_and(|active| {
                                crate::desktop::match_ui::match_menu_is_open(ui.ctx(), active.id)
                            });
                            let mut controls = ui::UiBuilder::new().id_salt("hotseat-action-controls");
                            if faulted || menu_open { controls = controls.disabled(); }
                            ui.scope_builder(controls, |ui| {
                                let runtime = self
                                    .hotseat
                                    .active
                                    .as_ref()
                                    .map(|active| active.runtime.as_ref());
                                //Use the SAME committed runtime feedback as the
                                //status line. Do not duplicate selector eligibility
                                //here; action admission still checks owner/state.
                                let bounce_available = ["Low bounce", "High bounce"]
                                    .iter()
                                    .any(|label| hud.fuse.ends_with(label));
                                if let Some(action) = if self.game_input.applied.classic { None }
                                    else { crate::desktop::match_ui::weapon_palette(ui, &hud, runtime) }
                                {
                                    self.hotseat_action(action);
                                }
                                ui.add_enabled_ui(!hud.paused, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let can_select =
                                            self.hotseat.active.as_ref().is_some_and(|active| {
                                                active.runtime.manual_worm_selection_available()
                                            });
                                        let next = ui
                                            .add_enabled_ui(can_select, |ui| {
                                                hotseat_button(ui, "Select next worm")
                                            })
                                            .inner;
                                        if next.clicked() && can_select {
                                            self.hotseat_action(HotseatAction::CycleWorm);
                                        }
                                        let can_select =
                                            self.hotseat.active.as_ref().is_some_and(|active| {
                                                active.runtime.manual_worm_selection_available()
                                            });
                                        let next = ui
                                            .add_enabled_ui(can_select, |ui| {
                                                hotseat_button(ui, "Select next worm")
                                            })
                                            .inner;
                                        if next.clicked() && can_select {
                                            self.hotseat_action(HotseatAction::CycleWorm);
                                        }
                                        for (label, action) in [
                                            ("Aim up", HotseatAction::AimUp),
                                            ("Aim down", HotseatAction::AimDown),
                                            ("Change fuse", HotseatAction::CycleFuse),
                                            ("Low bounce", HotseatAction::SetBounce(false)),
                                            ("High bounce", HotseatAction::SetBounce(true)),
                                            ("Start charge", HotseatAction::BeginCharge),
                                            ("Fire", HotseatAction::ReleaseFire),
                                            ("Skip turn", HotseatAction::Skip),
                                            ("Surrender team", HotseatAction::Surrender),
                                        ] {
                                            if action == HotseatAction::Surrender
                                                && hud.active.is_none()
                                            {
                                                continue;
                                            }
                                            if matches!(action, HotseatAction::SetBounce(_))
                                                && !bounce_available
                                            {
                                                continue;
                                            }
                                            let firearm =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 9..=16 | 28)
                                                });
                                            let animal =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 19 | 20 | 35 | 41..=43)
                                                });
                                            let strike =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(
                                                        weapon.value(),
                                                        21..=24 | 36 | 39 | 40 | 44
                                                    )
                                                });
                                            let terrain_tool =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 25..=27)
                                                });
                                            let special_single =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 47 | 48)
                                                });
                                            let mobility =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 30..=32)
                                                });
                                            let rope = hud
                                                .selected_weapon
                                                .is_some_and(|weapon| weapon.value() == 29);
                                            let rope_attached =
                                                hud.charge.starts_with("Rope attached");
                                            let rope_released =
                                                hud.charge.starts_with("Rope released");
                                            let placed =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 17 | 18 | 38)
                                                });
                                            let attached_placed =
                                                hud.selected_weapon.is_some_and(|weapon| {
                                                    matches!(weapon.value(), 17 | 18 | 34 | 38)
                                                }) && hud.charge.starts_with("Attached ·");
                                            if (firearm
                                                || animal
                                                || strike
                                                || placed
                                                || terrain_tool
                                                || special_single
                                                || mobility)
                                                && matches!(
                                                    action,
                                                    HotseatAction::ReleaseFire
                                                        | HotseatAction::CycleFuse
                                                )
                                            {
                                                continue;
                                            }
                                            if attached_placed
                                                && action == HotseatAction::ReleaseFire
                                            {
                                                continue;
                                            }
                                            if (rope || rope_attached || rope_released)
                                                && matches!(
                                                    action,
                                                    HotseatAction::ReleaseFire
                                                        | HotseatAction::CycleFuse
                                                )
                                            {
                                                continue;
                                            }
                                            if rope
                                                && rope_attached
                                                && action == HotseatAction::BeginCharge
                                            {
                                                continue;
                                            }
                                            if !rope_attached
                                                && (strike
                                                    || placed
                                                    || hud.selected_weapon.is_some_and(|weapon| {
                                                        matches!(weapon.value(), 26 | 27)
                                                    }))
                                                && matches!(
                                                    action,
                                                    HotseatAction::AimUp | HotseatAction::AimDown
                                                )
                                            {
                                                continue;
                                            }
                                            let flying = animal && hud.charge.starts_with("Flying");
                                            if animal
                                                && !flying
                                                && !rope_attached
                                                && matches!(
                                                    action,
                                                    HotseatAction::AimUp | HotseatAction::AimDown
                                                )
                                            {
                                                continue;
                                            }
                                            let label = if rope_attached && label == "Aim up" {
                                                "Reel in"
                                            } else if rope_attached && label == "Aim down" {
                                                "Reel out"
                                            } else if rope_released && label == "Start charge" {
                                                "Re-fire rope"
                                            } else if rope && label == "Start charge" {
                                                "Fire rope"
                                            } else if rope_attached && label == "Start charge" {
                                                "Use selected weapon"
                                            } else if flying && label == "Aim up" {
                                                "Steer left"
                                            } else if flying && label == "Aim down" {
                                                "Steer right"
                                            } else if strike && label == "Start charge" {
                                                "Call strike"
                                            } else if attached_placed && label == "Start charge" {
                                                if placed {
                                                    "Drop explosive"
                                                } else {
                                                    "Throw grenade"
                                                }
                                            } else if placed && label == "Start charge" {
                                                "Place explosive"
                                            } else if mobility && label == "Start charge" {
                                                match hud
                                                    .selected_weapon
                                                    .map(|weapon| weapon.value())
                                                {
                                                    Some(30) => "Use bungee",
                                                    Some(31) => "Open parachute",
                                                    Some(32) => "Teleport to target",
                                                    _ => unreachable!("checked mobility selector"),
                                                }
                                            } else if label == "Start charge"
                                                && hud
                                                    .selected_weapon
                                                    .is_some_and(|weapon| weapon.value() == 47)
                                            {
                                                "Activate Nuclear Bomb"
                                            } else if label == "Start charge"
                                                && hud
                                                    .selected_weapon
                                                    .is_some_and(|weapon| weapon.value() == 48)
                                            {
                                                "Fire Magic Bullet"
                                            } else if animal && label == "Start charge" {
                                                "Deploy / control animal"
                                            } else if firearm && label == "Start charge" {
                                                "Fire"
                                            } else if terrain_tool && label == "Start charge" {
                                                if hud
                                                    .selected_weapon
                                                    .is_some_and(|weapon| weapon.value() == 27)
                                                {
                                                    "Place girder"
                                                } else {
                                                    "Dig / stop digging"
                                                }
                                            } else if label == "Start charge"
                                                && hud
                                                    .selected_weapon
                                                    .is_some_and(|weapon| weapon.value() == 33)
                                            {
                                                "Charge / detonate Super Banana"
                                            } else {
                                                label
                                            };
                                            if hotseat_button(ui, label).clicked() {
                                                self.hotseat_action(action);
                                            }
                                        }
                                    });
                                });
                                if hotseat_button(ui, if hud.paused { "Resume" } else { "Pause" })
                                    .clicked()
                                {
                                    self.hotseat_action(HotseatAction::SetPaused(!hud.paused));
                                }
                            });
                            if self.game_input.classic_ui.weapons
                                && let Some(reason) = crate::desktop::match_ui::weapon_palette_diagnostic(ui.ctx())
                            {
                                ui.small(reason);
                            }
                        if let Some(reason) = crate::desktop::match_ui::announcement_diagnostic(ui.ctx()) {
                            ui.small(reason);
                        }
                        if !is_results && !self.hotseat.message.is_empty() {
                            ui.push_id("hotseat-action-status", |ui| {
                                let status = ui.add(ui::Label::new(&self.hotseat.message).wrap());
                                ui.ctx().accesskit_node_builder(status.id, |node| {
                                    node.set_live(ui::accesskit::Live::Polite);
                                    node.set_live_atomic();
                                });
                            });
                        }
                        if !is_results
                            && !self.hotseat.active.as_ref().is_some_and(|active| {
                                crate::desktop::match_ui::match_menu_is_open(ui.ctx(), active.id)
                            })
                            && hotseat_button(ui, "End match and return to setup").clicked()
                        {
                            self.back();
                        }
                    });
                        }
            });
        });
    }

    /// Carry out a Results request through the existing rematch and Back
    /// owners; the original report and the modern menu share this.
    pub(in crate::desktop) fn dispatch_results_request(
        &mut self,
        ctx: &ui::Context,
        request: crate::desktop::match_ui::ResultsRequest,
    ) {
        // A late UI event cannot continue another terminal owner.
        if self.shell.app().session().map(FrozenSession::id) != Some(request.owner.session)
            || self
                .hotseat
                .active
                .as_ref()
                .and_then(|active| active.result.as_ref())
                .map(|result| result.report)
                != Some(request.owner.report)
        {
            return;
        }
        match request.command {
            crate::desktop::match_ui::ResultsCommand::Continue(choice) => {
                let reuse = match choice {
                    RematchSeed::ReuseResolved => true,
                    RematchSeed::Explicit(seed) => {
                        self.hotseat.rematch_seed = seed.to_string();
                        false
                    }
                };
                let error = self.rematch_hotseat(reuse).err();
                self.finish_or_defer_preparation_request(ctx, request, error.as_deref());
                self.hotseat.message = error.unwrap_or_default();
            }
            crate::desktop::match_ui::ResultsCommand::ContinueOriginal => {
                self.hotseat.rematch_seed.clear();
                let error = self.rematch_hotseat(false).err();
                self.finish_or_defer_preparation_request(ctx, request, error.as_deref());
                self.hotseat.message = error.unwrap_or_default();
            }
            crate::desktop::match_ui::ResultsCommand::BackToSetup => {
                if self.multiplayer.in_match() {
                    self.return_to_lobby();
                } else {
                    self.back();
                }
            }
        }
    }

    /// The completed round Results shows, unless the match faulted.
    pub(in crate::desktop) fn results_round(&self) -> Option<(&HotseatHud, &HotseatResult)> {
        let active = self
            .hotseat
            .active
            .as_ref()
            .filter(|active| !active.faulted)?;
        Some((&active.hud, active.result.as_ref()?))
    }

    /// The rematch seed typed on Results, shared with the original report.
    pub(in crate::desktop) fn results_seed(&mut self) -> &mut String {
        &mut self.hotseat.rematch_seed
    }

    /// A new terminal asked Results for focus (once).
    pub(in crate::desktop) fn take_results_focus(&mut self) -> bool {
        std::mem::take(&mut self.hotseat.focus_results)
    }
}

pub(in crate::desktop) fn scroll_focused(response: &ui::Response) {
    if response.gained_focus()
        || (response.has_focus() && !response.interact_rect.contains_rect(response.rect))
    {
        response.scroll_to_me(Some(ui::Align::Center));
    }
}

fn hotseat_button(ui: &mut ui::Ui, label: &str) -> ui::Response {
    let response = ui.button(label);
    scroll_focused(&response);
    response
}
