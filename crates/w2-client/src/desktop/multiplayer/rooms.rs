//! Rooms on the Internet page: create, discover, enter and leave
//! rooms, chat with their members and host or join games from them.
//!
//! Inside a room, 198's Games Available lists the room's games, In Lobby its
//! members and the Chat tab its chat, the parts of the original page that a
//! lobby service with no rooms left disabled. A room is its own connection,
//! hosted on the next port but one after the game port (game port + 2), so
//! a player can host a room and a game at once. Games created inside a room
//! are announced to the room only, never to the public listing. Leaving or
//! losing the room never affects a game.
use super::pages::GameRow;
use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
use w2_net::lobby::RoomGame;

/// The room port's offset from the game port.
pub(crate) const ROOM_PORT_OFFSET: u16 = 2;

pub(crate) enum RoomConn {
    Host(LobbyHost<Box<dyn SessionTransport>>),
    Guest(LobbyGuest<Box<dyn SessionTransport>>),
}

pub(crate) struct RoomState {
    pub(super) conn: RoomConn,
    name: String,
    advert: Option<Sender<Advert>>,
    advert_sent: Option<Advert>,
    /// The game this player last announced to the room.
    announced: Option<RoomGame>,
    /// 198's message board: the Private tab is chosen, the players
    /// ticked as private recipients, and the chat lines already seen.
    pub(super) private_board: bool,
    pub(super) recipients: Vec<w2_net::PeerId>,
    seen_lines: u64,
}

impl RoomState {
    fn local_peer(&self) -> Option<w2_net::PeerId> {
        match &self.conn {
            RoomConn::Host(_) => Some(HOST_PEER),
            RoomConn::Guest(guest) => guest.local_peer(),
        }
    }
    fn chat_revision(&self) -> u64 {
        match &self.conn {
            RoomConn::Host(host) => host.chat_revision(),
            RoomConn::Guest(guest) => guest.chat_revision(),
        }
    }
    pub(super) fn members(&self) -> Vec<Member> {
        match &self.conn {
            RoomConn::Host(host) => host.members().to_vec(),
            RoomConn::Guest(guest) => guest
                .roster()
                .map(|roster| roster.members.clone())
                .unwrap_or_default(),
        }
    }
    pub(super) fn games(&self) -> &[RoomGame] {
        match &self.conn {
            RoomConn::Host(host) => host.room_games(),
            RoomConn::Guest(guest) => guest.room_games(),
        }
    }
    fn chat_lines(&self) -> Vec<crate::network_chat::ChatLine> {
        match &self.conn {
            RoomConn::Host(host) => host.chat_lines().cloned().collect(),
            RoomConn::Guest(guest) => guest.chat_lines().cloned().collect(),
        }
    }
    fn password_needed(&self) -> bool {
        matches!(&self.conn, RoomConn::Guest(guest) if guest.password_needed())
    }
    fn leave(&mut self) {
        match &mut self.conn {
            RoomConn::Host(host) => host.close(),
            RoomConn::Guest(guest) => guest.leave(),
        }
    }
}

use crate::StringErr;
use w2_net::lobby::Member;

impl DesktopShell {
    fn room_port(&self) -> Result<u16, String> {
        let port: u16 = self
            .multiplayer
            .port
            .trim()
            .parse()
            .map_err(|_| "Enter a port number between 1 and 65535.")?;
        port.checked_add(ROOM_PORT_OFFSET)
            .ok_or_else(|| "Choose a lower port to host a room.".to_owned())
    }

