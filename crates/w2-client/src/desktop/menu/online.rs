//! Internet and local-network multiplayer, and the game lobby.
//!
//! The Online screen draws the shell's Multiplayer view for every phase
//! before a match: choosing, hosting or joining a game, rooms in the Internet
//! lobby, and the game lobby itself. Every control calls the multiplayer
//! state machine (`multiplayer::modern`), so connections, listings, rooms and
//! the lobby are the same as the original pages'. The running match keeps
//! its own screen; the between-rounds page is the Results screen's.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use super::*;
use crate::desktop::multiplayer::modern::{self as mp, MpPhase};
use crate::network_chat::ChatLine;
use chrome::scoped;
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

mod browser;
mod dialogs;
mod lobby;

/// A dialog over the Online screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    /// Host a game, asking its name, password and whether it is listed.
    HostGame,
    CreateRoom,
    RoomChat,
    Servers,
    /// Leave the game lobby?
    Leave,
}

/// A landscape preview being built for a Setup digest.
type PreviewJob = ([u8; 32], Receiver<Result<Arc<ui::ColorImage>, String>>);

/// Where a text field's text lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Join,
    RoomChat,
    RoomName,
    RoomPassword,
    NewGameName,
    NewGamePassword,
    Name,
    Password,
    /// The host's game name edit in the lobby.
    GameName,
    /// A field of the multiplayer state itself.
    Shared(mp::MpField),
}

/// What the Online screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct OnlineState {
    /// Join a friend's text, and when a wrong entry started shaking it.
    join: String,
    shake: Option<f64>,
    modal: Option<(Modal, f64)>,
    room_chat: String,
    room_to: Option<w2_net::PeerId>,
    room_name: String,
    room_password: String,
    /// The Host game dialog's name, password and Unlisted switch.
    new_game_name: String,
    new_game_password: String,
    new_game_unlisted: bool,
    /// The Host game or Create room dialog is waiting for the relay, and
    /// why its last attempt failed.
    hosting: bool,
    host_error: Option<String>,
    /// The listed name of the game being joined from the browser; the
    /// session protocol does not tell joiners the host's game name.
    joined: Option<String>,
    /// The refused-name prompt's draft.
    name_draft: Option<String>,
    /// No network route, and when that was last checked.
    offline: bool,
    checked: Option<f64>,
    /// First game row shown.
    scroll: usize,
    lobby_opened: Option<f64>,
    /// The joiner's library team chosen for Add my team.
    team_pick: usize,
    /// The host's password and game name edits, staged until Apply.
    password: Option<String>,
    game_name: Option<String>,
    preview: Option<([u8; 32], ui::TextureHandle)>,
    preview_job: Option<PreviewJob>,
    /// A landscape that could not be built, so it is not tried every frame.
    preview_failed: Option<[u8; 32]>,
    /// The text field that had the keyboard last frame, and this frame.
    typing_was: Option<Id>,
    typing: Option<Id>,
    /// When the browser was last drawn (to notice coming back to it).
    drawn: Option<f64>,
}

impl DesktopShell {
    pub(super) fn menu_online(&mut self, kit: &mut Kit, area: Rect) {
        let state = &mut self.menu.online;
        state.typing_was = state.typing.take();
        let screen = kit.ui.ctx().content_rect();
        match self.mp_phase() {
            MpPhase::Menu => {
                // Back from a lobby: focus starts afresh on the browser.
                if self.menu.online.lobby_opened.take().is_some() {
                    kit.nav.reset();
                    self.menu.online.joined = None;
                }
                if matches!(self.menu.online.modal, Some((Modal::Leave, _))) {
                    self.menu.online.modal = None;
                }
                self.online_browser(kit, area);
                self.online_menu_dialogs(kit, screen);
            }
            MpPhase::Lobby | MpPhase::Starting => {
                // A game hosted through the relay opened between frames.
                if self.menu.online.hosting {
                    self.online_hosted();
                }
                self.online_lobby(kit, screen)
            }
            MpPhase::Match => {}
        }
    }

    /// Open a dialog over the screen.
    fn online_open(&mut self, kit: &mut Kit, modal: Modal) {
        kit.cue(Cue::Open);
        self.menu.online.host_error = None;
        self.menu.online.modal = Some((modal, kit.anim.time));
    }

    fn online_close(&mut self, kit: &mut Kit) {
        if self.menu.online.modal.take().is_some() {
            kit.cue(Cue::Back);
        }
    }

