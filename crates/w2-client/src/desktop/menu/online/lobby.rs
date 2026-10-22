//! The game lobby: players, chat and spectators above the teams, the
//! landscape and the game's settings; Ready, the host's changes, the door
//! and Go! in the footer. Joining, a password, the start barrier and leaving
//! show over it.

use super::*;
use crate::network_transport::HOST_PEER;
use crate::scheme_library::SchemeKind;
use mp::{MpLobby, MpSettings};
use w2_net::PeerId;
use w2_net::lobby::SlotOwner;

/// What a lobby control asked for, applied after the lobby is drawn.
enum Act {
    Claim(usize),
    Release(usize),
    Ready(bool),
    Say,
    Go,
    Leave,
    Dismiss(PeerId),
    Door(bool),
    Apply,
    Cancel,
    Stage(MpSettings),
    Offer(Vec<usize>),
    Watch,
    SaveReplay,
    Password,
    Copy(String),
    EditSetup,
}

/// A dialog over the lobby.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlay {
    Connecting,
    Password,
    Starting,
    Leave,
}

fn plays(lobby: &MpLobby, peer: PeerId) -> bool {
    lobby
        .slots
        .iter()
        .any(|slot| slot.owner == SlotOwner::Peer(peer))
}

fn member_name(lobby: &MpLobby, peer: PeerId) -> String {
    lobby
        .members
        .iter()
        .find(|member| member.peer == peer)
        .map_or_else(
            || format!("Player {}", peer.0),
            |member| member.name.clone(),
        )
}

/// How the game is connected, under the lobby's title.
fn connection(lobby: &MpLobby) -> String {
    let way = if lobby.lan {
        "Local network"
    } else if !lobby.host {
        "Internet"
    } else if lobby.relay {
        "Internet · Noray"
    } else {
        "Internet · Direct"
    };
    if lobby.host && lobby.private {
        format!("{way} · Unlisted")
    } else {
        way.to_owned()
    }
}

/// An option word of the shared scheme.
fn option_word(setup: &crate::network_lobby::NetworkSetup, word: usize) -> Option<i32> {
    let options = w2_formats::schemes::OptionScheme::parse(setup.options.as_deref()?).ok()?;
    Some(options.raw_word_at(word)? as i32)
}

/// Worms per team: one number when every team has the same.
fn worms_per_team(setup: &crate::network_lobby::NetworkSetup, teams: usize) -> String {
    let counts: Vec<u8> = setup.choices[..teams.min(6)]
        .iter()
        .copied()
        .filter(|count| *count > 0)
        .collect();
    match counts.first() {
        Some(first) if counts.iter().all(|count| count == first) => first.to_string(),
        Some(_) => "Mixed".to_owned(),
        None => "—".to_owned(),
    }
}

/// Split `rect` into columns of `fractions`, `gap` apart.
fn columns<const N: usize>(rect: Rect, fractions: [f32; N], gap: f32) -> [Rect; N] {
    let total: f32 = fractions.iter().sum();
    let unit = (rect.width() - gap * (N as f32 - 1.0)) / total;
    let mut x = rect.left();
    fractions.map(|fr| {
        let cell = Rect::from_min_max(pos2(x, rect.top()), pos2(x + unit * fr, rect.bottom()));
        x = cell.right() + gap;
        cell
    })
}

impl DesktopShell {
    pub(super) fn online_lobby(&mut self, kit: &mut Kit, screen: Rect) {
        let Some(lobby) = self.mp_lobby() else {
            return;
        };
        let rem = kit.rem;
        if self.menu.online.lobby_opened.is_none() {
            self.menu.online.lobby_opened = Some(kit.anim.time);
            self.menu.online.password = None;
            self.menu.online.game_name = None;
            kit.nav.reset();
            kit.nav.prefer(Id::new("online-lobby-ready"));
        }
        let opened = self.menu.online.lobby_opened.unwrap_or_default();
        let size = vec2(
            (screen.width() * 0.96).min(100.0 * rem),
            (screen.height() * 0.9).min(58.0 * rem),
        );
        let inner = kit
            .modal_box(screen, size, "", None, opened)
            .expand2(vec2(0.8 * rem, 0.6 * rem));
        let mut acts = Vec::new();
        scoped(kit, |kit| self.lobby_body(kit, inner, &lobby, &mut acts));

        let overlay = if lobby.connecting.is_some() {
            Some(Overlay::Connecting)
        } else if lobby.password_needed {
            Some(Overlay::Password)
        } else if lobby.starting {
            Some(Overlay::Starting)
        } else if matches!(self.menu.online.modal, Some((Modal::Leave, _))) {
            Some(Overlay::Leave)
        } else {
            None
        };
        if let Some(overlay) = overlay {
            scoped(kit, |kit| {
                self.lobby_overlay(kit, screen, overlay, &lobby, &mut acts)
            });
        }
        if self.online_take_back(kit) {
            match overlay {
                Some(Overlay::Leave) => self.online_close(kit),
                Some(_) => acts.push(Act::Leave),
                None => self.online_open(kit, Modal::Leave),
            }
        }
        self.menu.prompts = Some(match overlay {
            None => vec![(Action::Confirm, "Select"), (Action::Back, "Leave")],
            Some(Overlay::Leave) => vec![(Action::Confirm, "Select"), (Action::Back, "Stay")],
            Some(_) => vec![(Action::Confirm, "Select"), (Action::Back, "Cancel")],
        });
        for act in acts {
            self.lobby_act(kit, act);
        }
    }

