//! The lobby for the host and for a joined player, and the lobby input they
//! apply. Players & Teams, chat and Having a Look are laid out afresh above
//! the original 203/205 team, settings and setup panels, which keep their
//! dialog geometry.

use super::screen::{at, heading_group};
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
            } => {
                let members = host.members().to_vec();
                let peer_pings = members
                    .iter()
                    .filter(|member| member.peer != HOST_PEER)
                    .filter_map(|member| {
                        self.multiplayer
                            .peer_rtt(member.peer)
                            .map(|rtt| (member.peer, rtt))
                    })
                    .collect();
                Some(LobbyView {
                    host: true,
                    local: HOST_PEER,
                    members,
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
                    peer_pings,
                })
            }
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            } => {
                let local = guest.local_peer().unwrap_or(PeerId(0));
                let roster = guest.roster();
                let peer_pings = self
                    .multiplayer
                    .peer_rtt(HOST_PEER)
                    .map(|rtt| vec![(HOST_PEER, rtt)])
                    .unwrap_or_default();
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
                    peer_pings,
                })
            }
            Phase::Menu | Phase::Match { .. } => None,
        }
    }

    pub(super) fn lobby_page(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) -> Option<LobbySummary> {
        let view = self.lobby_view()?;
        let layout = Layout::new(&self.menu_panel, if view.host { 203 } else { 205 }, origin);
        layout.apply_font(ui);
        let mut input = LobbyInput::default();
        let enabled = !view.starting;
        heading_group(ui, at(origin, 10.0, 32.0, 160.0, 152.0), "Players & Teams");
        let mut rows = Vec::new();
        let mut peers = Vec::new();
        let mut nations = Vec::new();
        for member in view.members.iter().filter(|member| view.plays(member.peer)) {
            let ping = view
                .ping(member.peer)
                .map(|rtt| format!(" · {}", ping::format_ping(rtt)))
                .unwrap_or_default();
            let marks = format!(
                "{}{}{ping}",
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
        let (chosen, cue) = interactive_list(
            ui,
            at(origin, 16.0, 46.0, 148.0, 134.0),
            "multiplayer-players",
            &rows,
            Some((&self.menu_panel, &nations)),
            ListKind::Tree,
        );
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
            if controls::button(
                ui,
                at(origin, 16.0, 188.0, 148.0, 20.0),
                "multiplayer-dismiss-player",
                "Dismiss",
                enabled && selected.is_some_and(|peer| view.plays(peer)),
                false,
            )
            .clicked()
            {
                input.dismiss = selected;
            }
        } else {
            let mine = view
                .slots
                .iter()
                .position(|slot| slot.owner == SlotOwner::Peer(view.local));
            if controls::button(
                ui,
                at(origin, 16.0, 188.0, 148.0, 20.0),
                "multiplayer-remove-team",
                "Remove My Team",
                enabled && mine.is_some(),
                false,
            )
            .clicked()
            {
                input.release = mine;
            }
        }
        heading_group(ui, at(origin, 178.0, 32.0, 280.0, 152.0), "Chat");
        chat_box(ui, at(origin, 184.0, 46.0, 268.0, 108.0), &view.chat);
        let response = limited_edit(
            ui,
            at(origin, 184.0, 158.0, 268.0, 20.0),
            "multiplayer-chat-entry",
            "Message",
            &mut self.multiplayer.chat,
            true,
            200,
        );
        controls::resource_hint(ui, &response, self.menu_panel.original_string(248));
        if response.has_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter)) {
            input.say = true;
        }
        if controls::button(
            ui,
            at(origin, 184.0, 188.0, 60.0, 20.0),
            "multiplayer-send",
            "Send",
            !self.multiplayer.chat.trim().is_empty(),
            false,
        )
        .clicked()
        {
            input.say = true;
        }
        if let Some(code) = self.multiplayer.hosted_code.clone().filter(|_| view.host) {
            caption(
                ui,
                at(origin, 252.0, 191.0, 136.0, 14.0),
                &format!("Join code: {code}"),
            );
            let copy = controls::button(
                ui,
                at(origin, 392.0, 188.0, 60.0, 20.0),
                "multiplayer-copy-code",
                "Copy",
                true,
                false,
            );
            super::screen::action_hint(ui, &copy, "Copy the join code to send to your friends.");
            if copy.clicked() {
                ui.ctx().copy_text(code);
                self.multiplayer.message = "Join code copied. Send it to your friends.".into();
            }
        }
        heading_group(ui, at(origin, 466.0, 32.0, 160.0, 152.0), "Having a Look");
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
        if let Some(index) = list_box_with_nations(
            ui,
            at(
                origin,
                472.0,
                46.0,
                148.0,
                if view.host { 134.0 } else { 162.0 },
            ),
            "multiplayer-watchers",
            &rows,
            Some((&self.menu_panel, &nations)),
        ) {
            self.multiplayer.selected_member = Some(watchers[index].peer);
        }
        if view.host
            && controls::button(
                ui,
                at(origin, 472.0, 188.0, 148.0, 20.0),
                "multiplayer-dismiss-watcher",
                "Dismiss",
                enabled && selected.is_some_and(|peer| !view.plays(peer)),
                false,
            )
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
        let summary = LobbySummary {
            host: view.host,
            ready: view.ready,
            blocker: view.blocker,
            setup: view.setup,
            starting: view.starting,
        };
        self.apply_lobby_input(input);
        Some(summary)
    }

    /// Action row below the lobby/between-rounds page; returns any footer note
    /// (the host's start blocker or the joiner's Setup check).
    pub(super) fn lobby_actions(
        &mut self,
        ui: &mut ui::Ui,
        origin: ui::Pos2,
        summary: LobbySummary,
    ) -> Option<String> {
        let LobbySummary {
            host,
            ready,
            blocker,
            setup,
            starting,
        } = summary;
        let note = if host {
            blocker
        } else {
            self.joiner_setup_status(setup.as_ref())
                .or_else(|| self.joiner_seat_note())
        };
        let local_ok = host
            || self
                .multiplayer
                .verified
                .as_ref()
                .is_some_and(|(_, result)| result.is_ok());
        let mut input = LobbyInput::default();
        let mut checked = ready;
        let toggled = controls::at(
            ui,
            at(origin, 16.0, 340.0, 80.0, 20.0),
            "multiplayer-ready",
            |ui| {
                ui.add_enabled(
                    !starting && local_ok,
                    ui::Checkbox::new(&mut checked, "Ready"),
                )
                .changed()
            },
        );
        if toggled {
            input.ready = Some(checked);
        }
        let mut x = 100.0;
        let mut action = |ui: &mut ui::Ui, text: &str, width: f32, enabled: bool, hint: &str| {
            let response = controls::button(
                ui,
                at(origin, x, 340.0, width, 20.0),
                ("multiplayer-lobby-action", text),
                text,
                enabled,
                false,
            );
            super::screen::action_hint(ui, &response, hint);
            x += width + 6.0;
            response.clicked()
        };
        let pending = host && self.room_pending();
        let cancel = pending
            && action(
                ui,
                "Cancel changes",
                110.0,
                self.multiplayer.staged.is_some() && !starting,
                "Forget the settings changed since the last Apply.",
            );
        let apply = host
            && self.multiplayer.between_round.is_some()
            && action(
                ui,
                "Apply Setup",
                100.0,
                pending && !starting,
                "Share the next landscape from your local Setup; every player confirms it.",
            );
        let save_replay = self.multiplayer.last_replay.is_some()
            && action(
                ui,
                "Save shared replay",
                130.0,
                true,
                "Save the last match so others can watch it with their own game data.",
            );
        if cancel {
            self.cancel_room();
        }
        if apply && let Err(error) = self.apply_room() {
            self.multiplayer.message = error;
        }
        if save_replay {
            self.save_shared_replay();
        }
        self.apply_lobby_input(input);
        note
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
            self.multiplayer.message = "You left the game.".into();
        }
    }
}
