//! Before joining or hosting: host and join on the left; on the right the
//! Internet lobby (its rooms and games), the local network's games, or why
//! the lobby cannot be reached.

use super::*;
use mp::{JoinEntry, Reach};

impl DesktopShell {
    pub(super) fn online_browser(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        let now = kit.anim.time;
        self.mp_menu_tick();
        // Coming back to the screen asks for the games again.
        if self
            .menu
            .online
            .drawn
            .is_some_and(|at| now - at > 0.5 && !self.mp_lan_tab())
        {
            self.mp_refresh();
        }
        self.menu.online.drawn = Some(now);
        if self.menu.online.checked.is_none_or(|at| now - at > 5.0) {
            self.menu.online.offline = self.mp_offline_check();
            self.menu.online.checked = Some(now);
        }
        let mut tab = usize::from(self.mp_lan_tab());
        if kit.tabs(
            Id::new("online-tabs"),
            pos2(area.center().x, area.top()),
            &["Internet", "Local network"],
            &mut tab,
        ) {
            self.mp_open_tab(tab == 1);
            self.menu.online.scroll = 0;
        }
        let lan = self.mp_lan_tab();
        let reach = self.mp_reach(self.menu.online.offline);
        let screen = kit.ui.ctx().content_rect();
        let gap = screen.width() * 0.02;
        let top = area.top() + 4.6 * rem;
        let left_width = ((area.width() - gap) / 3.0)
            .max(18.0 * rem)
            .min(area.width() * 0.42);
        let left = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.left() + left_width, area.bottom()),
        );
        let right = Rect::from_min_max(pos2(left.right() + gap, top), area.max);
        self.online_actions(kit, left, lan, &reach);
        self.online_panel(kit, right, lan, &reach);
        self.menu.prompts = Some(vec![
            (Action::TabNext, "Switch tab"),
            (Action::Confirm, "Join"),
            (Action::Back, "Back"),
        ]);
    }

    /// Host game, Host private, Quick join, Join a friend, the latest
    /// message and the Servers dialog.
    fn online_actions(&mut self, kit: &mut Kit, rect: Rect, lan: bool, reach: &Reach) {
        let rem = kit.rem;
        let busy = self.mp_busy();
        let lobby = lan || *reach == Reach::Reachable;
        let row = 3.0 * rem;
        let mut y = rect.top();
        let host_id = Id::new("online-host");
        kit.nav.prefer(host_id);
        let (host, private) = if lan {
            let host = kit.button(
                host_id,
                Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), row)),
                "Host game",
                ButtonStyle::Primary,
                !busy,
            );
            (host, None)
        } else {
            let half = (rect.width() - rem) / 2.0;
            let host = kit.button(
                host_id,
                Rect::from_min_size(pos2(rect.left(), y), vec2(half, row)),
                "Host game",
                ButtonStyle::Primary,
                lobby && !busy,
            );
            let private = kit.button(
                Id::new("online-host-private"),
                Rect::from_min_size(pos2(rect.left() + half + rem, y), vec2(half, row)),
                "Host private",
                ButtonStyle::Primary,
                lobby && !busy,
            );
            (host, Some(private))
        };
        y += row + 1.0 * rem;
        let quick = (!lan).then(|| {
            let state = kit.button(
                Id::new("online-quick"),
                Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), 2.6 * rem)),
                "Quick join",
                ButtonStyle::Ghost,
                lobby && !busy,
            );
            y += 2.6 * rem + 1.0 * rem;
            state
        });

        // Join a friend: an invite code, or an enet:// or noray:// address.
        let shake = self.menu.online.shake.map_or(0.0, |started| {
            let t = ((kit.anim.time - started) / 0.4) as f32;
            if (0.0..1.0).contains(&t) && !kit.anim.reduce_motion {
                kit.ui.ctx().request_repaint();
                (t * 40.0).sin() * 0.5 * rem * (1.0 - t)
            } else {
                0.0
            }
        });
        let join_box =
            Rect::from_min_size(pos2(rect.left() + shake, y), vec2(rect.width(), 7.3 * rem));
        kit.dusk_box(join_box, 1.0 * rem, 0.6);
        let inner = join_box.shrink2(vec2(1.2 * rem, 1.0 * rem));
        theme::text(
            &kit.painter(),
            inner.min,
            "Join a friend",
            1.0 * rem,
            TextStyle::Plain(theme::WHITE),
        );
        let field_row = Rect::from_min_size(
            pos2(inner.left(), inner.top() + 1.9 * rem),
            vec2(inner.width(), 3.2 * rem),
        );
        let button = 4.8 * rem;
        let field = Rect::from_min_max(
            field_row.min,
            pos2(field_row.right() - button - 0.6 * rem, field_row.bottom()),
        );
        let (entered, _) = self.online_field(
            kit,
            Id::new("online-join-field"),
            field,
            Text::Join,
            if lan {
                "enet:// address"
            } else {
                "Invite code or address"
            },
            256,
            true,
        );
        let join = kit.button(
            Id::new("online-join"),
            Rect::from_min_max(
                pos2(field.right() + 0.6 * rem, field_row.top()),
                field_row.max,
            ),
            "Join",
            ButtonStyle::Primary,
            !busy,
        );
        y = join_box.bottom() + 1.0 * rem;

        // The latest message from the network: progress or what went wrong.
        let servers_rect = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - 2.6 * rem),
            vec2(8.0 * rem, 2.6 * rem),
        );
        // The panel already explains an unreachable lobby.
        let message = match reach {
            Reach::Unreachable(error) if error == self.mp_message() => String::new(),
            _ => self.mp_message().to_owned(),
        };
        if !message.is_empty() {
            let painter = kit.painter();
            let galley = painter.layout(
                message,
                theme::body(0.85 * rem),
                theme::WHITE,
                rect.width() - 2.0 * rem,
            );
            let height = (galley.size().y + 1.4 * rem).min(servers_rect.top() - rem - y);
            if height > 2.0 * rem {
                let note = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), height));
                kit.dusk_box(note, 0.8 * rem, 0.5);
                painter.with_clip_rect(note.shrink(0.4 * rem)).galley(
                    note.min + vec2(1.0 * rem, 0.7 * rem),
                    galley,
                    theme::WHITE,
                );
            }
        }
        let servers = kit.button(
            Id::new("online-servers"),
            servers_rect,
            "Servers…",
            ButtonStyle::Ghost,
            true,
        );

        let (why, sub) = match reach {
            _ if busy => ("Just a moment", "The lobby service is answering"),
            Reach::Offline => ("You're offline", "Host on the local network instead"),
            _ => ("Can't reach the lobby", "Host on the local network instead"),
        };
        for state in [Some(&host), private.as_ref(), quick.as_ref()]
            .into_iter()
            .flatten()
        {
            refused(kit, state, why, sub);
        }
        if (host.activated || private.as_ref().is_some_and(|state| state.activated))
            && !self.online_need_name(kit)
        {
            let private = private.as_ref().is_some_and(|state| state.activated);
            self.online_open(kit, Modal::HostGame(private));
        }
        if quick.is_some_and(|state| state.activated) && !self.online_need_name(kit) {
            self.menu.online.joined = None;
            self.mp_quick_join();
        }
        if join.activated || (entered && !busy) {
            self.online_join_friend(kit);
        }
        if servers.activated {
            self.online_open(kit, Modal::Servers);
        }
    }

    /// Join a friend's game from the typed code or address.
    fn online_join_friend(&mut self, kit: &mut Kit) {
        let entry = match mp::parse_join_entry(&self.menu.online.join) {
            Ok(entry) => entry,
            Err(why) => {
                self.menu.online.shake = Some(kit.anim.time);
                kit.cue(Cue::Denied);
                kit.toast(why, "");
                return;
            }
        };
        if matches!(entry, JoinEntry::Code(_)) {
            let refusal = match self.mp_reach(self.menu.online.offline) {
                Reach::Offline => Some((
                    "Invite codes need an internet connection",
                    "Use the host's enet:// address on your local network",
                )),
                Reach::Unreachable(_) => Some((
                    "Invite codes need the lobby service",
                    "A direct enet:// or noray:// address does not",
                )),
                Reach::Reachable => None,
            };
            if let Some((title, sub)) = refusal {
                self.menu.online.shake = Some(kit.anim.time);
                kit.cue(Cue::Denied);
                kit.toast(title, sub);
                return;
            }
        }
        if !self.online_need_name(kit) {
            self.menu.online.joined = None;
            self.mp_join_entry(&entry);
        }
    }

    /// The paper panel: the lobby bar, rooms and the games list, or why the
    /// Internet lobby cannot be used.
    fn online_panel(&mut self, kit: &mut Kit, rect: Rect, lan: bool, reach: &Reach) {
        let inner = kit.panel(rect, None, 21);
        if !lan && *reach != Reach::Reachable {
            self.online_netstate(kit, inner, reach);
            return;
        }
        let rem = kit.rem;
        let busy = self.mp_busy();
        let painter = kit.painter();
        let bar = Rect::from_min_size(inner.min, vec2(inner.width(), 2.4 * rem));
        let small = |width: f32, right: f32| {
            Rect::from_min_max(
                pos2(right - width, bar.top() + 0.2 * rem),
                pos2(right, bar.bottom() - 0.2 * rem),
            )
        };
        let mut x = bar.left();
        let room = (!lan).then(|| self.mp_room()).flatten();
        let mut refresh = None;
        let mut up = None;
        let mut chat = None;
        let mut add_room = None;
        if lan {
            let drawn = theme::text_in(
                &painter,
                bar,
                vec2(0.0, 0.5),
                "Local network",
                1.15 * rem,
                TextStyle::DisplayPlain(theme::INK),
            );
            x = drawn.right() + 0.8 * rem;
            refresh = Some(kit.button(
                Id::new("online-refresh"),
                small(6.0 * rem, bar.right()),
                "Refresh",
                ButtonStyle::Ghost,
                true,
            ));
            let nearby = match self.mp_lan_nearby() {
                Ok(names) if names.is_empty() => String::new(),
                Ok(names) => format!("Nearby: {}", names.join(", ")),
                Err(error) => error,
            };
            let room_for = bar.right() - 6.6 * rem - x;
            if !nearby.is_empty() && room_for > 3.0 * rem {
                let size = theme::fit_size(
                    painter.ctx(),
                    &nearby,
                    0.8 * rem,
                    room_for,
                    TextStyle::Plain(theme::INK_SOFT),
                );
                theme::text_in(
                    &painter,
                    Rect::from_min_max(pos2(x, bar.top()), pos2(x + room_for, bar.bottom())),
                    vec2(0.0, 0.5),
                    &nearby,
                    size,
                    TextStyle::Plain(theme::INK_SOFT),
                );
            }
        } else {
            if room.is_some() {
                let rect = Rect::from_min_size(
                    pos2(x, bar.top() + 0.2 * rem),
                    vec2(4.6 * rem, bar.height() - 0.4 * rem),
                );
                up = Some(kit.button(
                    Id::new("online-room-up"),
                    rect,
                    "‹ Up",
                    ButtonStyle::Ghost,
                    true,
                ));
                x = rect.right() + 0.7 * rem;
            }
            let location = match &room {
                Some(room) if room.name.is_empty() => "Public lobby / Room".to_owned(),
                Some(room) => format!("Public lobby / {}", room.name),
                None => "Public lobby".to_owned(),
            };
            let mut right = bar.right();
            if room.is_some() {
                let rect = small(9.0 * rem, right);
                right = rect.left() - 0.6 * rem;
                chat = Some(kit.button(
                    Id::new("online-room-chat"),
                    rect,
                    "Chat & players",
                    ButtonStyle::Ghost,
                    true,
                ));
            } else {
                let rect = small(5.4 * rem, right);
                right = rect.left() - 0.6 * rem;
                add_room = Some(kit.button(
                    Id::new("online-room-add"),
                    rect,
                    "+ Room",
                    ButtonStyle::Ghost,
                    !busy,
                ));
                let rect = small(6.0 * rem, right);
                right = rect.left() - 0.6 * rem;
                refresh = Some(kit.button(
                    Id::new("online-refresh"),
                    rect,
                    "Refresh",
                    ButtonStyle::Ghost,
                    !busy,
                ));
            }
            let size = theme::fit_size(
                painter.ctx(),
                &location,
                1.15 * rem,
                (right - x).max(2.0 * rem),
                TextStyle::DisplayPlain(theme::INK),
            );
            theme::text_in(
                &painter,
                Rect::from_min_max(pos2(x, bar.top()), pos2(right, bar.bottom())),
                vec2(0.0, 0.5),
                &location,
                size,
                TextStyle::DisplayPlain(theme::INK),
            );
        }
        let mut y = bar.bottom() + 0.5 * rem;

        // The lobby's rooms, as chips under the bar.
        if !lan && room.is_none() {
            let rooms = self.mp_room_listings();
            let mut chip_x = inner.left();
            let height = 2.2 * rem;
            for (index, listing) in rooms.iter().enumerate() {
                let label = if listing.protected {
                    format!("{} · Password", listing.name)
                } else {
                    listing.name.clone()
                };
                let width = (theme::measure(
                    painter.ctx(),
                    &label,
                    0.9 * rem,
                    TextStyle::DisplayPlain(theme::WHITE),
                )
                .x + 2.0 * rem)
                    .min(inner.width());
                if chip_x + width > inner.right() {
                    chip_x = inner.left();
                    y += height + 0.5 * rem;
                }
                let chip = Rect::from_min_size(pos2(chip_x, y), vec2(width, height));
                chip_x += width + 0.5 * rem;
                let state = kit.button(
                    Id::new(("online-room", index)),
                    chip,
                    &label,
                    ButtonStyle::Ghost,
                    listing.compatible && !busy,
                );
                refused(
                    kit,
                    &state,
                    if busy {
                        "Just a moment"
                    } else {
                        "This room runs another version"
                    },
                    "",
                );
                if state.activated && !self.online_need_name(kit) {
                    self.mp_enter_room(&listing.id);
                }
            }
            if !rooms.is_empty() {
                y += height + 0.5 * rem;
            }
        }
        painter.line_segment(
            [pos2(inner.left(), y), pos2(inner.right(), y)],
            ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.8)),
        );
        y += 0.6 * rem;
        let columns = game_columns(Rect::from_min_max(pos2(inner.left(), y), inner.max), rem);
        for (column, title) in columns.iter().zip(["Game", "Host", "Players", ""]) {
            kit.kicker(pos2(column.left(), y), title, theme::INK_SOFT);
        }
        y += 1.5 * rem;
        self.online_games(
            kit,
            Rect::from_min_max(pos2(inner.left(), y), inner.max),
            lan,
        );

        if refresh.is_some_and(|state| state.activated) {
            self.mp_refresh();
        }
        if up.is_some_and(|state| state.activated) {
            self.mp_leave_room();
            self.menu.online.scroll = 0;
        }
        if chat.is_some_and(|state| state.activated) {
            self.online_open(kit, Modal::RoomChat);
        }
        if let Some(state) = add_room {
            refused(
                kit,
                &state,
                "Just a moment",
                "The lobby service is answering",
            );
            if state.activated && !self.online_need_name(kit) {
                self.online_open(kit, Modal::CreateRoom);
            }
        }
    }

    /// The games list. Rows scrolled out of view stay reachable by
    /// direction keys at the list's edges.
    fn online_games(&mut self, kit: &mut Kit, rect: Rect, lan: bool) {
        let rem = kit.rem;
        let games = self.mp_games();
        let painter = kit.painter();
        if games.is_empty() {
            let text = if lan {
                self.mp_lan_error().unwrap_or_else(|| {
                    "No games on your network yet. Host one, or join by its enet:// address."
                        .to_owned()
                })
            } else if self.mp_listing() {
                "Looking for games…".to_owned()
            } else if self.mp_room().is_some() {
                "No games in this room yet. Host one!".to_owned()
            } else {
                "No games here yet. Host one!".to_owned()
            };
            theme::paragraph(
                &painter,
                rect.min + vec2(1.0 * rem, 0.6 * rem),
                rect.width() - 2.0 * rem,
                &text,
                1.0 * rem,
                theme::INK_SOFT,
            );
            return;
        }
        let row = 3.0 * rem;
        let gap = 0.45 * rem;
        let shown = (((rect.height() + gap) / (row + gap)).floor() as usize).max(1);
        let ids: Vec<Id> = (0..games.len())
            .map(|index| Id::new(("online-game", index)))
            .collect();
        let focused = kit
            .nav
            .moved
            .then(|| ids.iter().position(|id| kit.nav.focused() == Some(*id)))
            .flatten();
        let pointed = kit
            .ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| rect.contains(pos));
        let wheel = kit.ui.input(|input| input.raw_scroll_delta.y);
        let mut first = self.menu.online.scroll;
        if pointed && wheel.abs() > 0.5 && kit.nav.live() {
            first = if wheel > 0.0 {
                first.saturating_sub(1)
            } else {
                first + 1
            };
        }
        let first = scroll_window(first, shown, games.len(), focused);
        self.menu.online.scroll = first;
        let last = (first + shown).min(games.len());
        // Rows out of view: zero-height at the edge they would scroll in from,
        // the nearest first.
        for id in ids[..first].iter().rev() {
            kit.item(
                *id,
                Rect::from_min_size(rect.left_top(), vec2(rect.width(), 0.0)),
                focus::Kind::Button,
                true,
            );
        }
        for id in &ids[last..] {
            kit.item(
                *id,
                Rect::from_min_size(rect.left_bottom(), vec2(rect.width(), 0.0)),
                focus::Kind::Button,
                true,
            );
        }
        let busy = self.mp_busy();
        let mut chosen = None;
        for (slot, index) in (first..last).enumerate() {
            let game = &games[index];
            let id = ids[index];
            let r = Rect::from_min_size(
                pos2(rect.left(), rect.top() + slot as f32 * (row + gap)),
                vec2(rect.width(), row),
            );
            let state = kit.item(id, r, focus::Kind::Button, true);
            let players = game
                .players
                .map(|(players, capacity)| format!("{players} / {capacity}"))
                .unwrap_or_default();
            let watching = game
                .watchers
                .filter(|watchers| *watchers > 0)
                .map(|watchers| format!("{watchers} watching"));
            let label = format!(
                "{}{}{}{}",
                game.name,
                game.host
                    .as_ref()
                    .map(|host| format!(", hosted by {host}"))
                    .unwrap_or_default(),
                if game.protected { ", password" } else { "" },
                game.blocked
                    .map(|why| format!(", {why}"))
                    .unwrap_or_default(),
            );
            kit.describe(
                id,
                r,
                ui::WidgetType::Button,
                &format!(
                    "{label} {players}{}",
                    watching
                        .as_ref()
                        .map(|text| format!(", {text}"))
                        .unwrap_or_default()
                ),
                true,
            );
            let pop = kit.anim.focus(id, state.focused);
            let rr = theme::scaled(r, 1.0 + 0.015 * pop);
            let outline = theme::rounded_outline(rr, 0.7 * rem);
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Solid(Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    (90.0 + 115.0 * pop.clamp(0.0, 1.0)) as u8,
                )),
                1.0,
            );
            if state.focused {
                theme::stroke_outline(&painter, &outline, 2.0, theme::CRIMSON);
            }
            let alpha = if game.blocked.is_some() { 0.55 } else { 1.0 };
            let cells = game_columns(rr.shrink2(vec2(1.0 * rem, 0.0)), rem);
            let mut name_cell = cells[0];
            if game.protected {
                padlock(
                    &painter,
                    pos2(name_cell.left() + 0.55 * rem, name_cell.center().y),
                    1.1 * rem,
                    theme::with_alpha(Color32::from_rgb(0xc8, 0x8a, 0x10), alpha),
                );
                name_cell.min.x += 1.6 * rem;
            }
            let size = theme::fit_size(
                painter.ctx(),
                &game.name,
                1.05 * rem,
                name_cell.width(),
                TextStyle::DisplayPlain(theme::INK),
            );
            theme::text_in(
                &painter,
                name_cell,
                vec2(0.0, 0.5),
                &game.name,
                size,
                TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
            );
            if let Some(host) = &game.host {
                let size = theme::fit_size(
                    painter.ctx(),
                    host,
                    0.9 * rem,
                    cells[1].width(),
                    TextStyle::Plain(theme::INK),
                );
                theme::text_in(
                    &painter,
                    cells[1],
                    vec2(0.0, 0.5),
                    host,
                    size,
                    TextStyle::Plain(theme::with_alpha(theme::INK, alpha)),
                );
            }
            // Spectators, when the host lists them, under the player count.
            let players_at = if watching.is_some() { 0.3 } else { 0.5 };
            theme::text_in(
                &painter,
                cells[2],
                vec2(0.0, players_at),
                &players,
                0.95 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
            );
            if let Some(watching) = &watching {
                theme::text_in(
                    &painter,
                    cells[2],
                    vec2(0.0, 0.82),
                    watching,
                    0.72 * rem,
                    TextStyle::Plain(theme::with_alpha(theme::INK_SOFT, alpha)),
                );
            }
            if let Some(why) = game.blocked {
                theme::text_in(
                    &painter,
                    cells[3],
                    vec2(1.0, 0.5),
                    why,
                    0.8 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
            }
            if state.activated {
                chosen = Some(index);
            }
        }
        let Some(index) = chosen else {
            return;
        };
        let game = &games[index];
        if let Some(why) = game.blocked {
            kit.cue(Cue::Denied);
            kit.toast(
                if why == "Closed" {
                    "The host has closed the door"
                } else {
                    "This game runs another version"
                },
                "",
            );
        } else if busy {
            kit.cue(Cue::Denied);
            kit.toast("Just a moment", "The lobby service is answering");
        } else if !self.online_need_name(kit) {
            kit.cue(Cue::Confirm);
            self.menu.online.joined = Some(game.name.clone());
            self.mp_join(&game.target);
        }
    }

    /// Offline or the lobby service down: why, and what still works.
    fn online_netstate(&mut self, kit: &mut Kit, inner: Rect, reach: &Reach) {
        let rem = kit.rem;
        let (title, body, detail) = match reach {
            Reach::Offline => (
                "You're offline",
                "Internet games and rooms need a connection. Local battles, missions and local network games all still work.",
                None,
            ),
            Reach::Unreachable(error) => (
                "Can't reach the lobby",
                "You're connected, but the game lobby isn't answering. It may be back in a moment. Local network games still work.",
                Some(error.as_str()),
            ),
            Reach::Reachable => return,
        };
        let painter = kit.painter();
        let art = (11.0 * rem).min(inner.width() * 0.3);
        let text_width = inner.width().min(32.0 * rem);
        let body_galley = painter.layout(
            body.to_owned(),
            theme::body(1.0 * rem),
            theme::INK_SOFT,
            text_width,
        );
        let detail_galley = detail.map(|detail| {
            painter.layout(
                detail.to_owned(),
                theme::body(0.8 * rem),
                theme::with_alpha(theme::INK_SOFT, 0.8),
                text_width,
            )
        });
        let title_size = theme::fit_size(
            painter.ctx(),
            title,
            2.2 * rem,
            inner.width(),
            TextStyle::Title,
        );
        let title_height = theme::measure(painter.ctx(), title, title_size, TextStyle::Title).y;
        let total = art
            + 0.6 * rem
            + title_height
            + 0.6 * rem
            + body_galley.size().y
            + detail_galley
                .as_ref()
                .map_or(0.0, |galley| galley.size().y + 0.4 * rem)
            + 1.2 * rem
            + 3.0 * rem;
        let mut y = inner.center().y - total / 2.0;
        let bob = if kit.anim.reduce_motion {
            0.0
        } else {
            kit.ui.ctx().request_repaint();
            (kit.anim.time as f32 * 1.6).sin() * 0.3 * rem
        };
        kit.image(
            "s446",
            Rect::from_center_size(pos2(inner.center().x, y + art / 2.0 + bob), vec2(art, art)),
            -3.0,
            Color32::WHITE,
        );
        y += art + 0.6 * rem;
        let measured = theme::measure(painter.ctx(), title, title_size, TextStyle::Title);
        theme::text(
            &painter,
            pos2(inner.center().x - measured.x / 2.0, y),
            title,
            title_size,
            TextStyle::Title,
        );
        y += title_height + 0.6 * rem;
        let width = body_galley.size().x;
        let height = body_galley.size().y;
        painter.galley(
            pos2(inner.center().x - width / 2.0, y),
            body_galley,
            theme::INK_SOFT,
        );
        y += height;
        if let Some(galley) = detail_galley {
            y += 0.4 * rem;
            let (width, height) = (galley.size().x, galley.size().y);
            painter.galley(
                pos2(inner.center().x - width / 2.0, y),
                galley,
                theme::INK_SOFT,
            );
            y += height;
        }
        y += 1.2 * rem;
        let again = Rect::from_min_size(
            pos2(inner.center().x - 0.5 * rem - 9.0 * rem, y),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let local = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, y),
            vec2(13.0 * rem, 3.0 * rem),
        );
        let again = kit.button(
            Id::new("online-try-again"),
            again,
            "Try again",
            ButtonStyle::Primary,
            !self.mp_busy(),
        );
        let local = paper_button(
            kit,
            Id::new("online-to-lan"),
            local,
            "Play on local network",
            true,
        );
        if again.activated {
            self.menu.online.offline = self.mp_offline_check();
            self.menu.online.checked = Some(kit.anim.time);
            self.mp_refresh();
            if self.menu.online.offline {
                kit.toast("Still offline", "Check your connection");
            }
        }
        if local.activated {
            kit.cue(Cue::Tab);
            self.mp_open_tab(true);
            self.menu.online.scroll = 0;
        }
    }
}

/// The games list's columns: Game 2.1fr, Host 1.3fr, Players 1.1fr,
/// state 0.9fr.
fn game_columns(rect: Rect, rem: f32) -> [Rect; 4] {
    let gap = 1.0 * rem;
    let unit = (rect.width() - 3.0 * gap) / 5.4;
    let mut x = rect.left();
    [2.1, 1.3, 1.1, 0.9].map(|fr| {
        let cell = Rect::from_min_max(pos2(x, rect.top()), pos2(x + unit * fr, rect.bottom()));
        x = cell.right() + gap;
        cell
    })
}