    fn lobby_act(&mut self, kit: &mut Kit, act: Act) {
        match act {
            Act::Claim(slot) => self.mp_claim(slot),
            Act::Release(slot) => self.mp_release(slot),
            Act::Ready(ready) => self.mp_set_ready(ready),
            Act::Say => self.mp_say(),
            Act::Go => {
                kit.cue(Cue::Start);
                self.mp_go();
            }
            Act::Leave => {
                self.menu.online.modal = None;
                self.mp_leave();
            }
            Act::Dismiss(peer) => self.mp_dismiss(peer),
            Act::Door(open) => self.mp_door(open),
            Act::Apply => self.mp_apply(),
            Act::Cancel => {
                self.mp_cancel_changes();
                self.menu.online.password = None;
                self.menu.online.game_name = None;
            }
            Act::Stage(settings) => self.mp_stage(settings),
            Act::Offer(chosen) => self.mp_offer(chosen),
            Act::Watch => self.mp_watch(),
            Act::SaveReplay => self.mp_save_replay(),
            Act::Password => self.mp_send_password(),
            Act::Copy(text) => {
                kit.ui.ctx().copy_text(text);
                kit.toast("Copied", "Send it to your friends");
            }
            Act::EditSetup => {
                // The lobby keeps running while the host edits the Play
                // setup; Online shows it again with the changes pending.
                kit.cue(Cue::Confirm);
                self.back();
                self.menu_enter(Screen::Play);
            }
        }
    }