    fn online_text(&mut self, text: Text) -> &mut String {
        if let Text::Shared(field) = text {
            return self.mp_field(field);
        }
        let state = &mut self.menu.online;
        match text {
            Text::Join => &mut state.join,
            Text::RoomChat => &mut state.room_chat,
            Text::RoomName => &mut state.room_name,
            Text::RoomPassword => &mut state.room_password,
            Text::NewGameName => &mut state.new_game_name,
            Text::NewGamePassword => &mut state.new_game_password,
            Text::GameName => state.game_name.get_or_insert_with(String::new),
            Text::Name => state.name_draft.get_or_insert_with(String::new),
            Text::Password | Text::Shared(_) => state.password.get_or_insert_with(String::new),
        }
    }

    /// A text field that reports Enter. The menu turns Enter in a field into
    /// a move down, so a field that had the keyboard last frame and sees
    /// that move with Enter held was submitted; it keeps the keyboard.
    /// Returns (submitted, changed).
    #[allow(clippy::too_many_arguments)]
    fn online_field(
        &mut self,
        kit: &mut Kit,
        id: Id,
        rect: Rect,
        text: Text,
        hint: &str,
        limit: usize,
        dark: bool,
    ) -> (bool, bool) {
        let mut value = std::mem::take(self.online_text(text));
        let response = kit.text_field(id, rect, &mut value, hint, limit, dark);
        *self.online_text(text) = value;
        let entered = self.menu.online.typing_was == Some(id)
            && kit.nav.actions.dir == Some(focus::Dir::Down)
            && kit.ui.input(|input| input.key_down(ui::Key::Enter));
        if entered {
            kit.nav.set_focus(id);
            kit.ui.ctx().memory_mut(|memory| memory.request_focus(id));
            self.menu.online.typing = Some(id);
        } else if response.has_focus() {
            self.menu.online.typing = Some(id);
        }
        (entered, response.changed())
    }

    /// Joining or hosting needs a player name; without one the player card
    /// opens to choose it.
    fn online_need_name(&mut self, kit: &mut Kit) -> bool {
        if self.mp_named() {
            return false;
        }
        kit.cue(Cue::Denied);
        kit.toast("Choose a player name", "Others see it in the lobby");
        self.menu.request(Request::Open(Dialog::PlayerCard));
        true
    }

    /// Consume Back for the screen's own dialogs and the lobby.
    fn online_take_back(&mut self, kit: &mut Kit) -> bool {
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            return true;
        }
        false
    }
}

impl DesktopShell {
    /// Whether the modern Online screen draws the current multiplayer phase:
    /// the menu, the lobby and the start barrier. The between-rounds page
    /// belongs to Results (results.rs).
    pub(super) fn menu_online_owns(&self) -> bool {
        matches!(
            self.mp_phase(),
            MpPhase::Menu | MpPhase::Lobby | MpPhase::Starting
        ) && !self.mp_between_rounds()
    }
}

/// A disabled control was activated: play Denied and say why.
fn refused(kit: &mut Kit, state: &focus::ItemState, title: &str, sub: &str) -> bool {
    let clicked = state.click_at.is_some();
    let tried = !state.enabled && state.focused && (kit.nav.actions.activate || clicked);
    if tried {
        if clicked {
            kit.cue(Cue::Denied);
        }
        kit.toast(title, sub);
    }
    tried
}

/// A bordered translucent lobby pane with its title; returns the content.
fn pane(kit: &Kit, rect: Rect, title: &str) -> Rect {
    let rem = kit.rem;
    let painter = kit.painter();
    let outline = theme::rounded_outline(rect, 0.6 * rem);
    theme::fill_outline(
        &painter,
        &outline,
        Fill::Solid(Color32::from_rgba_unmultiplied(255, 250, 240, 0x44)),
        1.0,
    );
    theme::stroke_outline(
        &painter,
        &outline,
        2.0,
        Color32::from_rgba_unmultiplied(0x98, 0x73, 0x3c, 0x99),
    );
    let inner = rect.shrink2(vec2(0.65 * rem, 0.55 * rem));
    let height = theme::text(
        &painter,
        inner.min,
        title,
        1.12 * rem,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    )
    .y;
    Rect::from_min_max(
        pos2(inner.left(), inner.top() + height + 0.3 * rem),
        inner.max,
    )
}

