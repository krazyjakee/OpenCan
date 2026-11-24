//! Dialogs over the browser: a refused player name, a room's password,
//! Host game, Create room, a room's chat and players, and the servers and
//! local-network options.

use super::*;

/// A caption above a field.
fn caption(kit: &Kit, pos: Pos2, text: &str) {
    theme::text(
        &kit.painter(),
        pos,
        text,
        0.85 * kit.rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
}

/// Two buttons centred at the bottom of a dialog: a ghost and a primary.
fn dialog_buttons(inner: Rect, rem: f32, widths: (f32, f32)) -> (Rect, Rect) {
    let y = inner.bottom() - 3.0 * rem;
    (
        Rect::from_min_size(
            pos2(inner.center().x - 0.5 * rem - widths.0, y),
            vec2(widths.0, 3.0 * rem),
        ),
        Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, y),
            vec2(widths.1, 3.0 * rem),
        ),
    )
}

/// A dialog's progress or failure line above its buttons, wrapped.
fn status_line(kit: &Kit, rect: Rect, text: &str, colour: Color32) {
    let painter = kit.painter();
    let galley = painter.layout(
        text.to_owned(),
        theme::body(0.85 * kit.rem),
        colour,
        rect.width(),
    );
    painter
        .with_clip_rect(rect)
        .galley(rect.min, galley, colour);
}

impl DesktopShell {
    /// The dialogs of the menu phase, most urgent first, and Back for them.
    pub(super) fn online_menu_dialogs(&mut self, kit: &mut Kit, screen: Rect) {
        let shown = if let Some(refused) = self.mp_name_prompt() {
            self.online_name_prompt(kit, screen, &refused);
            true
        } else if self.mp_room().is_some_and(|room| room.password_needed) {
            self.online_room_password(kit, screen);
            true
        } else {
            self.menu.online.name_draft = None;
            match self.menu.online.modal {
                Some((Modal::HostGame, opened)) => {
                    self.online_create_dialog(kit, screen, opened, false);
                }
                Some((Modal::CreateRoom, opened)) => {
                    self.online_create_dialog(kit, screen, opened, true);
                }
                Some((Modal::RoomChat, opened)) => self.online_room_chat(kit, screen, opened),
                Some((Modal::Servers, opened)) => self.online_servers(kit, screen, opened),
                Some((Modal::Leave, _)) | None => {}
            }
            self.menu.online.modal.is_some()
        };
        if shown {
            self.menu.prompts = Some(vec![(Action::Confirm, "Select"), (Action::Back, "Close")]);
        }
    }

    fn online_name_prompt(&mut self, kit: &mut Kit, screen: Rect, refused: &str) {
        let rem = kit.rem;
        if self.menu.online.name_draft.is_none() {
            self.menu.online.name_draft = Some(refused.to_owned());
        }
        let inner = kit.modal_box(
            screen,
            vec2(34.0 * rem, 20.0 * rem),
            "Choose another name",
            None,
            0.0,
        );
        theme::paragraph(
            &kit.painter(),
            inner.min,
            inner.width(),
            &format!(
                "The host refused the name \u{201c}{refused}\u{201d}. Choose another to try again."
            ),
            1.0 * rem,
            theme::INK,
        );
        let field = Rect::from_min_size(
            pos2(inner.left(), inner.top() + 3.4 * rem),
            vec2(inner.width(), 2.8 * rem),
        );
        let (cancel, retry) = dialog_buttons(inner, rem, (8.0 * rem, 9.0 * rem));
        let (entered, cancel, retry) = scoped(kit, |kit| {
            let (entered, _) = self.online_field(
                kit,
                Id::new("online-name-draft"),
                field,
                Text::Name,
                "Player name",
                16,
                false,
            );
            let cancel = kit.button(
                Id::new("online-name-cancel"),
                cancel,
                "Cancel",
                ButtonStyle::Ghost,
                true,
            );
            let retry = kit.button(
                Id::new("online-name-retry"),
                retry,
                "Try again",
                ButtonStyle::Primary,
                true,
            );
            (entered, cancel, retry)
        });
        let back = self.online_take_back(kit);
        if retry.activated || entered {
            let name = self.menu.online.name_draft.take().unwrap_or_default();
            if name.trim().is_empty() {
                kit.cue(Cue::Denied);
                kit.toast("Type a name", "");
                self.menu.online.name_draft = Some(name);
            } else {
                self.mp_answer_name(Some(&name));
            }
        } else if cancel.activated || back {
            self.menu.online.name_draft = None;
            self.mp_answer_name(None);
            kit.cue(Cue::Back);
        }
    }

