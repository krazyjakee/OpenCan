//! The game lobby: players, chat and spectators above the teams, the
//! landscape and the game's settings; Ready, the host's changes, the door
//! and Go! in the footer. Joining, a password, the start barrier and leaving
//! show over it.

use super::*;
use crate::desktop::multiplayer::ping::{self, PingQuality};
use mp::{MpLobby, MpSettings};
use w2_net::PeerId;
use w2_net::lobby::SlotOwner;

mod chrome;
mod members;
mod setup;
mod teams;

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
    let mut text = if lobby.host && lobby.private {
        format!("{way} · Unlisted")
    } else {
        way.to_owned()
    };
    if let Some(rtt) = lobby.host_ping {
        text.push_str(" · ");
        text.push_str(&ping::format_ping(rtt));
    }
    text
}

fn ping_colour(rtt: std::time::Duration) -> ui::Color32 {
    match ping::ping_quality(rtt) {
        PingQuality::Good => theme::TEAM_COLOURS[2],
        PingQuality::Fair => theme::TEAM_COLOURS[3],
        PingQuality::Poor => theme::TEAM_COLOURS[0],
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
        let subtitle_x = if let Some(rtt) = lobby.host_ping {
            let dot_center = pos2(
                rect.left() + measured.x + 1.0 * rem,
                rect.top() + measured.y * 0.56,
            );
            painter.circle_filled(dot_center, 0.28 * rem, ping_colour(rtt));
            rect.left() + measured.x + 1.55 * rem
        } else {
            rect.left() + measured.x + 0.8 * rem
        };
        theme::text_in(
            &painter,
            Rect::from_min_size(
                pos2(subtitle_x, rect.top()),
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