    fn lobby_body(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
        let rem = kit.rem;
        let gap = 0.65 * rem;
        let painter = kit.painter();
        let title = match (lobby.host, lobby.private) {
            (true, true) => "Host private game",
            (true, false) => "Host game",
            (false, _) => "Game lobby",
        };
        let measured = theme::text(&painter, rect.min, title, 1.8 * rem, TextStyle::Title);
        theme::text_in(
            &painter,
            Rect::from_min_size(
                pos2(rect.left() + measured.x + 0.8 * rem, rect.top()),
                vec2(rect.width() / 2.0, measured.y),
            ),
            vec2(0.0, 0.6),
            &connection(lobby),
            0.8 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let footer_height = 3.2 * rem;
        let body = Rect::from_min_max(
            pos2(rect.left(), rect.top() + measured.y + 0.5 * rem),
            pos2(rect.right(), rect.bottom() - footer_height - gap),
        );
        let social_height = (body.height() - gap) * 0.9 / 2.05;
        let social = Rect::from_min_size(body.min, vec2(body.width(), social_height));
        let setup = Rect::from_min_max(pos2(body.left(), social.bottom() + gap), body.max);
        let [players, chat, watchers] = columns(social, [1.0, 1.8, 1.0], gap);
        let [teams, landscape, settings] = columns(setup, [1.0, 1.15, 1.65], gap);
        self.lobby_players(kit, players, lobby, acts);
        self.lobby_chat(kit, chat, lobby, acts);
        self.lobby_watchers(kit, watchers, lobby, acts);
        self.lobby_teams(kit, teams, lobby, acts);
        self.lobby_landscape(kit, landscape, lobby, acts);
        self.lobby_settings(kit, settings, lobby, acts);
        self.lobby_footer(
            kit,
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - footer_height), rect.max),
            lobby,
            acts,
        );
    }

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

    fn lobby_players(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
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

    fn lobby_chat(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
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
        // The invite: the host's code once listed, else its join address.
        let painter = kit.painter();
        let shared = lobby
            .code
            .clone()
            .map(|code| ("Invite code", code, "Copy code"))
            .or_else(|| {
                lobby
                    .address
                    .clone()
                    .map(|address| ("Address", address, "Copy"))
            });
        match shared {
            Some((label, value, copy)) => {
                let caption = theme::text_in(
                    &painter,
                    invite,
                    vec2(0.0, 0.5),
                    label,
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
                    copy,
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

    fn lobby_watchers(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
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

    fn lobby_teams(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Teams");
        let controls = if lobby.host { 2.4 * rem } else { 5.2 * rem };
        let list = Rect::from_min_max(
            content.min,
            pos2(content.right(), content.bottom() - controls - 0.4 * rem),
        );
        let row = 2.3 * rem;
        let mut y = list.top();
        for (index, slot) in lobby.slots.iter().enumerate() {
            if y + row > list.bottom() + 1.0 {
                break;
            }
            let r = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), row));
            y += row;
            let mine = slot.owner == SlotOwner::Peer(lobby.local);
            let open = slot.owner == SlotOwner::Open;
            let id = Id::new(("online-slot", index));
            let state = kit.item(
                id,
                r,
                focus::Kind::Button,
                !lobby.starting && (open || mine),
            );
            let owner = match slot.owner {
                SlotOwner::Open => "Open · choose to play".to_owned(),
                SlotOwner::Cpu => "Computer".to_owned(),
                SlotOwner::Peer(_) if mine => "You · choose to give up".to_owned(),
                SlotOwner::Peer(peer) => member_name(lobby, peer),
            };
            kit.describe(
                id,
                r,
                ui::WidgetType::Button,
                &format!("{}: {owner}", slot.team),
                open || mine,
            );
            let painter = kit.painter();
            if state.focused {
                theme::rounded(
                    &painter,
                    r,
                    0.4 * rem,
                    Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                );
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(r, 0.4 * rem),
                    2.0,
                    theme::CRIMSON,
                );
            }
            painter.line_segment(
                [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
                ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.35)),
            );
            let alpha = if open { 0.65 } else { 1.0 };
            theme::text_in(
                &painter,
                Rect::from_min_size(r.min + vec2(0.3 * rem, 0.0), vec2(1.2 * rem, row)),
                vec2(0.5, 0.5),
                &(index + 1).to_string(),
                1.0 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON_DEEP, alpha)),
            );
            let text = Rect::from_min_max(pos2(r.left() + 1.9 * rem, r.top()), r.max);
            let team = if slot.team.is_empty() {
                "Open team slot"
            } else {
                slot.team.as_str()
            };
            theme::text(
                &painter.with_clip_rect(text),
                pos2(text.left(), text.top() + 0.2 * rem),
                team,
                0.82 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
            );
            theme::text(
                &painter.with_clip_rect(text),
                pos2(text.left(), text.top() + 1.2 * rem),
                &owner,
                0.68 * rem,
                TextStyle::Plain(theme::with_alpha(theme::INK_SOFT, alpha)),
            );
            if state.activated {
                acts.push(if open {
                    Act::Claim(index)
                } else {
                    Act::Release(index)
                });
            }
        }
        if lobby.slots.is_empty() {
            theme::paragraph(
                &kit.painter(),
                list.min,
                list.width(),
                "The host's teams appear here.",
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
        let controls = Rect::from_min_max(
            pos2(content.left(), content.bottom() - controls),
            content.max,
        );
        if lobby.host {
            theme::paragraph(
                &kit.painter(),
                controls.min,
                controls.width(),
                "Your teams come from your Play setup. Choose one to play it.",
                0.72 * rem,
                theme::INK_SOFT,
            );
            return;
        }
        // A joiner brings teams from its own library.
        let per_player = lobby
            .policy
            .map_or(1, |policy| usize::from(policy.teams_per_player));
        let half = 2.4 * rem;
        let pick_row = Rect::from_min_size(controls.min, vec2(controls.width(), half));
        let remove = Rect::from_min_max(
            pos2(controls.left(), controls.bottom() - half),
            controls.max,
        );
        let add_width = 6.4 * rem;
        let pick = Rect::from_min_max(
            pick_row.min,
            pos2(pick_row.right() - add_width - 0.4 * rem, pick_row.bottom()),
        );
        let library = &lobby.library;
        let chosen = if library.is_empty() {
            None
        } else {
            Some(self.menu.online.team_pick.min(library.len() - 1))
        };
        let value = chosen.map_or_else(
            || "No teams".to_owned(),
            |index| {
                let name = &library[index];
                if lobby.confirmed.contains(&index) {
                    format!("{name} · in game")
                } else if lobby.offered.contains(&index) {
                    format!("{name} · offered")
                } else {
                    name.clone()
                }
            },
        );
        let step = kit.carousel(Id::new("online-team-pick"), pick, "Your team", &value);
        if step != 0 && !library.is_empty() {
            let count = library.len() as i32;
            let at = chosen.unwrap_or(0) as i32;
            self.menu.online.team_pick = (at + step).rem_euclid(count) as usize;
        }
        let can_add = !lobby.starting
            && chosen.is_some_and(|index| !lobby.offered.contains(&index))
            && lobby.offered.len() < per_player;
        let add = kit.button(
            Id::new("online-team-add"),
            Rect::from_min_max(pos2(pick.right() + 0.4 * rem, pick_row.top()), pick_row.max),
            "Add my team",
            ButtonStyle::Small,
            can_add,
        );
        let (why, sub) = if library.is_empty() {
            ("Your team library is empty", "Make a team in Teams first")
        } else if chosen.is_some_and(|index| lobby.offered.contains(&index)) {
            ("That team is already offered", "")
        } else {
            (
                "Team limit reached",
                "The host allows fewer teams per player",
            )
        };
        refused(kit, &add, why, sub);
        if add.activated
            && let Some(index) = chosen
        {
            let mut offered = lobby.offered.clone();
            offered.push(index);
            acts.push(Act::Offer(offered));
        }
        let own = lobby
            .slots
            .iter()
            .position(|slot| slot.owner == SlotOwner::Peer(lobby.local));
        let remove = kit.button(
            Id::new("online-team-remove"),
            remove,
            "Remove my team",
            ButtonStyle::Ghost,
            !lobby.starting && (!lobby.offered.is_empty() || own.is_some()),
        );
        if remove.activated {
            if lobby.offered.is_empty() {
                if let Some(slot) = own {
                    acts.push(Act::Release(slot));
                }
            } else {
                let mut offered = lobby.offered.clone();
                offered.pop();
                acts.push(Act::Offer(offered));
            }
        }
    }

    fn lobby_landscape(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Landscape");
        let painter = kit.painter();
        let link = lobby.host.then(|| {
            Rect::from_min_max(
                pos2(content.left(), content.bottom() - 1.8 * rem),
                content.max,
            )
        });
        let text_room = 3.4 * rem + link.map_or(0.0, |_| 1.8 * rem);
        let height = (content.width() * 696.0 / 1920.0).min(content.height() - text_room);
        let preview = Rect::from_min_size(content.min, vec2(content.width(), height.max(0.0)));
        theme::rounded(&painter, preview, 0.3 * rem, Fill::Solid(theme::SKY));
        match self.lobby_preview(kit, lobby) {
            Some(texture) => {
                painter.image(
                    texture,
                    preview.shrink(1.0),
                    theme::full_uv(),
                    Color32::WHITE,
                );
            }
            None if lobby.setup.is_some() => {
                theme::text_in(
                    &painter,
                    preview,
                    vec2(0.5, 0.5),
                    "Building the landscape…",
                    0.8 * rem,
                    TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.7)),
                );
            }
            None => {}
        }
        let (name, detail) = match &lobby.setup {
            Some(setup) => match &setup.terrain {
                Some(recipe) => (
                    "Terrain editor landscape".to_owned(),
                    format!(
                        "{} theme · {} water",
                        file_name(&recipe.settings.theme),
                        file_name(&recipe.settings.water)
                    ),
                ),
                // Data/land.dat is the landscape last generated in Setup.
                None if file_name(&setup.landscape.path).eq_ignore_ascii_case("land.dat") => {
                    ("Current landscape".to_owned(), setup.landscape.path.clone())
                }
                None => (file_name(&setup.landscape.path).to_owned(), String::new()),
            },
            None => ("Waiting for the host's Setup".to_owned(), String::new()),
        };
        let mut y = preview.bottom() + 0.5 * rem;
        let size = theme::fit_size(
            painter.ctx(),
            &name,
            0.95 * rem,
            content.width(),
            TextStyle::DisplayPlain(theme::INK),
        );
        theme::text(
            &painter,
            pos2(content.left(), y),
            &name,
            size,
            TextStyle::DisplayPlain(theme::INK),
        );
        y += 1.4 * rem;
        if !detail.is_empty() {
            theme::text(
                &painter.with_clip_rect(content),
                pos2(content.left(), y),
                &detail,
                0.75 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
        }
        if let Some(link) = link {
            let state = kit.button(
                Id::new("online-lobby-edit-setup"),
                link,
                "Change in Play setup ›",
                ButtonStyle::Link,
                !lobby.starting,
            );
            if state.activated {
                acts.push(Act::EditSetup);
            }
        }
    }

    /// The shared landscape's picture: the joiner's Setup check builds it;
    /// the host's is built here from the Setup it shares.
    fn lobby_preview(&mut self, kit: &Kit, lobby: &MpLobby) -> Option<ui::TextureId> {
        let setup = lobby.setup.as_ref()?;
        let digest = setup.digest().ok()?;
        let state = &mut self.menu.online;
        if let Some((key, texture)) = &state.preview
            && *key == digest
        {
            return Some(texture.id());
        }
        let ctx = kit.ui.ctx().clone();
        let upload = |image: &ui::ColorImage, state: &mut OnlineState| {
            let texture = ctx.load_texture(
                "online-lobby-landscape",
                image.clone(),
                ui::TextureOptions::LINEAR,
            );
            let id = texture.id();
            state.preview = Some((digest, texture));
            id
        };
        if !lobby.host {
            let (key, image) = self.mp_guest_preview()?;
            return (key == digest).then(|| upload(&image, &mut self.menu.online));
        }
        match &self.menu.online.preview_job {
            Some((key, receiver)) if *key == digest => match receiver.try_recv() {
                Ok(Ok(image)) => {
                    self.menu.online.preview_job = None;
                    Some(upload(&image, &mut self.menu.online))
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // Keep the failed digest so it is not rebuilt every frame.
                    self.menu.online.preview_job = None;
                    self.menu.online.preview = None;
                    self.menu.online.preview_failed = Some(digest);
                    None
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    None
                }
            },
            _ if self.menu.online.preview_failed == Some(digest) => None,
            _ => {
                let job = self.mp_preview_job(setup);
                self.menu.online.preview_job = job.map(|receiver| (digest, receiver));
                None
            }
        }
    }

    fn lobby_settings(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Game settings");
        let gap = 0.3 * rem;
        // The host's grid adds the password and scheme rows; rows shrink
        // rather than spill out of a short window.
        let rows = if lobby.settings.is_some() { 7.0 } else { 5.0 };
        let row = ((content.height() - (rows - 1.0) * gap) / rows).min(2.15 * rem);
        let [left, right] = columns(content, [1.0, 1.0], 0.55 * rem);
        let cell = |column: Rect, index: usize| {
            Rect::from_min_size(
                pos2(column.left(), content.top() + index as f32 * (row + gap)),
                vec2(column.width(), row),
            )
        };
        let wide =
            |index: usize| Rect::from_min_size(cell(left, index).min, vec2(content.width(), row));
        let setup = lobby.setup.as_ref();
        let teams = lobby.slots.len().max(1);
        let worms = setup.map_or_else(|| "—".to_owned(), |setup| worms_per_team(setup, teams));
        let word = |word: usize, unit: &str| {
            setup
                .and_then(|setup| option_word(setup, word))
                .map_or_else(|| "—".to_owned(), |value| format!("{value}{unit}"))
        };
        let (turn, round, energy) = (word(1, " s"), word(0, " min"), word(28, ""));
        // Victories Required (#33): the host's series target, part of the
        // confirmed offer and fixed while a series is in progress.
        let enabled = !lobby.starting;
        match &lobby.settings {
            Some(settings) => {
                let mut staged = settings.clone();
                // The name and password are staged with the rest until Apply.
                let name_id = Id::new("online-setting-name");
                if self.menu.online.typing_was != Some(name_id) && !lobby.staged {
                    self.menu.online.game_name = Some(
                        settings
                            .name
                            .clone()
                            .unwrap_or_else(|| lobby.game_name.clone()),
                    );
                }
                let default_name = self.mp_default_game_name();
                if self.lobby_text_row(
                    kit,
                    wide(0),
                    name_id,
                    ("Game name", default_name.as_str()),
                    Text::GameName,
                    crate::network_discovery::MAX_LISTED_NAME,
                ) {
                    staged.name = self.menu.online.game_name.clone();
                }
                let allowed = small_stepper(
                    kit,
                    Id::new("online-setting-allowed"),
                    cell(left, 1),
                    "Teams allowed",
                    &settings.teams_allowed.to_string(),
                    enabled,
                );
                let per = small_stepper(
                    kit,
                    Id::new("online-setting-per-player"),
                    cell(right, 1),
                    "Teams per player",
                    &settings.teams_per_player.to_string(),
                    enabled,
                );
                if allowed != 0 {
                    staged.teams_allowed =
                        (i32::from(settings.teams_allowed) + allowed).clamp(2, 6) as u8;
                }
                if per != 0 {
                    staged.teams_per_player = (i32::from(settings.teams_per_player) + per)
                        .clamp(1, i32::from(w2_net::lobby::MAX_TEAMS_PER_PLAYER))
                        as u8;
                }
                if (allowed != 0 || per != 0) && staged == *settings {
                    kit.cue(Cue::Denied);
                }
                info_row(kit, cell(left, 2), "Worms per team", &worms);
                info_row(kit, cell(right, 2), "Turn time", &turn);
                info_row(kit, cell(left, 3), "Round time", &round);
                info_row(kit, cell(right, 3), "Starting energy", &energy);
                let password_id = Id::new("online-setting-password");
                if self.menu.online.typing_was != Some(password_id) && !lobby.staged {
                    self.menu.online.password = Some(settings.password.clone().unwrap_or_default());
                }
                if self.lobby_text_row(
                    kit,
                    wide(4),
                    password_id,
                    ("Password", "None: anyone may join"),
                    Text::Password,
                    w2_net::lobby::MAX_NAME_BYTES,
                ) {
                    staged.password = self.menu.online.password.clone();
                }
                // The schemes are the host's Play setup, shared on Apply;
                // loading one needs that screen, so the rows open it.
                for (column, id, label, kind) in [
                    (
                        left,
                        "online-setting-options",
                        "Options",
                        SchemeKind::Options,
                    ),
                    (
                        right,
                        "online-setting-weapons",
                        "Weapons",
                        SchemeKind::Weapons,
                    ),
                ] {
                    let scheme = self.modern_scheme_label(kind);
                    if link_row(kit, Id::new(id), cell(column, 5), label, &scheme, enabled) {
                        acts.push(Act::EditSetup);
                    }
                }
                let wins = small_stepper(
                    kit,
                    Id::new("online-setting-victories"),
                    wide(6),
                    if settings.series_fixed {
                        "Victories required (fixed until the series ends)"
                    } else {
                        "Victories required"
                    },
                    &settings.victories.to_string(),
                    enabled && !settings.series_fixed,
                );
                if wins != 0 {
                    staged.victories = (i32::from(settings.victories) + wins).clamp(
                        i32::from(w2_net::MIN_VICTORIES),
                        i32::from(w2_net::MAX_VICTORIES),
                    ) as u8;
                    if staged.victories == settings.victories {
                        kit.cue(Cue::Denied);
                    }
                }
                if staged != *settings && enabled {
                    acts.push(Act::Stage(staged));
                }
            }
            None => {
                let name = self
                    .menu
                    .online
                    .joined
                    .clone()
                    .unwrap_or_else(|| lobby.game_name.clone());
                info_row(kit, wide(0), "Game name", &name);
                let policy = lobby.policy;
                info_row(
                    kit,
                    cell(left, 1),
                    "Teams per player",
                    &policy.map_or_else(|| "—".to_owned(), |p| p.teams_per_player.to_string()),
                );
                info_row(
                    kit,
                    cell(right, 1),
                    "Password",
                    match policy {
                        Some(policy) if policy.protected => "On",
                        Some(_) => "Off",
                        None => "—",
                    },
                );
                info_row(kit, cell(left, 2), "Worms per team", &worms);
                info_row(kit, cell(right, 2), "Turn time", &turn);
                info_row(kit, cell(left, 3), "Round time", &round);
                info_row(kit, cell(right, 3), "Starting energy", &energy);
                info_row(
                    kit,
                    wide(4),
                    "Victories required",
                    &policy.map_or_else(|| "—".to_owned(), |p| p.victories.to_string()),
                );
            }
        }
    }

    /// A settings row holding a text field: caption left, field right.
    /// Returns whether the text changed.
    fn lobby_text_row(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        id: Id,
        (label, hint): (&str, &str),
        text: Text,
        limit: usize,
    ) -> bool {
        let rem = kit.rem;
        theme::rounded(
            &kit.painter(),
            rect,
            0.5 * rem,
            Fill::Solid(theme::ink(0.08)),
        );
        theme::text_in(
            &kit.painter(),
            rect.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            label,
            0.78 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let field = Rect::from_min_max(
            pos2(rect.left() + 6.5 * rem, rect.top() + 0.2 * rem),
            rect.max - vec2(0.3 * rem, 0.2 * rem),
        );
        let (_, changed) = self.online_field(kit, id, field, text, hint, limit, false);
        changed
    }

    fn lobby_footer(&mut self, kit: &mut Kit, rect: Rect, lobby: &MpLobby, acts: &mut Vec<Act>) {
        let rem = kit.rem;
        let painter = kit.painter();
        painter.line_segment(
            [rect.left_top(), rect.right_top()],
            ui::Stroke::new(1.0, theme::DIVIDER),
        );
        let row = Rect::from_min_max(pos2(rect.left(), rect.top() + 0.5 * rem), rect.max);
        let height = 2.4 * rem;
        let mut right = row.right();
        let mut button = |kit: &mut Kit, id: &str, label: &str, width: f32, style, enabled| {
            let r = Rect::from_min_size(
                pos2(right - width, row.center().y - height / 2.0),
                vec2(width, height),
            );
            right = r.left() - 0.45 * rem;
            kit.button(Id::new(("online-lobby", id)), r, label, style, enabled)
        };
        let enabled = !lobby.starting;
        let leave = button(kit, "leave", "Leave", 5.0 * rem, ButtonStyle::Ghost, true);
        if leave.activated {
            self.online_open(kit, Modal::Leave);
        }
        if lobby.host {
            let go = button(
                kit,
                "go",
                "Go!",
                4.2 * rem,
                ButtonStyle::Primary,
                enabled && lobby.blocker.is_none() && !lobby.pending,
            );
            if lobby.pending {
                refused(
                    kit,
                    &go,
                    "Apply your changes first",
                    "Everyone confirms them again",
                );
            } else if let Some(blocker) = &lobby.blocker {
                refused(kit, &go, "Not ready to start", blocker);
            }
            if go.activated {
                acts.push(Act::Go);
            }
            let open = lobby.policy.is_some_and(|policy| policy.open);
            let door = button(
                kit,
                "door",
                if open { "Close door" } else { "Open door" },
                6.6 * rem,
                ButtonStyle::Primary,
                enabled,
            );
            if door.activated {
                acts.push(Act::Door(!open));
            }
            let apply = button(
                kit,
                "apply",
                "Apply",
                5.0 * rem,
                ButtonStyle::Primary,
                enabled && lobby.pending,
            );
            if apply.activated {
                acts.push(Act::Apply);
            }
            let cancel = button(
                kit,
                "cancel",
                "Cancel changes",
                8.2 * rem,
                ButtonStyle::Ghost,
                enabled && lobby.staged,
            );
            if cancel.activated {
                acts.push(Act::Cancel);
            }
        }
        if lobby.replay {
            let save = button(
                kit,
                "replay",
                "Save replay",
                7.0 * rem,
                ButtonStyle::Ghost,
                true,
            );
            if save.activated {
                acts.push(Act::SaveReplay);
            }
        }
        // Ready: a checkbox with its caption.
        let ready_rect = Rect::from_min_size(
            pos2(right - 6.2 * rem, row.center().y - height / 2.0),
            vec2(6.2 * rem, height),
        );
        right = ready_rect.left() - 0.6 * rem;
        let id = Id::new("online-lobby-ready");
        let can = enabled && lobby.can_ready;
        let state = kit.item(id, ready_rect, focus::Kind::Button, can);
        kit.describe(id, ready_rect, ui::WidgetType::Checkbox, "Ready", can);
        let tick = Rect::from_min_size(
            pos2(
                ready_rect.left() + 0.4 * rem,
                ready_rect.center().y - 0.7 * rem,
            ),
            vec2(1.4 * rem, 1.4 * rem),
        );
        if state.focused {
            theme::rounded(
                &painter,
                ready_rect,
                0.6 * rem,
                Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
            );
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(ready_rect, 0.6 * rem),
                2.0,
                theme::CRIMSON,
            );
        }
        let alpha = if can { 1.0 } else { 0.45 };
        theme::rounded(
            &painter,
            tick,
            0.3 * rem,
            Fill::Solid(theme::with_alpha(theme::WHITE, alpha)),
        );
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(tick, 0.3 * rem),
            2.0,
            theme::with_alpha(theme::INPUT_BORDER, alpha),
        );
        if lobby.ready {
            painter.add(ui::Shape::line(
                vec![
                    tick.left_center() + vec2(0.25 * rem, 0.0),
                    tick.center_bottom() - vec2(0.1 * rem, 0.3 * rem),
                    tick.right_top() + vec2(-0.25 * rem, 0.3 * rem),
                ],
                ui::Stroke::new(0.22 * rem, theme::CRIMSON),
            ));
        }
        theme::text_in(
            &painter,
            Rect::from_min_max(
                pos2(tick.right() + 0.5 * rem, ready_rect.top()),
                ready_rect.max,
            ),
            vec2(0.0, 0.5),
            "Ready",
            1.0 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
        );
        refused(
            kit,
            &state,
            "Not ready yet",
            lobby.note.as_deref().unwrap_or("Wait for the host's Setup"),
        );
        if state.activated {
            kit.cue(Cue::Toggle);
            acts.push(Act::Ready(!lobby.ready));
        }
        // Status on the left: the latest message, the start blocker or the
        // Setup check, and whether changes wait for Apply.
        let status = Rect::from_min_max(row.min, pos2(right, row.bottom()));
        let message = self.mp_message().to_owned();
        let text = if !message.is_empty() {
            message
        } else if let Some(note) = &lobby.note {
            note.clone()
        } else if lobby.host {
            "Configure the game, open the door to invite players, then close it before Go."
                .to_owned()
        } else {
            "Only the host can change the setup or start the match.".to_owned()
        };
        let clipped = painter.with_clip_rect(status);
        let galley = clipped.layout(text, theme::body(0.75 * rem), theme::INK, status.width());
        let lines = galley.size().y;
        let pending = lobby.pending.then_some("Changes pending · Apply to share");
        let total = lines + pending.map_or(0.0, |_| 1.1 * rem);
        let top = (status.center().y - total / 2.0).max(status.top());
        clipped.galley(pos2(status.left(), top), galley, theme::INK);
        if let Some(pending) = pending {
            theme::text(
                &clipped,
                pos2(status.left(), top + lines + 0.1 * rem),
                pending,
                0.75 * rem,
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
            );
        }
    }

    fn lobby_overlay(
        &mut self,
        kit: &mut Kit,
        screen: Rect,
        overlay: Overlay,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let (title, size) = match overlay {
            Overlay::Connecting => ("Connecting…", vec2(32.0 * rem, 15.0 * rem)),
            Overlay::Password => ("Game password", vec2(34.0 * rem, 20.0 * rem)),
            Overlay::Starting => ("Starting the match…", vec2(36.0 * rem, 20.0 * rem)),
            Overlay::Leave => ("Leave the game?", vec2(34.0 * rem, 18.0 * rem)),
        };
        let opened = match (overlay, self.menu.online.modal) {
            (Overlay::Leave, Some((_, opened))) => opened,
            _ => 0.0,
        };
        let inner = kit.modal_box(screen, size, title, None, opened);
        let painter = kit.painter();
        let text = match overlay {
            Overlay::Connecting => format!(
                "Waiting for the host to let you in. {}",
                lobby.connecting.map(clock).unwrap_or_default()
            ),
            Overlay::Password => "This game needs a password to join.".to_owned(),
            Overlay::Starting if lobby.waiting.is_empty() => {
                "Everyone has confirmed. The match is about to begin.".to_owned()
            }
            Overlay::Starting => format!("Waiting for: {}", lobby.waiting.join(", ")),
            Overlay::Leave if lobby.host => {
                "The game closes for everyone in it. Your own Setup and teams are kept.".to_owned()
            }
            Overlay::Leave => {
                "You return to the game list. Your own Setup and teams are kept.".to_owned()
            }
        };
        let height = theme::paragraph(
            &painter,
            inner.min,
            inner.width(),
            &text,
            1.0 * rem,
            theme::INK,
        );
        // The connecting and starting messages repeat the text above.
        if !self.mp_message().is_empty() && overlay == Overlay::Password {
            theme::paragraph(
                &painter,
                pos2(inner.left(), inner.top() + height + 0.4 * rem),
                inner.width(),
                self.mp_message(),
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
        let y = inner.bottom() - 3.0 * rem;
        let left = Rect::from_min_size(
            pos2(inner.center().x - 0.5 * rem - 9.0 * rem, y),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let right = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, y),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let single = Rect::from_center_size(
            pos2(inner.center().x, y + 1.5 * rem),
            vec2(10.0 * rem, 3.0 * rem),
        );
        match overlay {
            Overlay::Connecting | Overlay::Starting => {
                kit.nav.prefer(Id::new("online-overlay-cancel"));
                let cancel = kit.button(
                    Id::new("online-overlay-cancel"),
                    single,
                    if overlay == Overlay::Starting {
                        "Cancel start"
                    } else {
                        "Cancel"
                    },
                    ButtonStyle::Ghost,
                    true,
                );
                if cancel.activated {
                    acts.push(Act::Leave);
                }
            }
            Overlay::Password => {
                let field = Rect::from_min_size(
                    pos2(inner.left(), inner.top() + height + 2.0 * rem),
                    vec2(inner.width(), 2.8 * rem),
                );
                let (entered, _) = self.online_field(
                    kit,
                    Id::new("online-game-password"),
                    field,
                    Text::Shared(mp::MpField::GamePassword),
                    "Password",
                    64,
                    false,
                );
                let leave = kit.button(
                    Id::new("online-password-leave"),
                    left,
                    "Leave",
                    ButtonStyle::Ghost,
                    true,
                );
                let join = kit.button(
                    Id::new("online-password-join"),
                    right,
                    "Join",
                    ButtonStyle::Primary,
                    true,
                );
                if join.activated || entered {
                    acts.push(Act::Password);
                }
                if leave.activated {
                    acts.push(Act::Leave);
                }
            }
            Overlay::Leave => {
                let stay = kit.button(
                    Id::new("online-leave-stay"),
                    left,
                    "Stay",
                    ButtonStyle::Ghost,
                    true,
                );
                let leave = kit.button(
                    Id::new("online-leave-go"),
                    right,
                    "Leave",
                    ButtonStyle::Primary,
                    true,
                );
                if stay.activated {
                    self.online_close(kit);
                }
                if leave.activated {
                    acts.push(Act::Leave);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_the_width_by_fraction() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(110.0, 10.0));
        let [a, b] = columns(rect, [1.0, 1.0], 10.0);
        assert_eq!((a.left(), a.right()), (0.0, 50.0));
        assert_eq!((b.left(), b.right()), (60.0, 110.0));
        let [a, b, c] = columns(rect, [1.0, 2.0, 2.0], 5.0);
        assert_eq!(a.width(), 20.0);
        assert_eq!(b.width(), 40.0);
        assert!((c.right() - 110.0).abs() < 1e-3);
    }
}
