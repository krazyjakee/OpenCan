//! Original 245/246 between-round pages after Results.

use super::*;

///488566/4886c6: selected team names and actual completed-round victories.
/// Item rows and sortable headers are runtime children of1250.
fn between_team_list(
    ui: &mut ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    rect: ui::Rect,
    state: &mut room::BetweenRoundState,
) -> Option<u32> {
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    controls::at(ui, rect.shrink(2.0), "network-between-teams", |ui| {
        let width = ui.available_width();
        let split = (width * 2.0 / 3.0).floor();
        let header_height = 18.0;
        let (header, _) =
            ui.allocate_exact_size(ui::vec2(width, header_height), ui::Sense::hover());
        for (sort, label, bounds) in [
            (
                false,
                panel.original_string(150).unwrap_or("Team"),
                ui::Rect::from_min_size(header.min, ui::vec2(split, header_height)),
            ),
            (
                true,
                panel.original_string(296).unwrap_or("Victories"),
                ui::Rect::from_min_size(
                    header.min + ui::vec2(split, 0.0),
                    ui::vec2(width - split, header_height),
                ),
            ),
        ] {
            if controls::button(
                ui,
                bounds,
                ("network-between-sort", sort),
                label,
                true,
                false,
            )
            .clicked()
            {
                state.sort_wins = sort;
            }
        }
        let mut order: Vec<usize> = (0..state.teams.len()).collect();
        order.sort_by(|left, right| {
            if state.sort_wins {
                state.teams[*right]
                    .wins
                    .cmp(&state.teams[*left].wins)
                    .then_with(|| state.teams[*left].name.cmp(&state.teams[*right].name))
            } else {
                state.teams[*left].name.cmp(&state.teams[*right].name)
            }
        });
        let mut cue = None;
        ui::ScrollArea::vertical()
            .id_salt("network-between-team-rows")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut responses = Vec::new();
                for index in &order {
                    let team = &state.teams[*index];
                    let (_, bounds) = ui.allocate_space(ui::vec2(ui.available_width(), 17.0));
                    let response = ui.interact(bounds, ui.id().with(*index), ui::Sense::click());
                    let selected = state.selected_team == Some(*index);
                    let palette = controls::classic_selection(ui);
                    if selected {
                        ui.painter().rect_filled(bounds, 0.0, palette.bg_fill);
                    }
                    let ink = if selected {
                        palette.stroke.color
                    } else {
                        ui::Color32::BLACK
                    };
                    let painter = ui
                        .painter()
                        .with_clip_rect(bounds.intersect(ui.clip_rect()));
                    let mut name_x = bounds.left() + 2.0;
                    if let Some((texture, frame)) =
                        crate::desktop::team_editor::rankings::controller_icon(team.cpu).and_then(
                            |frame| {
                                panel
                                    .original_icon_texture(244)
                                    .map(|texture| (texture, frame))
                            },
                        )
                    {
                        painter.image(
                            texture.id(),
                            ui::Rect::from_min_size(bounds.min, ui::vec2(32.0, 16.0)),
                            ui::Rect::from_min_max(
                                ui::pos2(f32::from(frame) / 5.0, 0.0),
                                ui::pos2(f32::from(frame + 1) / 5.0, 1.0),
                            ),
                            ui::Color32::WHITE,
                        );
                        name_x += 32.0;
                    }
                    let font = controls::font_roles::current(ui);
                    painter.text(
                        ui::pos2(name_x, bounds.top()),
                        ui::Align2::LEFT_TOP,
                        &team.name,
                        font.clone(),
                        ink,
                    );
                    let wins = team
                        .wins
                        .map_or_else(|| "Unavailable".to_owned(), |wins| wins.to_string());
                    painter.text(
                        bounds.min + ui::vec2(split, 0.0),
                        ui::Align2::LEFT_TOP,
                        &wins,
                        font,
                        ink,
                    );
                    response
                        .widget_info(|| controls::selected_info(&team.name, &response, selected));
                    controls::selection_semantics(ui, &response, selected, false);
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_value(format!("Round victories: {wins}"))
                    });
                    controls::selection_focus(ui, &response, selected);
                    cue = cue.or_else(|| row_cue(ui, &response, ListKind::Report));
                    if response.clicked() {
                        state.selected_team = Some(*index);
                    }
                    responses.push(response);
                }
                if let Some(index) = controls::list_navigation(ui, &responses) {
                    state.selected_team = Some(order[index]);
                    cue = Some(25);
                }
                controls::list_semantics(ui, "Network between-round teams", &responses, false);
            });
        cue
    })
}