    /// Create Room: host a room on the game port + 2 and list it.
    pub(super) fn create_room(&mut self) -> Result<(), String> {
        if self.multiplayer.room.is_some() {
            return Err("Leave this room before creating another.".into());
        }
        let port = self.room_port()?;
        let name = match self.multiplayer.room_name.trim() {
            "" => format!("{}'s room", self.multiplayer.name.trim()),
            name => name.to_owned(),
        };
        let password = self.multiplayer.create_password.clone();
        if password
            .as_ref()
            .is_some_and(|password| password.trim().is_empty())
        {
            return Err("Type a password for your room, or clear Password.".into());
        }
        let noray = self.multiplayer.servers.relay.clone();
        let (transport, public) = self
            .multiplayer
            .transports
            .host(port, (!noray.is_empty()).then_some(noray.as_str()))
            .string_err()?;
        let mut host = LobbyHost::new(
            transport,
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        host.set_nation(self.multiplayer.nation);
        host.set_door(true).string_err()?;
        if let Some(password) = &password {
            host.set_password(Some(password)).string_err()?;
        }
        let (advert, _) = spawn_advert(
            self.multiplayer.servers.lobby.clone(),
            public
                .clone()
                .unwrap_or_else(|| format!("enet://0.0.0.0:{port}")),
            false,
        );
        let advert = Some(advert);
        self.multiplayer.room = Some(RoomState {
            conn: RoomConn::Host(host),
            name: name.clone(),
            advert,
            advert_sent: None,
            announced: None,
            private_board: false,
            recipients: Vec::new(),
            seen_lines: 0,
        });
        self.refresh_room_advert();
        self.multiplayer.message = format!("You created the room {name}.");
        Ok(())
    }

    /// Enter a room by its join address.
    pub(super) fn join_room(&mut self, address: &str) -> Result<(), String> {
        if self.multiplayer.room.is_some() {
            return Err("Leave this room before entering another.".into());
        }
        let transport = self
            .multiplayer
            .transports
            .connect(address.trim())
            .string_err()?;
        let mut guest = LobbyGuest::new(
            transport,
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        guest.set_nation(self.multiplayer.nation);
        if !self.multiplayer.join_password.trim().is_empty() {
            let _ = guest.set_password(&self.multiplayer.join_password);
        }
        self.multiplayer.room = Some(RoomState {
            conn: RoomConn::Guest(guest),
            name: String::new(),
            advert: None,
            advert_sent: None,
            announced: None,
            private_board: false,
            recipients: Vec::new(),
            seen_lines: 0,
        });
        self.multiplayer.message = "Entering the room…".into();
        Ok(())
    }

    pub(super) fn leave_room(&mut self) {
        if let Some(mut room) = self.multiplayer.room.take() {
            room.leave();
            self.multiplayer.message = "You left the room.".into();
        }
    }

    /// Every frame: keep the room current. A closed room returns its
    /// members to the Internet page; any game they are in is untouched.
    pub(super) fn room_logic(&mut self) {
        let Some(room) = &mut self.multiplayer.room else {
            return;
        };
        let events = match &mut room.conn {
            RoomConn::Host(host) => host.poll().map(|()| host.take_events()),
            RoomConn::Guest(guest) => guest.poll().map(|()| guest.take_events()),
        };
        let events = match events {
            Ok(events) => events,
            Err(error) => {
                self.multiplayer.message = format!("The room failed: {error}");
                self.multiplayer.room = None;
                return;
            }
        };
        for event in events {
            match event {
                LobbyEvent::Disconnected(reason) => {
                    self.multiplayer.room = None;
                    self.multiplayer.message = format!("The room closed: {reason}.");
                    return;
                }
                LobbyEvent::PasswordNeeded => {
                    self.multiplayer.message =
                        "This room needs a password. Type it below and click Join.".into();
                }
                LobbyEvent::Joined(_) | LobbyEvent::Left(_) => self.refresh_room_advert(),
                _ => {}
            }
        }
        self.announce_to_room();
    }

    fn refresh_room_advert(&mut self) {
        let Some(room) = &mut self.multiplayer.room else {
            return;
        };
        let RoomConn::Host(host) = &room.conn else {
            return;
        };
        let advert = Advert {
            listing: LobbyAdvert {
                name: room.name.clone(),
                protocol: w2_net::PROTOCOL_VERSION,
                rules: NORMAL_NETWORK_RULES_VERSION,
                players: host.members().len() as u8,
                capacity: w2_net::MAX_PEERS as u8,
                protected: host.policy().protected,
                room: true,
            },
            open: true,
        };
        if room.advert_sent.as_ref() == Some(&advert) {
            return;
        }
        if let Some(sender) = &room.advert {
            let _ = sender.send(advert.clone());
        }
        room.advert_sent = Some(advert);
    }

    /// Keep the room told about the game this player hosts, if any.
    fn announce_to_room(&mut self) {
        let private = self.multiplayer.hosted_private;
        let game = self
            .multiplayer
            .advert_sent
            .as_ref()
            .filter(|_| !private)
            .and_then(|advert| {
                let address = self.multiplayer.hosted_address.clone()?;
                Some(RoomGame {
                    host: HOST_PEER,
                    name: advert.listing.name.clone(),
                    address,
                    players: advert.listing.players,
                    capacity: advert.listing.capacity,
                    protected: advert.listing.protected,
                    open: advert.open,
                })
            });
        let Some(room) = &mut self.multiplayer.room else {
            return;
        };
        if room.announced == game {
            return;
        }
        let result = match &mut room.conn {
            RoomConn::Host(host) => host.announce(game.clone()),
            RoomConn::Guest(guest) => {
                if guest.roster().is_none() {
                    return;
                }
                guest.announce(game.clone())
            }
        };
        match result {
            Ok(()) => room.announced = game,
            Err(error) => self.multiplayer.message = error.to_string(),
        }
    }

    pub(super) fn in_room(&self) -> bool {
        self.multiplayer.room.is_some()
    }

    /// Inside a room, Games Available lists its games.
    pub(super) fn room_rows(&self) -> Vec<GameRow> {
        let Some(room) = &self.multiplayer.room else {
            return Vec::new();
        };
        if room.games().is_empty() {
            return vec![GameRow::notice(
                "No games in this room yet. Create one, and it is listed here.",
            )];
        }
        room.games()
            .iter()
            .enumerate()
            .map(|(index, game)| {
                let state = if !game.open {
                    " — closed"
                } else if game.protected {
                    " — XXX password"
                } else {
                    ""
                };
                GameRow {
                    label: format!("{} ({}/{}){state}", game.name, game.players, game.capacity),
                    name: game.name.clone(),
                    players: Some(game.players),
                    light: GameRow::light(game.open, game.protected),
                    selected: self.multiplayer.selected_listing == Some(index),
                    enabled: game.open,
                }
            })
            .collect()
    }

    pub(super) fn selected_room_game(&self) -> Option<String> {
        let room = self.multiplayer.room.as_ref()?;
        room.games()
            .get(self.multiplayer.selected_listing?)
            .filter(|game| game.open)
            .map(|game| game.address.clone())
    }

    /// 198's message board inside a room: tab control 1206 over the
    /// Public (1185) and Private (1191) lists, and the In Lobby list (1187).
    /// 0x44a4b5 switches to the board an incoming line belongs to;
    /// 0x463679 plays sound 9 on a tab switch; on the Private board,
    /// clicking a player ticks them as a recipient (0x4652f1, at most 14).
    pub(super) fn room_chat_and_members(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        let Some(room) = &mut self.multiplayer.room else {
            return;
        };
        let lines = room.chat_lines();
        let is_private =
            |line: &crate::network_chat::ChatLine| line.colour == w2_net::chat::ChatColour::Private;
        let mut received_cue = None;
        if room.chat_revision() > room.seen_lines
            && let Some(latest) = lines.last()
        {
            if !latest.own && room.private_board != is_private(latest) {
                received_cue = Some(if is_private(latest) { 12 } else { 13 });
            }
            room.private_board = is_private(latest);
        }
        room.seen_lines = room.chat_revision();
        let mut switched = None;
        for (private, title, x) in [(false, "Public", 119), (true, "Private", 169)] {
            if layout
                .capture(ui, 1206, |ui| {
                    controls::selection_button(
                        ui,
                        super::pages::tab_rect(layout, 1206, [119, 12, 184, 179], x - 119, 50, 12),
                        ("multiplayer-board", title),
                        title,
                        true,
                        room.private_board == private,
                    )
                })
                .clicked()
                && room.private_board != private
            {
                switched = Some(private);
            }
        }
        if let Some(private) = switched {
            room.private_board = private;
        }
        let board: Vec<_> = lines
            .into_iter()
            .filter(|line| is_private(line) == room.private_board)
            .collect();
        let board_control = if room.private_board { 1191 } else { 1185 };
        layout.capture(ui, board_control, |ui| {
            super::pages::chat_box(
                ui,
                layout.control(board_control, [125, 31, 172, 138]),
                &board,
            )
        });
        let mut members = room.members();
        members.sort_by(|left, right| left.name.cmp(&right.name));
        let nations: Vec<_> = members
            .iter()
            .map(|member| {
                Some(super::pages::PlayerIcon {
                    nation: member.nation,
                    teams: None,
                    checked: Some(!room.private_board || room.recipients.contains(&member.peer)),
                })
            })
            .collect();
        let rows: Vec<_> = members
            .iter()
            .map(|member| {
                let ticked = room.private_board && room.recipients.contains(&member.peer);
                (member.name.clone(), ticked, true)
            })
            .collect();
        // 0x4647db/0x465416: a player row's hover help is its name and
        // Nation, plus the highlight help on the Private board; elsewhere
        // the list's own help (string 272).
        let list = layout.control(1187, [312, 12, 99, 142]);
        let hint =
            match super::pages::hovered_row(ui, "multiplayer-in-lobby")
                .filter(|index| *index < members.len())
            {
                Some(index) => {
                    let member = &members[index];
                    let mut hint = match member.nation {
                        0 => member.name.clone(),
                        nation => format!("{} - Nation {nation}", member.name),
                    };
                    if room.private_board {
                        hint.push_str(self.menu_panel.original_string(271).unwrap_or(
                            "\nDouble click to change private message highlight status.\n",
                        ));
                    }
                    hint
                }
                None => self
                    .menu_panel
                    .original_string(272)
                    .unwrap_or("This shows you a list of the players in the lobby.")
                    .to_owned(),
            };
        super::pages::list_hint(ui, list, "multiplayer-in-lobby", &hint);
        let mut recipient_changed = false;
        if let Some(index) = layout.capture(ui, 1187, |ui| {
            super::pages::list_box_with_nations(
                ui,
                list,
                "multiplayer-in-lobby",
                &rows,
                Some((&self.menu_panel, &nations)),
            )
        }) && room.private_board
            && Some(members[index].peer) != room.local_peer()
        {
            let peer = members[index].peer;
            if let Some(at) = room.recipients.iter().position(|ticked| *ticked == peer) {
                room.recipients.remove(at);
                recipient_changed = true;
            } else if room.recipients.len() < 14 {
                room.recipients.push(peer);
                recipient_changed = true;
            }
        }
        if recipient_changed {
            // 0x4652f1: toggling another player's recipient flag plays event 10.
            self.request_frontend_waveform(10);
        } else if switched.is_some() {
            self.request_frontend_waveform(9);
        } else if let Some(event) = received_cue {
            self.request_frontend_waveform(event);
        }
    }

    /// Send the 198 chat line to the room: on the Private board, one private
    /// message to each ticked recipient.
    pub(super) fn say_in_room(&mut self, text: &str) -> Result<(), String> {
        let Some(room) = &mut self.multiplayer.room else {
            return Err("Enter a room to chat.".into());
        };
        let lines: Vec<String> = if room.private_board {
            let members = room.members();
            let local = room.local_peer();
            let names: Vec<String> = room
                .recipients
                .iter()
                .filter(|peer| Some(**peer) != local)
                .filter_map(|peer| members.iter().find(|member| member.peer == *peer))
                .map(|member| crate::network_chat::machine_name(&member.name))
                .collect();
            if names.is_empty() {
                return Err("Choose who receives the private message in the player list.".into());
            }
            names
                .iter()
                .map(|name| format!("/msg {name} {text}"))
                .collect()
        } else {
            vec![text.to_owned()]
        };
        for line in lines {
            match &mut room.conn {
                RoomConn::Host(host) => host.say(&line),
                RoomConn::Guest(guest) => guest.say(&line),
            }
            .string_err()?;
        }
        Ok(())
    }

    /// The extension row's room controls on the Internet page.
    pub(super) fn room_extension(&mut self, ui: &mut ui::Ui) {
        let mut create = false;
        let mut leave = false;
        let mut join_with_password = false;
        ui.horizontal(|ui| {
            if self.multiplayer.room.is_some() {
                let name = self
                    .multiplayer
                    .room
                    .as_ref()
                    .map(|room| room.name.clone())
                    .unwrap_or_default();
                ui.label(if name.is_empty() {
                    "In a room".to_owned()
                } else {
                    format!("Room: {name}")
                });
                leave = ui.button("Leave room").clicked();
            } else {
                let label = ui.label("Room name");
                ui.add(ui::TextEdit::singleline(&mut self.multiplayer.room_name).char_limit(48))
                    .labelled_by(label.id);
                create = ui.button("Create Room").clicked();
            }
        });
        if self
            .multiplayer
            .room
            .as_ref()
            .is_some_and(RoomState::password_needed)
        {
            ui.horizontal(|ui| {
                let label = ui.label("Room password");
                ui.add(
                    ui::TextEdit::singleline(&mut self.multiplayer.join_password).char_limit(64),
                )
                .labelled_by(label.id);
                join_with_password = ui.button("Enter room").clicked();
            });
        }
        if create && let Err(error) = self.create_room() {
            self.multiplayer.message = error;
        }
        if leave {
            self.leave_room();
        }
        if join_with_password {
            let password = self.multiplayer.join_password.clone();
            if let Some(RoomState {
                conn: RoomConn::Guest(guest),
                ..
            }) = &mut self.multiplayer.room
                && let Err(error) = guest.set_password(&password)
            {
                self.multiplayer.message = error.to_string();
            }
        }
    }
}
