//! Lobby member roster, chat pane and spectator list.

use super::*;
use crate::network_transport::HOST_PEER;

impl DesktopShell {
    /// A member's line: flag, name and marks, with the host's Dismiss.
    fn lobby_member(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        member: &mp::Member,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let painter = kit.painter().with_clip_rect(rect);
        flag(
            kit,
            Rect::from_min_size(
                pos2(rect.left(), rect.center().y - 0.55 * rem),
                vec2(1.35 * rem, 1.1 * rem),
            ),
            member.nation,
        );
        let mut name = member.name.clone();
        if member.peer == HOST_PEER {
            name.push_str(" (host)");
        }
        if member.peer == lobby.local {
            name.push_str(" · you");
        }
        if member.ready {
            name.push_str(" · Ready");
        }
        if let Some((_, rtt)) = lobby
            .peer_pings
            .iter()
            .find(|(peer, _)| *peer == member.peer)
        {
            name.push_str(" · ");
            name.push_str(&ping::format_ping(*rtt));
        }
        let mut text = Rect::from_min_max(pos2(rect.left() + 1.8 * rem, rect.top()), rect.max);
        if lobby.host && member.peer != HOST_PEER {
            let dismiss = Rect::from_min_max(
                pos2(rect.right() - 5.0 * rem, rect.top() + 0.1 * rem),
                pos2(rect.right(), rect.bottom() - 0.1 * rem),
            );
            text.max.x = dismiss.left() - 0.3 * rem;
            let state = kit.button(
                Id::new(("online-dismiss", member.peer.0)),
                dismiss,
                "Dismiss",
                ButtonStyle::Ghost,
                !lobby.starting,
            );
            if state.activated {
                acts.push(Act::Dismiss(member.peer));
            }
        }
        let size = theme::fit_size(
            painter.ctx(),
            &name,
            0.85 * rem,
            text.width(),
            TextStyle::DisplayPlain(theme::INK),
        );
        theme::text_in(
            &painter,
            text,
            vec2(0.0, 0.5),
            &name,
            size,
            TextStyle::DisplayPlain(theme::INK),
        );
    }