/// A read-only setting: caption left, value right.
fn info_row(kit: &Kit, rect: Rect, label: &str, value: &str) {
    let rem = kit.rem;
    let painter = kit.painter();
    theme::rounded(&painter, rect, 0.5 * rem, Fill::Solid(theme::ink(0.08)));
    let inner = rect.shrink2(vec2(0.6 * rem, 0.0));
    let caption = theme::text_in(
        &painter,
        inner,
        vec2(0.0, 0.5),
        label,
        0.78 * rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let room = (inner.right() - caption.right() - 0.6 * rem).max(2.0 * rem);
    let size = theme::fit_size(
        painter.ctx(),
        value,
        0.95 * rem,
        room,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    );
    theme::text_in(
        &painter,
        inner,
        vec2(1.0, 0.5),
        value,
        size,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    );
}

/// A read-only setting that opens where it is changed: `caption  value ›`.
/// Returns whether it was activated.
fn link_row(kit: &mut Kit, id: Id, rect: Rect, label: &str, value: &str, enabled: bool) -> bool {
    let state = kit.item(id, rect, focus::Kind::Button, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Button,
        &format!("{label}: {value}"),
        enabled,
    );
    info_row(kit, rect, label, &format!("{value} ›"));
    if state.focused {
        theme::stroke_outline(
            &kit.painter(),
            &theme::rounded_outline(rect, 0.5 * kit.rem),
            2.0,
            theme::CRIMSON,
        );
    }
    if state.activated {
        kit.cue(Cue::Confirm);
    }
    state.activated
}

/// A compact `caption ‹ value ›` row for the lobby's settings grid.
/// Returns −1/0/+1.
fn small_stepper(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    value: &str,
    enabled: bool,
) -> i32 {
    let rem = kit.rem;
    let mut state = kit.item(id, rect, focus::Kind::Adjust, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Slider,
        &format!("{label}: {value}"),
        enabled,
    );
    let painter = kit.painter();
    let inner = rect.shrink2(vec2(0.6 * rem, 0.0));
    let radius = 0.6 * rem;
    let value_width = theme::measure(
        painter.ctx(),
        value,
        0.95 * rem,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    )
    .x
    .max(1.6 * rem);
    let right = pos2(inner.right() - radius, inner.center().y);
    let value_rect = Rect::from_center_size(
        pos2(right.x - radius - 0.3 * rem - value_width / 2.0, right.y),
        vec2(value_width, rect.height()),
    );
    let left = pos2(value_rect.left() - 0.3 * rem - radius, right.y);
    if state.activated && state.step == 0 {
        let x = state.click_at.map(|(x, _)| rect.left() + x * rect.width());
        state.step = match x {
            Some(x) if (x - left.x).abs() <= radius + 0.3 * rem => -1,
            _ => 1,
        };
    }
    let fill = if state.focused {
        Color32::from_rgba_unmultiplied(255, 255, 255, 140)
    } else {
        theme::ink(0.08)
    };
    theme::rounded(&painter, rect, 0.5 * rem, Fill::Solid(fill));
    if state.focused {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(rect, 0.5 * rem),
            2.0,
            theme::CRIMSON,
        );
    }
    theme::text_in(
        &painter,
        Rect::from_min_max(inner.min, pos2(left.x - radius, inner.bottom())),
        vec2(0.0, 0.5),
        label,
        0.78 * rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let alpha = if !enabled {
        0.25
    } else if state.focused {
        1.0
    } else {
        0.45
    };
    for (centre, glyph) in [(left, "‹"), (right, "›")] {
        painter.circle_filled(centre, radius, theme::with_alpha(theme::CRIMSON, alpha));
        theme::text_in(
            &painter,
            Rect::from_center_size(
                centre - vec2(0.0, 0.06 * rem),
                vec2(2.0 * radius, 2.0 * radius),
            ),
            vec2(0.5, 0.5),
            glyph,
            0.95 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, alpha.max(0.6))),
        );
    }
    theme::text_in(
        &painter,
        value_rect,
        vec2(0.5, 0.5),
        value,
        0.95 * rem,
        TextStyle::DisplayPlain(if enabled {
            theme::CRIMSON_DEEP
        } else {
            theme::ink(0.4)
        }),
    );
    if state.step != 0 {
        kit.cue(Cue::Adjust);
    }
    state.step
}

/// The ink a chat line is written in.
fn chat_ink(line: &ChatLine) -> Color32 {
    use w2_net::chat::ChatColour;
    match line.colour {
        ChatColour::Normal => theme::INK,
        ChatColour::Action => Color32::from_rgb(0x1f, 0x7a, 0x2a),
        ChatColour::Anonymous => Color32::from_rgb(0x90, 0x70, 0x00),
        ChatColour::Private => Color32::from_rgb(0x1f, 0x4f, 0xb0),
        ChatColour::Whisper => Color32::from_rgb(0x60, 0x60, 0x60),
    }
}