    fn online_room_password(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let inner = kit.modal_box(
            screen,
            vec2(34.0 * rem, 20.0 * rem),
            "Room password",
            None,
            0.0,
        );
        theme::paragraph(
            &kit.painter(),
            inner.min,
            inner.width(),
            "This room needs a password to enter.",
            1.0 * rem,
            theme::INK,
        );
        let field = Rect::from_min_size(
            pos2(inner.left(), inner.top() + 2.4 * rem),
            vec2(inner.width(), 2.8 * rem),
        );
        let (leave, enter) = dialog_buttons(inner, rem, (9.0 * rem, 9.0 * rem));
        let (entered, leave, enter) = scoped(kit, |kit| {
            let (entered, _) = self.online_field(
                kit,
                Id::new("online-room-password"),
                field,
                Text::Shared(mp::MpField::RoomPassword),
                "Password",
                64,
                false,
            );
            let leave = kit.button(
                Id::new("online-room-password-leave"),
                leave,
                "Leave room",
                ButtonStyle::Ghost,
                true,
            );
            let enter = kit.button(
                Id::new("online-room-password-enter"),
                enter,
                "Enter room",
                ButtonStyle::Primary,
                true,
            );
            (entered, leave, enter)
        });
        let back = self.online_take_back(kit);
        if enter.activated || entered {
            self.mp_room_password();
        } else if leave.activated || back {
            self.mp_leave_room();
            kit.cue(Cue::Back);
        }
    }

    /// Host game or Create room: name, optional password, and (for Internet
    /// games) whether the game is left out of the public list.
    fn online_create_dialog(&mut self, kit: &mut Kit, screen: Rect, opened: f64, room: bool) {
        let rem = kit.rem;
        let lan = !room && self.mp_lan_tab();
        let default_name = (!room).then(|| self.mp_default_game_name());
        let (height, title, art) = if room {
            (26.0, "Create room", Some("s438"))
        } else if lan {
            (28.0, "Host on your network", None)
        } else {
            (28.0, "Host game", None)
        };
        let inner = kit.modal_box(screen, vec2(34.0 * rem, height * rem), title, art, opened);
        caption(kit, inner.min, if room { "Room name" } else { "Game name" });
        let name = Rect::from_min_size(
            inner.min + vec2(0.0, 1.5 * rem),
            vec2(inner.width(), 2.8 * rem),
        );
        caption(
            kit,
            pos2(inner.left(), name.bottom() + 0.8 * rem),
            "Password (optional)",
        );
        let password = Rect::from_min_size(
            pos2(inner.left(), name.bottom() + 2.3 * rem),
            vec2(inner.width(), 2.8 * rem),
        );
        let unlisted = Rect::from_min_size(
            pos2(inner.left(), password.bottom() + 1.2 * rem),
            vec2(inner.width(), 2.8 * rem),
        );
        let (cancel, submit) = dialog_buttons(inner, rem, (8.0 * rem, 8.0 * rem));
        let status_top = if room {
            password.bottom() + 1.0 * rem
        } else {
            unlisted.bottom() + 0.8 * rem
        };
        let status = Rect::from_min_max(
            pos2(inner.left(), status_top),
            pos2(inner.right(), submit.top() - 0.6 * rem),
        );
        let waiting = self.menu.online.hosting && self.mp_registering();
        let (entered, cancel, submit) = scoped(kit, |kit| {
            let (name_id, name_text, name_hint, name_limit) = if room {
                ("online-room-name", Text::RoomName, "Your room's name", 48)
            } else {
                (
                    "online-game-name",
                    Text::NewGameName,
                    default_name.as_deref().unwrap_or(""),
                    crate::network_discovery::MAX_LISTED_NAME,
                )
            };
            self.online_field(
                kit,
                Id::new(name_id),
                name,
                name_text,
                name_hint,
                name_limit,
                false,
            );
            let (pass_id, pass_text, pass_hint, pass_limit) = if room {
                (
                    "online-room-new-password",
                    Text::RoomPassword,
                    "Leave empty for an open room",
                    64,
                )
            } else {
                (
                    "online-game-new-password",
                    Text::NewGamePassword,
                    "Leave empty for an open game",
                    w2_net::lobby::MAX_NAME_BYTES,
                )
            };
            let (entered, _) = self.online_field(
                kit,
                Id::new(pass_id),
                password,
                pass_text,
                pass_hint,
                pass_limit,
                false,
            );
            if !room && !lan {
                kit.toggle(
                    Id::new("online-game-unlisted"),
                    unlisted,
                    "Unlisted (join by invite code only)",
                    &mut self.menu.online.new_game_unlisted,
                    true,
                );
            }
            let cancel = kit.button(
                Id::new(if room {
                    "online-room-cancel"
                } else {
                    "online-game-cancel"
                }),
                cancel,
                "Cancel",
                ButtonStyle::Ghost,
                true,
            );
            let submit = kit.button(
                Id::new(if room {
                    "online-room-create"
                } else {
                    "online-game-host"
                }),
                submit,
                if waiting {
                    "Waiting…"
                } else if room {
                    "Create"
                } else {
                    "Host"
                },
                ButtonStyle::Primary,
                !self.mp_busy(),
            );
            (entered, cancel, submit)
        });
        if waiting {
            kit.ui.ctx().request_repaint();
            status_line(kit, status, "Contacting the relay server…", theme::INK_SOFT);
        } else if let Some(error) = &self.menu.online.host_error {
            status_line(kit, status, error, theme::CRIMSON);
        }
        if !room && !waiting {
            refused(
                kit,
                &submit,
                "Just a moment",
                "The lobby service is answering",
            );
        }
        let back = self.online_take_back(kit);
        let mut tried = false;
        if submit.activated || (entered && !self.mp_busy()) {
            self.menu.online.host_error = None;
            if room {
                let name = self.menu.online.room_name.clone();
                let password = self.menu.online.room_password.clone();
                self.mp_create_room(&name, &password);
            } else {
                let name = self.menu.online.new_game_name.clone();
                let password = self.menu.online.new_game_password.clone();
                let unlisted = !lan && self.menu.online.new_game_unlisted;
                self.mp_host(unlisted, &name, &password);
            }
            self.menu.online.hosting = self.mp_registering();
            tried = !self.menu.online.hosting;
        } else if cancel.activated || back {
            if waiting {
                self.mp_cancel_registering();
            }
            self.menu.online.hosting = false;
            self.online_close(kit);
        } else if self.menu.online.hosting && !self.mp_registering() {
            // The relay answered, or failed; a lobby that opened has
            // already replaced this screen.
            self.menu.online.hosting = false;
            tried = true;
        }
        if tried {
            let ok = if room {
                self.mp_room().is_some()
            } else {
                self.mp_phase() != MpPhase::Menu
            };
            if ok {
                self.online_hosted();
            } else {
                self.online_host_failed(
                    kit,
                    if room {
                        "Room not created"
                    } else {
                        "Game not created"
                    },
                );
            }
        }
    }

