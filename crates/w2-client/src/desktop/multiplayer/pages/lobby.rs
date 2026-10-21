//! 203 for the host and 205 for a joined player, and the lobby input they apply.

use super::*;
use crate::StringErr;

impl DesktopShell {
    pub(super) fn lobby_view(&self) -> Option<LobbyView> {
        let starting = matches!(self.multiplayer.phase, Phase::Starting { .. });
        match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            } => Some(LobbyView {
                host: true,
                local: HOST_PEER,
                members: host.members().to_vec(),
                slots: host.slots().to_vec(),
                names: host
                    .setup()
                    .map(NetworkSetup::team_names)
                    .unwrap_or_default(),
                chat: host.chat_lines().cloned().collect(),
                chat_revision: host.chat_revision(),
                ready: host.members()[0].ready,
                blocker: host.start_blocker(),
                setup: host.setup().cloned(),
                starting,
            }),
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            } => {
                let local = guest.local_peer().unwrap_or(PeerId(0));
                let roster = guest.roster();
                Some(LobbyView {
                    host: false,
                    local,
                    members: roster
                        .map(|roster| roster.members.clone())
                        .unwrap_or_default(),
                    slots: roster
                        .map(|roster| roster.slots.clone())
                        .unwrap_or_default(),
                    names: guest
                        .setup()
                        .map(NetworkSetup::team_names)
                        .unwrap_or_default(),
                    chat: guest.chat_lines().cloned().collect(),
                    chat_revision: guest.chat_revision(),
                    ready: roster
                        .and_then(|roster| roster.members.iter().find(|m| m.peer == local))
                        .is_some_and(|member| member.ready),
                    blocker: None,
                    setup: guest.setup().cloned(),
                    starting,
                })
            }
            Phase::Menu | Phase::Match { .. } => None,
        }
    }

    /// 203 for the host, 205 for a joined player.
    pub(super) fn lobby_page(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let Some(view) = self.lobby_view() else {
            return;
        };
        let layout = Layout::new(&self.menu_panel, if view.host { 203 } else { 205 }, origin);
        layout.apply_font(ui);
        let mut input = LobbyInput::default();
        let enabled = !view.starting;
        // Players & Teams: each player, then the teams they play.
        let (group, tree) = if view.host {
            ([7, 7, 103, 107], [10, 16, 96, 93])
        } else {
            ([5, 6, 105, 107], [11, 15, 94, 93])
        };
        controls::group(
            ui,
            layout.control(if view.host { 1210 } else { 1204 }, group),
            "Players & Teams",
        );
        let mut rows = Vec::new();
        let mut peers = Vec::new();
        let mut nations = Vec::new();
        for member in view.members.iter().filter(|member| view.plays(member.peer)) {
            let marks = format!(
                "{}{}",
                if member.peer == HOST_PEER {
                    " (host)"
                } else {
                    ""
                },
                if member.ready { " — ready" } else { "" }
            );
            rows.push((
                format!("{}{marks}", member.name),
                self.multiplayer.selected_member == Some(member.peer),
                true,
            ));
            peers.push(Some(member.peer));
            nations.push(Some(PlayerIcon {
                nation: member.nation,
                checked: None,
                teams: Some(
                    view.slots
                        .iter()
                        .filter(|slot| slot.owner == SlotOwner::Peer(member.peer))
                        .count(),
                ),
            }));
            for (index, slot) in view.slots.iter().enumerate() {
                if slot.owner == SlotOwner::Peer(member.peer) {
                    rows.push((format!("    {}", view.team_name(index)), false, true));
                    peers.push(None);
                    nations.push(None);
                }
            }
        }
        for (index, slot) in view.slots.iter().enumerate() {
            if slot.owner == SlotOwner::Cpu {
                rows.push((format!("Computer: {}", view.team_name(index)), false, true));
                peers.push(None);
                nations.push(None);
            }
        }
        let (chosen, cue) = layout.capture(ui, 1195, |ui| {
            interactive_list(
                ui,
                layout.control(1195, tree),
                "multiplayer-players",
                &rows,
                Some((&self.menu_panel, &nations)),
                ListKind::Tree,
            )
        });
        if let Some(event) = cue {
            self.request_frontend_waveform(event);
        }
        if let Some(index) = chosen
            && let Some(Some(peer)) = peers.get(index)
        {
            self.multiplayer.selected_member = Some(*peer);
        }
        let selected = self
            .multiplayer
            .selected_member
            .filter(|peer| *peer != HOST_PEER && view.members.iter().any(|m| m.peer == *peer));
        if view.host {
            if layout
                .capture(ui, 1198, |ui| {
                    controls::button(
                        ui,
                        layout.control(1198, [8, 117, 99, 14]),
                        "multiplayer-dismiss-player",
                        "Dismiss",
                        enabled && selected.is_some_and(|peer| view.plays(peer)),
                        false,
                    )
                })
                .clicked()
            {
                input.dismiss = selected;
            }
        } else {
            let mine = view
                .slots
                .iter()
                .position(|slot| slot.owner == SlotOwner::Peer(view.local));
            if layout
                .capture(ui, 1198, |ui| {
                    controls::button(
                        ui,
                        layout.control(1198, [6, 116, 99, 14]),
                        "multiplayer-remove-team",
                        "Remove My Team",
                        enabled && mine.is_some(),
                        false,
                    )
                })
                .clicked()
            {
                input.release = mine;
            }
        }
        // Chat tab: the history list box and its entry line.
        let (_tab, history, entry) = if view.host {
            ([114, 10, 50, 12], [120, 28, 177, 81], [120, 112, 177, 13])
        } else {
            ([112, 9, 50, 12], [118, 27, 178, 82], [118, 112, 178, 13])
        };
        let chat_tab = controls::selection_button(
            ui,
            tab_rect(
                &layout,
                1206,
                if view.host {
                    [114, 10, 189, 121]
                } else {
                    [112, 9, 190, 121]
                },
                0,
                50,
                12,
            ),
            "multiplayer-chat-tab",
            "Chat",
            true,
            true,
        );
        layout.track(1206, &chat_tab);
        controls::resource_hint(ui, &chat_tab, None);
        layout.capture(ui, 1185, |ui| {
            chat_box(ui, layout.control(1185, history), &view.chat)
        });
        let response = edit(
            ui,
            layout.control(1194, entry),
            "multiplayer-chat-entry",
            "Message",
            &mut self.multiplayer.chat,
            true,
        );
        layout.track(1194, &response);
        controls::resource_hint(ui, &response, self.menu_panel.original_string(248));
        if response.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter)) {
            input.say = true;
        }
        // Having a Look: players without a team (spectators).
        let (group, list) = if view.host {
            ([308, 7, 104, 107], [311, 16, 96, 93])
        } else {
            ([305, 6, 106, 124], [310, 15, 95, 110])
        };
        controls::group(ui, layout.control(1205, group), "Having a Look");
        let watchers: Vec<_> = view
            .members
            .iter()
            .filter(|member| !view.plays(member.peer))
            .collect();
        let rows: Vec<_> = watchers
            .iter()
            .map(|member| {
                (
                    member.name.clone(),
                    self.multiplayer.selected_member == Some(member.peer),
                    true,
                )
            })
            .collect();
        let nations: Vec<_> = watchers
            .iter()
            .map(|member| {
                Some(PlayerIcon {
                    nation: member.nation,
                    teams: Some(0),
                    checked: None,
                })
            })
            .collect();
        if let Some(index) = layout.capture(ui, 1187, |ui| {
            list_box_with_nations(
                ui,
                layout.control(1187, list),
                "multiplayer-watchers",
                &rows,
                Some((&self.menu_panel, &nations)),
            )
        }) {
            self.multiplayer.selected_member = Some(watchers[index].peer);
        }
        if view.host
            && layout
                .capture(ui, 1199, |ui| {
                    controls::button(
                        ui,
                        layout.control(1199, [310, 117, 99, 14]),
                        "multiplayer-dismiss-watcher",
                        "Dismiss",
                        enabled && selected.is_some_and(|peer| !view.plays(peer)),
                        false,
                    )
                })
                .clicked()
        {
            input.dismiss = selected;
        }
        // Teams: the host's selected teams and who plays them. The host's
        // Settings tab replaces the list and Go (room.rs).
        if view.host {
            self.host_tabs(ui, &layout);
            self.door_button(ui, &layout, enabled);
        } else {
            self.joiner_tabs(ui, &layout);
        }
        let teams = if view.host {
            [11, 149, 295, 55]
        } else {
            [62, 148, 345, 55]
        };
        let settings = view.host && self.multiplayer.host_tab == room::HostTab::Settings;
        // Every joiner tab but Teams replaces the team list.
        let yours = !view.host && self.multiplayer.joiner_tab != own_teams::JoinerTab::Teams;
        if settings {
            self.settings_tab(ui, &layout, enabled);
        }
        let rows: Vec<_> = view
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let owner = match slot.owner {
                    SlotOwner::Open => "Open — select to play".to_owned(),
                    SlotOwner::Cpu => "Computer".to_owned(),
                    SlotOwner::Peer(peer) => view.member_name(peer),
                };
                let choosable = enabled
                    && (slot.owner == SlotOwner::Open || slot.owner == SlotOwner::Peer(view.local));
                (
                    format!("{}: {owner}", view.team_name(index)),
                    false,
                    choosable,
                )
            })
            .collect();
        if yours {
            self.own_teams_tab(ui, &layout, enabled, &rows);
        }
        if !settings && !yours {
            // 0x48868d: the team list's hover help (string 45).
            let hint = self
                .menu_panel
                .original_string(45)
                .unwrap_or("A list of the teams entered into the current game.")
                .to_owned();
            list_hint(ui, layout.control(1032, teams), "multiplayer-teams", &hint);
        }
        if !settings
            && !yours
            && let Some(index) = layout.capture(ui, 1032, |ui| {
                list_box(ui, layout.control(1032, teams), "multiplayer-teams", &rows)
            })
        {
            match view.slots[index].owner {
                SlotOwner::Open => input.claim = Some(index),
                SlotOwner::Peer(peer) if peer == view.local => input.release = Some(index),
                _ => {}
            }
        }
        let pending = view.host && self.room_pending();
        if view.host {
            // 0x434f6f: Go's face is 233, or 234 while it cannot start.
            if !settings {
                let go = art_button(
                    ui,
                    &self.menu_panel,
                    layout.control(1121, [310, 150, 47, 55]),
                    "multiplayer-go",
                    "Go",
                    enabled && view.blocker.is_none() && !pending,
                    [233, 233, 234],
                );
                layout.track(1121, &go);
                if let Some(event) = controls::control_press_cue(ui, &go, 1121) {
                    self.request_frontend_control_waveform(event);
                }
                if go.clicked() {
                    input.start = true;
                }
            }
        } else if !yours {
            // Eyes: watch instead of play.
            let playing = view.plays(view.local) || !self.multiplayer.offered.is_empty();
            // 0x439a5e: Eyes (1202) faces 258 normal, 256 hot, 257 disabled.
            let eyes = art_button(
                ui,
                &self.menu_panel,
                layout.control(1202, [10, 148, 50, 55]),
                "multiplayer-eyes",
                "Eyes",
                enabled && playing,
                [258, 256, 257],
            );
            layout.track(1202, &eyes);
            if let Some(event) = controls::control_press_cue(ui, &eyes, 1202) {
                self.request_frontend_control_waveform(event);
            }
            if eyes.clicked()
                && let Err(error) = self.watch_instead()
            {
                self.multiplayer.message = error;
            }
        }
        layout.finish(ui);
        self.multiplayer.lobby_state = Some(LobbySummary {
            host: view.host,
            ready: view.ready,
            blocker: view.blocker.clone(),
            setup: view.setup.clone(),
            starting: view.starting,
        });
        self.apply_lobby_input(input);
    }

    fn lobby_chat_lines_to_send(&self) -> Result<Vec<String>, String> {
        let text = self.multiplayer.chat.clone();
        let Some(state) = self
            .multiplayer
            .between_round
            .as_ref()
            .filter(|state| state.private_board)
        else {
            return Ok(vec![text]);
        };
        let Some(view) = self.lobby_view() else {
            return Err("Open the lobby to chat.".into());
        };
        let lines: Vec<_> = state
            .recipients
            .iter()
            .filter(|peer| **peer != view.local)
            .filter_map(|peer| view.members.iter().find(|member| member.peer == *peer))
            .map(|member| {
                format!(
                    "/msg {} {text}",
                    crate::network_chat::machine_name(&member.name)
                )
            })
            .collect();
        if lines.is_empty() {
            Err("Choose who receives the private message in the player list.".into())
        } else {
            Ok(lines)
        }
    }

    pub(super) fn apply_lobby_input(&mut self, input: LobbyInput) {
        let chat = if input.say {
            match self.lobby_chat_lines_to_send() {
                Ok(lines) => lines,
                Err(error) => {
                    self.multiplayer.message = error;
                    return;
                }
            }
        } else {
            Vec::new()
        };
        let lobby = match &mut self.multiplayer.phase {
            Phase::Lobby(lobby) | Phase::Starting { lobby, .. } => lobby,
            Phase::Menu | Phase::Match { .. } => return,
        };
        let result = match lobby {
            Lobby::Host(host) => {
                let mut result = Ok(());
                if let Some(peer) = input.dismiss {
                    result = host.dismiss(peer);
                }
                if let Some(slot) = input.claim {
                    result = host.claim(slot);
                }
                if let Some(slot) = input.release {
                    result = host.release(slot);
                }
                if let Some(ready) = input.ready {
                    result = host.set_ready(ready);
                }
                if input.say {
                    for line in &chat {
                        result = host.say(line);
                        if result.is_err() {
                            break;
                        }
                    }
                }
                result.string_err()
            }
            Lobby::Guest(guest) => {
                let mut result = Ok(());
                if let Some(slot) = input.claim {
                    result = guest.claim(slot as u8);
                }
                if let Some(slot) = input.release {
                    result = guest.release(slot as u8);
                }
                if let Some(ready) = input.ready {
                    result = guest.set_ready(ready);
                }
                if input.say {
                    for line in &chat {
                        result = guest.say(line);
                        if result.is_err() {
                            break;
                        }
                    }
                }
                result.string_err()
            }
        };
        if input.say && result.is_ok() {
            self.multiplayer.chat.clear();
        }
        if let Err(error) = result {
            self.multiplayer.message = error;
        }
        if input.dismiss.is_some() {
            self.multiplayer.selected_member = None;
        }
        if input.start
            && let Err(error) = self.start_network_match()
        {
            self.multiplayer.message = error;
        }
        if input.leave {
            self.leave_multiplayer();
            self.multiplayer.page = MenuPage::Connection;
            self.multiplayer.message = "You left the game.".into();
        }
    }
}