/// A chat history, newest line at the bottom.
fn chat_log(kit: &Kit, rect: Rect, lines: &[ChatLine], empty: &str) {
    let rem = kit.rem;
    let painter = kit.painter();
    theme::rounded(
        &painter,
        rect,
        0.3 * rem,
        Fill::Solid(Color32::from_rgba_unmultiplied(255, 250, 240, 110)),
    );
    theme::stroke_outline(
        &painter,
        &theme::rounded_outline(rect, 0.3 * rem),
        1.0,
        theme::with_alpha(theme::DIVIDER, 0.4),
    );
    let inner = rect.shrink2(vec2(0.5 * rem, 0.35 * rem));
    if lines.is_empty() {
        theme::text_in(
            &painter,
            inner,
            vec2(0.5, 0.5),
            empty,
            0.8 * rem,
            TextStyle::Plain(theme::with_alpha(theme::INK_SOFT, 0.7)),
        );
        return;
    }
    let clipped = painter.with_clip_rect(inner);
    let mut y = inner.bottom();
    for line in lines.iter().rev() {
        let ink = chat_ink(line);
        let galley = clipped.layout(
            line.lobby.clone(),
            theme::body(0.8 * rem),
            ink,
            inner.width(),
        );
        y -= galley.size().y + 0.15 * rem;
        clipped.galley(pos2(inner.left(), y), galley, ink);
        if y < inner.top() {
            break;
        }
    }
}

/// A player's nation flag, if they chose one.
fn flag(kit: &Kit, rect: Rect, nation: u8) {
    if !(1..=49).contains(&nation) {
        return;
    }
    if let Some((texture, uv)) = kit.art.flag(usize::from(nation)) {
        let painter = kit.painter();
        theme::rounded(
            &painter,
            rect.expand(1.0),
            0.15 * kit.rem,
            Fill::Solid(theme::INK),
        );
        painter.image(texture, rect, uv, Color32::WHITE);
    }
}

/// A light button for use on parchment (the prototype's ghost on paper).
fn paper_button(kit: &mut Kit, id: Id, rect: Rect, label: &str, enabled: bool) -> focus::ItemState {
    let state = kit.item(id, rect, focus::Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, label, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let rem = kit.rem;
    let painter = kit.painter();
    let r = theme::scaled(rect, 1.0 + 0.04 * pop);
    let outline = theme::rounded_outline(r, 0.8 * rem);
    let alpha = if enabled { 1.0 } else { 0.45 };
    theme::fill_outline(
        &painter,
        &outline,
        Fill::Solid(Color32::from_rgba_unmultiplied(
            255,
            255,
            255,
            if state.focused { 200 } else { 100 },
        )),
        1.0,
    );
    theme::stroke_outline(
        &painter,
        &outline,
        2.0,
        if state.focused {
            theme::CRIMSON
        } else {
            theme::ink(0.35)
        },
    );
    let size = theme::fit_size(
        painter.ctx(),
        label,
        1.05 * rem,
        r.width() - rem,
        TextStyle::DisplayPlain(theme::INK),
    );
    theme::text_in(
        &painter,
        r,
        vec2(0.5, 0.5),
        label,
        size,
        TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
    );
    if state.activated {
        kit.cue(Cue::Confirm);
    }
    state
}

/// A small padlock beside a password-protected game.
fn padlock(painter: &ui::Painter, centre: Pos2, size: f32, colour: Color32) {
    let body = Rect::from_center_size(
        centre + vec2(0.0, size * 0.18),
        vec2(size * 0.8, size * 0.6),
    );
    painter.circle_stroke(
        centre - vec2(0.0, size * 0.12),
        size * 0.26,
        ui::Stroke::new((size * 0.12).max(1.5), colour),
    );
    painter.rect_filled(body, size * 0.12, colour);
}

/// `h:mm:ss`, as the original's connection clock.
fn clock(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The last part of a slash- or backslash-separated path.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Rows `first..first + shown` of `count`, moved so `focused` stays visible.
fn scroll_window(first: usize, shown: usize, count: usize, focused: Option<usize>) -> usize {
    let shown = shown.max(1);
    let mut first = first.min(count.saturating_sub(shown));
    if let Some(index) = focused {
        if index < first {
            first = index;
        } else if index >= first + shown {
            first = index + 1 - shown;
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_follows_focus() {
        assert_eq!(scroll_window(0, 4, 10, Some(5)), 2);
        assert_eq!(scroll_window(5, 4, 10, Some(3)), 3);
        assert_eq!(scroll_window(3, 4, 10, None), 3);
        // Fewer rows than fit: nothing to scroll.
        assert_eq!(scroll_window(3, 4, 2, None), 0);
        assert_eq!(scroll_window(8, 4, 10, None), 6);
    }

    #[test]
    fn clock_counts_hours_minutes_seconds() {
        assert_eq!(clock(std::time::Duration::from_secs(3725)), "1:02:05");
        assert_eq!(clock(std::time::Duration::ZERO), "0:00:00");
    }

    #[test]
    fn file_names_ignore_folders() {
        assert_eq!(file_name("Data\\Level\\Island.lev"), "Island.lev");
        assert_eq!(file_name("plain"), "plain");
    }
}