    /// Hosting from a dialog failed: say why there and in a toast.
    fn online_host_failed(&mut self, kit: &mut Kit, title: &str) {
        kit.cue(Cue::Denied);
        let message = self.mp_message().to_owned();
        kit.toast(title, &message);
        self.menu.online.host_error = Some(message);
    }

    /// A game or room is hosted: its dialog closes and forgets its fields.
    pub(super) fn online_hosted(&mut self) {
        let state = &mut self.menu.online;
        state.hosting = false;
        state.host_error = None;
        match state.modal.take() {
            Some((Modal::HostGame, _)) => {
                state.new_game_name.clear();
                state.new_game_password.clear();
            }
            Some((Modal::CreateRoom, _)) => {
                state.room_name.clear();
                state.room_password.clear();
                state.scroll = 0;
            }
            other => state.modal = other,
        }
    }

    fn online_room_chat(&mut self, kit: &mut Kit, screen: Rect, opened: f64) {
        let rem = kit.rem;
        let Some(room) = self.mp_room() else {
            self.menu.online.modal = None;
            return;
        };
        let title = if room.name.is_empty() {
            "Room".to_owned()
        } else {
            room.name.clone()
        };
        let inner = kit.modal_box(screen, vec2(56.0 * rem, 38.0 * rem), &title, None, opened);
        let players_width = (inner.width() * 0.32).max(12.0 * rem);
        let messages = Rect::from_min_max(
            inner.min,
            pos2(
                inner.right() - players_width - 1.2 * rem,
                inner.bottom() - 3.6 * rem,
            ),
        );
        let players = Rect::from_min_max(
            pos2(messages.right() + 1.2 * rem, inner.top()),
            pos2(inner.right(), messages.bottom()),
        );
        let painter = kit.painter();
        theme::text(
            &painter,
            messages.min,
            "Messages",
            1.12 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
        theme::text(
            &painter,
            players.min,
            "Players",
            1.12 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
        let row = 2.6 * rem;
        let log = Rect::from_min_max(
            pos2(messages.left(), messages.top() + 1.8 * rem),
            pos2(messages.right(), messages.bottom() - 2.0 * row - 1.0 * rem),
        );
        chat_log(kit, log, &room.chat, "Nobody has said anything yet.");
        // The audience: everyone, or one other player privately.
        let others: Vec<&mp::Member> = room
            .members
            .iter()
            .filter(|member| Some(member.peer) != room.local)
            .collect();
        let to = self
            .menu
            .online
            .room_to
            .filter(|peer| others.iter().any(|member| member.peer == *peer));
        let audience = match to.and_then(|peer| others.iter().find(|member| member.peer == peer)) {
            Some(member) => format!("Private · {}", member.name),
            None => "Everyone".to_owned(),
        };
        let audience_rect = Rect::from_min_size(
            pos2(messages.left(), log.bottom() + 0.5 * rem),
            vec2(messages.width(), row),
        );
        let entry = Rect::from_min_size(
            pos2(messages.left(), audience_rect.bottom() + 0.5 * rem),
            vec2(messages.width() - 6.0 * rem, row),
        );
        let send = Rect::from_min_max(
            pos2(entry.right() + 0.6 * rem, entry.top()),
            pos2(messages.right(), entry.bottom()),
        );
        let close = Rect::from_center_size(
            pos2(inner.center().x, inner.bottom() - 1.5 * rem),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let (step, entered, send, close) = scoped(kit, |kit| {
            let (entered, _) = self.online_field(
                kit,
                Id::new("online-room-chat-entry"),
                entry,
                Text::RoomChat,
                "Message the room…",
                200,
                false,
            );
            let send = kit.button(
                Id::new("online-room-chat-send"),
                send,
                "Send",
                ButtonStyle::Small,
                true,
            );
            let step = kit.stepper(
                Id::new("online-room-chat-to"),
                audience_rect,
                "To",
                &audience,
                !others.is_empty(),
            );
            let close = kit.button(
                Id::new("online-room-chat-close"),
                close,
                "Close",
                ButtonStyle::Ghost,
                true,
            );
            (step, entered, send, close)
        });
        let mut y = players.top() + 1.8 * rem;
        for member in &room.members {
            if y + 1.6 * rem > players.bottom() {
                break;
            }
            flag(
                kit,
                Rect::from_min_size(
                    pos2(players.left(), y + 0.15 * rem),
                    vec2(1.6 * rem, 1.3 * rem),
                ),
                member.nation,
            );
            let you = if Some(member.peer) == room.local {
                " (you)"
            } else {
                ""
            };
            theme::text(
                &painter,
                pos2(players.left() + 2.1 * rem, y),
                &format!("{}{you}", member.name),
                0.95 * rem,
                TextStyle::Plain(theme::INK),
            );
            y += 1.8 * rem;
        }
        if step != 0 && !others.is_empty() {
            // Everyone, then each other player in turn.
            let count = others.len() as i32 + 1;
            let at = to
                .and_then(|peer| others.iter().position(|member| member.peer == peer))
                .map_or(0, |index| index as i32 + 1);
            let next = (at + step).rem_euclid(count);
            self.menu.online.room_to = (next > 0).then(|| others[next as usize - 1].peer);
        }
        let back = self.online_take_back(kit);
        if send.activated || entered {
            let text = self.menu.online.room_chat.trim().to_owned();
            if !text.is_empty() && self.mp_room_say(&text, to) {
                self.menu.online.room_chat.clear();
            } else if !text.is_empty() {
                kit.cue(Cue::Denied);
                let message = self.mp_message().to_owned();
                kit.toast("Not sent", &message);
            }
        }
        if close.activated || back {
            self.online_close(kit);
        }
    }

    fn online_servers(&mut self, kit: &mut Kit, screen: Rect, opened: f64) {
        use mp::MpField;
        let rem = kit.rem;
        let inner = kit.modal_box(
            screen,
            vec2(56.0 * rem, 40.0 * rem),
            "Servers",
            None,
            opened,
        );
        let column = (inner.width() - 2.0 * rem) / 2.0;
        let left = Rect::from_min_size(inner.min, vec2(column, inner.height() - 4.0 * rem));
        let right = Rect::from_min_size(
            pos2(left.right() + 2.0 * rem, inner.top()),
            vec2(column, left.height()),
        );
        let field_height = 2.6 * rem;
        let (lobby, relay) = self.mp_servers();
        kit.kicker(left.min, "Internet", theme::CRIMSON_DEEP);
        let mut y = left.top() + 1.6 * rem;
        let mut fields = Vec::new();
        for (field, label, hint) in [
            (MpField::LobbyService, "Lobby service (nohub)", "host:port"),
            (MpField::Relay, "Relay (Noray)", "Empty to host directly"),
        ] {
            caption(kit, pos2(left.left(), y), label);
            fields.push((
                field,
                Rect::from_min_size(pos2(left.left(), y + 1.4 * rem), vec2(column, field_height)),
                hint,
                96,
            ));
            y += 1.4 * rem + field_height + 0.7 * rem;
        }
        let used = format!(
            "In use: lobby {lobby}, relay {}.",
            if relay.is_empty() { "none" } else { &relay }
        );
        y += theme::paragraph(
            &kit.painter(),
            pos2(left.left(), y),
            column,
            &format!(
                "{used} Defaults are noray.cattrall.games, ports 9980 and 8890. With no relay, Internet games are hosted directly and need a forwarded port."
            ),
            0.78 * rem,
            theme::INK_SOFT,
        ) + 0.8 * rem;
        let half = (column - 0.8 * rem) / 2.0;
        let defaults = Rect::from_min_size(pos2(left.left(), y), vec2(half, 2.6 * rem));
        let save = Rect::from_min_size(
            pos2(left.left() + half + 0.8 * rem, y),
            vec2(half, 2.6 * rem),
        );
        kit.kicker(right.min, "Local network", theme::CRIMSON_DEEP);
        let mut y = right.top() + 1.6 * rem;
        for (field, label, hint, limit) in [
            (MpField::Port, "Game port", "27215", 5),
            (
                MpField::LanInterface,
                "Interface (0.0.0.0: all)",
                "0.0.0.0",
                64,
            ),
            (MpField::LanScan, "Search address", "255.255.255.255", 64),
        ] {
            caption(kit, pos2(right.left(), y), label);
            fields.push((
                field,
                Rect::from_min_size(
                    pos2(right.left(), y + 1.4 * rem),
                    vec2(column, field_height),
                ),
                hint,
                limit,
            ));
            y += 1.4 * rem + field_height + 0.7 * rem;
        }
        kit.kicker(pos2(right.left(), y), "Shared replays", theme::CRIMSON_DEEP);
        y += 1.6 * rem;
        let replay = Rect::from_min_size(
            pos2(right.left(), y),
            vec2(column - 6.6 * rem, field_height),
        );
        fields.push((MpField::ReplayPath, replay, "Replay file", 400));
        let verify = Rect::from_min_max(
            pos2(replay.right() + 0.6 * rem, replay.top()),
            pos2(right.right(), replay.bottom()),
        );
        let message = self.mp_message().to_owned();
        if !message.is_empty() {
            let size = theme::fit_size(
                kit.ui.ctx(),
                &message,
                0.85 * rem,
                inner.width() - 12.0 * rem,
                TextStyle::Plain(theme::INK),
            );
            theme::text_in(
                &kit.painter(),
                Rect::from_min_max(
                    pos2(inner.left(), inner.bottom() - 3.0 * rem),
                    pos2(inner.center().x - 5.0 * rem, inner.bottom()),
                ),
                vec2(0.0, 0.5),
                &message,
                size,
                TextStyle::Plain(theme::INK),
            );
        }
        let close = Rect::from_min_size(
            pos2(inner.right() - 9.0 * rem, inner.bottom() - 3.0 * rem),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let (defaults, save, verify, close) = scoped(kit, |kit| {
            for (field, rect, hint, limit) in fields {
                let id = Id::new(("online-server-field", field as u8));
                self.online_field(kit, id, rect, Text::Shared(field), hint, limit, false);
            }
            let defaults = kit.button(
                Id::new("online-servers-defaults"),
                defaults,
                "Use defaults",
                ButtonStyle::Ghost,
                true,
            );
            let save = kit.button(
                Id::new("online-servers-save"),
                save,
                "Save servers",
                ButtonStyle::Primary,
                true,
            );
            let verify = kit.button(
                Id::new("online-replay-verify"),
                verify,
                "Verify",
                ButtonStyle::Small,
                true,
            );
            let close = kit.button(
                Id::new("online-servers-close"),
                close,
                "Close",
                ButtonStyle::Ghost,
                true,
            );
            (defaults, save, verify, close)
        });
        let back = self.online_take_back(kit);
        if defaults.activated {
            self.mp_default_servers();
        }
        if save.activated {
            self.mp_save_servers();
        }
        if verify.activated {
            self.mp_verify_replay();
        }
        if close.activated || back {
            self.online_close(kit);
            // A changed interface or search address takes effect now.
            if self.mp_lan_tab() {
                self.mp_refresh();
            }
        }
    }
}