impl DesktopShell {
    ///435b04/43b46c→422f39 page9/10: original245/246 after Results.
    /// The initial203/205 lobby remains a separate retained page.
    pub(super) fn between_round_page(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let Some(view) = self.lobby_view() else {
            return;
        };
        let layout = Layout::new(&self.menu_panel, if view.host { 245 } else { 246 }, origin);
        layout.apply_font(ui);
        if let Some(background) = self.menu_panel.original_texture(248) {
            let size = background.size_vec2();
            let height = (size.y - 20.0).max(0.0);
            ui.painter().image(
                background.id(),
                ui::Rect::from_min_size(origin, ui::vec2(size.x, height)),
                ui::Rect::from_min_max(ui::pos2(0.0, (20.0 / size.y).min(1.0)), ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
        let tabs = if view.host {
            [10, 9, 293, 130]
        } else {
            [7, 9, 293, 130]
        };
        let history = if view.host {
            [16, 27, 280, 88]
        } else {
            [13, 27, 280, 88]
        };
        let members = if view.host {
            [307, 9, 102, 130]
        } else {
            [304, 9, 102, 130]
        };
        let entry = if view.host {
            [16, 119, 280, 13]
        } else {
            [13, 119, 280, 13]
        };
        let preview = if view.host {
            [207, 144, 147, 55]
        } else {
            [246, 144, 160, 55]
        };
        let roster = if view.host {
            [10, 144, 190, 55]
        } else {
            [7, 144, 232, 55]
        };
        let state = self
            .multiplayer
            .between_round
            .as_mut()
            .expect("selected between-round page");
        if let Some(setup) = &view.setup {
            state.observe(setup, None);
        }
        state.recipients.retain(|peer| {
            *peer != view.local && view.members.iter().any(|member| member.peer == *peer)
        });
        let private =
            |line: &crate::network_chat::ChatLine| line.colour == w2_net::chat::ChatColour::Private;
        let mut cue = None;
        if view.chat_revision > state.seen_chat
            && let Some(latest) = view.chat.last()
        {
            if !latest.own && state.private_board != private(latest) {
                cue = Some(if private(latest) { 12 } else { 13 });
            }
            state.private_board = private(latest);
        }
        state.seen_chat = view.chat_revision;
        for (private, id, fallback, x) in [(false, 251, "Public", 0), (true, 252, "Private", 60)] {
            let response = controls::selection_button(
                ui,
                tab_rect(&layout, 1206, tabs, x, 60, 12),
                ("network-between-board", private),
                self.menu_panel.original_string(id).unwrap_or(fallback),
                true,
                state.private_board == private,
            );
            layout.track(1206, &response);
            controls::resource_hint(
                ui,
                &response,
                self.menu_panel
                    .original_string(if private { 276 } else { 275 }),
            );
            if response.clicked() && state.private_board != private {
                state.private_board = private;
                cue = Some(9);
            }
        }
        let board: Vec<_> = view
            .chat
            .iter()
            .filter(|line| private(line) == state.private_board)
            .cloned()
            .collect();
        let board_id = if state.private_board { 1191 } else { 1185 };
        layout.capture(ui, board_id, |ui| {
            chat_box(ui, layout.control(board_id, history), &board)
        });
        let mut sorted: Vec<_> = view.members.iter().collect();
        sorted.sort_by(|left, right| left.name.cmp(&right.name));
        let icons: Vec<_> = sorted
            .iter()
            .map(|member| {
                Some(PlayerIcon {
                    nation: member.nation,
                    teams: None,
                    checked: Some(!state.private_board || state.recipients.contains(&member.peer)),
                })
            })
            .collect();
        let rows: Vec<_> = sorted
            .iter()
            .map(|member| {
                (
                    member.name.clone(),
                    state.private_board && state.recipients.contains(&member.peer),
                    !state.private_board || member.peer != view.local,
                )
            })
            .collect();
        if let Some(index) = layout.capture(ui, 1187, |ui| {
            list_box_with_nations(
                ui,
                layout.control(1187, members),
                "network-between-members",
                &rows,
                Some((&self.menu_panel, &icons)),
            )
        }) && state.private_board
            && sorted[index].peer != view.local
        {
            let peer = sorted[index].peer;
            if let Some(index) = state
                .recipients
                .iter()
                .position(|selected| *selected == peer)
            {
                state.recipients.remove(index);
                cue = Some(10);
            } else if state.recipients.len() < 14 {
                state.recipients.push(peer);
                cue = Some(10);
            }
        }
        let response = limited_edit(
            ui,
            layout.control(1194, entry),
            "network-between-chat-entry",
            "Message",
            &mut self.multiplayer.chat,
            !view.starting,
            99,
        );
        layout.track(1194, &response);
        controls::resource_hint(ui, &response, self.menu_panel.original_string(248));
        let say = response.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter));
        let team_cue = layout.capture(ui, 1250, |ui| {
            between_team_list(ui, &self.menu_panel, layout.control(1250, roster), state)
        });
        cue = cue.or(team_cue);
        //The checked offered Setup owns presence even while preparation is in
        //flight; the coordinator's projection supplies accepted prepared pixels.
        self.read_only_network_landscape(ui, layout.control(1207, preview), view.setup.as_ref());
        let mut input = LobbyInput {
            say,
            ..Default::default()
        };
        if view.host {
            let go = art_button(
                ui,
                &self.menu_panel,
                layout.control(1066, [361, 144, 47, 55]),
                "network-between-go",
                "Go",
                !view.starting && view.blocker.is_none() && !self.room_pending(),
                [235, 237, 236],
            );
            layout.track(1066, &go);
            controls::resource_hint(ui, &go, self.menu_panel.original_string(267));
            if let Some(event) = controls::control_press_cue(ui, &go, 1066) {
                self.request_frontend_control_waveform(event);
            }
            input.start = go.clicked();
        }
        if let Some(event) = cue {
            self.request_frontend_waveform(event);
        }
        layout.finish(ui);
        self.multiplayer.lobby_state = Some(LobbySummary {
            host: view.host,
            ready: view.ready,
            blocker: view.blocker,
            setup: view.setup,
            starting: view.starting,
        });
        self.apply_lobby_input(input);
    }
}