    pub(super) fn lobby_players(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Players & Teams");
        let painter = kit.painter().with_clip_rect(content);
        let line = 1.6 * rem;
        let mut y = content.top();
        let mut any = false;
        let divider = |y: f32| {
            painter.line_segment(
                [pos2(content.left(), y), pos2(content.right(), y)],
                ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.35)),
            );
        };
        for member in lobby
            .members
            .iter()
            .filter(|member| plays(lobby, member.peer))
        {
            if y + line > content.bottom() {
                break;
            }
            any = true;
            let row = Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), line));
            self.lobby_member(kit, row, lobby, member, acts);
            y += line;
            for slot in lobby
                .slots
                .iter()
                .filter(|slot| slot.owner == SlotOwner::Peer(member.peer))
            {
                theme::text(
                    &painter,
                    pos2(content.left() + 1.8 * rem, y),
                    &slot.team,
                    0.78 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
                y += 1.15 * rem;
            }
            y += 0.2 * rem;
            divider(y);
            y += 0.3 * rem;
        }
        let computer: Vec<&str> = lobby
            .slots
            .iter()
            .filter(|slot| slot.owner == SlotOwner::Cpu)
            .map(|slot| slot.team.as_str())
            .collect();
        if !computer.is_empty() && y + line < content.bottom() {
            any = true;
            theme::text(
                &painter,
                pos2(content.left(), y + 0.2 * rem),
                "Computer",
                0.85 * rem,
                TextStyle::DisplayPlain(theme::INK),
            );
            y += line;
            for team in computer {
                theme::text(
                    &painter,
                    pos2(content.left() + 1.8 * rem, y),
                    team,
                    0.78 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
                y += 1.15 * rem;
            }
        }
        if !any {
            theme::paragraph(
                &painter,
                content.min,
                content.width(),
                if lobby.slots.is_empty() {
                    "Waiting for the host's teams."
                } else {
                    "Choose a team below to play."
                },
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
    }

    pub(super) fn lobby_chat(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Chat");
        let row = 2.2 * rem;
        let invite = Rect::from_min_max(pos2(content.left(), content.bottom() - row), content.max);
        let entry_row = Rect::from_min_size(
            pos2(content.left(), invite.top() - 0.4 * rem - row),
            vec2(content.width(), row),
        );
        let log = Rect::from_min_max(
            content.min,
            pos2(content.right(), entry_row.top() - 0.4 * rem),
        );
        chat_log(kit, log, &lobby.chat, "Say hello to the other players.");
        let field = Rect::from_min_max(
            entry_row.min,
            pos2(entry_row.right() - 4.8 * rem, entry_row.bottom()),
        );
        let (entered, _) = self.online_field(
            kit,
            Id::new("online-lobby-chat"),
            field,
            Text::Shared(mp::MpField::LobbyChat),
            "Message the game…",
            200,
            false,
        );
        let send = kit.button(
            Id::new("online-lobby-send"),
            Rect::from_min_max(
                pos2(field.right() + 0.4 * rem, entry_row.top()),
                entry_row.max,
            ),
            "Send",
            ButtonStyle::Small,
            true,
        );
        if send.activated || entered {
            acts.push(Act::Say);
        }
        // Share only the invite code so the relay domain stays out of the lobby.
        let painter = kit.painter();
        match lobby.code.clone() {
            Some(value) => {
                let caption = theme::text_in(
                    &painter,
                    invite,
                    vec2(0.0, 0.5),
                    "Invite code",
                    0.72 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
                let button =
                    Rect::from_min_max(pos2(invite.right() - 6.6 * rem, invite.top()), invite.max);
                let boxed = Rect::from_min_max(
                    pos2(caption.right() + 0.5 * rem, invite.top()),
                    pos2(button.left() - 0.5 * rem, invite.bottom()),
                );
                theme::rounded(&painter, boxed, 0.3 * rem, Fill::Solid(theme::WHITE));
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(boxed, 0.3 * rem),
                    1.0,
                    theme::INPUT_BORDER,
                );
                let size = theme::fit_size(
                    painter.ctx(),
                    &value,
                    0.9 * rem,
                    boxed.width() - 0.8 * rem,
                    TextStyle::DisplayPlain(theme::INK),
                );
                theme::text_in(
                    &painter,
                    boxed.shrink2(vec2(0.4 * rem, 0.0)),
                    vec2(0.0, 0.5),
                    &value,
                    size,
                    TextStyle::DisplayPlain(theme::INK),
                );
                let state = kit.button(
                    Id::new("online-lobby-copy"),
                    button,
                    "Copy code",
                    ButtonStyle::Ghost,
                    true,
                );
                if state.activated {
                    acts.push(Act::Copy(value));
                }
            }
            None => {
                let note = if lobby.lan {
                    "Local network game"
                } else if lobby.host {
                    "The invite code appears once the game is listed."
                } else {
                    ""
                };
                theme::text_in(
                    &painter,
                    invite,
                    vec2(0.0, 0.5),
                    note,
                    0.72 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
            }
        }
    }

    pub(super) fn lobby_watchers(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Having a Look");
        let button = (!lobby.host).then(|| {
            Rect::from_min_max(
                pos2(content.left(), content.bottom() - 2.2 * rem),
                content.max,
            )
        });
        let list_bottom = button.map_or(content.bottom(), |button| button.top() - 0.4 * rem);
        let line = 1.6 * rem;
        let mut y = content.top();
        let watchers: Vec<&mp::Member> = lobby
            .members
            .iter()
            .filter(|member| !plays(lobby, member.peer))
            .collect();
        for member in &watchers {
            if y + line > list_bottom {
                break;
            }
            let row = Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), line));
            self.lobby_member(kit, row, lobby, member, acts);
            y += line + 0.2 * rem;
        }
        if watchers.is_empty() {
            theme::text(
                &kit.painter(),
                content.min,
                "No spectators",
                0.8 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
        }
        if let Some(button) = button {
            let playing = plays(lobby, lobby.local) || !lobby.offered.is_empty();
            let state = kit.button(
                Id::new("online-lobby-spectate"),
                button,
                "Spectate",
                ButtonStyle::Ghost,
                playing && !lobby.starting,
            );
            refused(kit, &state, "You are already watching", "");
            if state.activated {
                acts.push(Act::Watch);
            }
        }
    }
}
