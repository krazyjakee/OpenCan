//! The multiplayer screen's frame on the parchment frontend canvas, as Setup
//! and Settings draw theirs: the property-page tabs, the red Back arrow, the
//! stone panel and the speech-bubble footer for messages and hover help.

use super::*;
use crate::desktop::frontend_ui::MENU_SIZE;

/// Parchment fill for installations without the imported frontend art.
const PARCHMENT: ui::Color32 = ui::Color32::from_rgb(244, 232, 176);

/// The tabs before joining or hosting: page, caption, x and width.
const MENU_TABS: [(MenuPage, &str, f32, f32); 4] = [
    (MenuPage::Internet, "Internet", 4.0, 86.0),
    (MenuPage::Rooms, "Rooms", 93.0, 86.0),
    (MenuPage::Lan, "Local network", 182.0, 104.0),
    (MenuPage::Options, "Options", 289.0, 86.0),
];

/// A rectangle on the 636x431 canvas.
pub(super) use crate::desktop::frontend_ui::controls::rect as at;

const HINTS_ALLOWED: &str = "multiplayer-hints-allowed";

/// Hover or focus help for a multiplayer action, in the speech bubble. A
/// new message holds it back (see `hints_allowed`).
pub(super) fn action_hint(ui: &ui::Ui, response: &ui::Response, text: &str) {
    let (pointer, focus) = ui
        .ctx()
        .data(|data| data.get_temp::<(bool, bool)>(ui::Id::new(HINTS_ALLOWED)))
        .unwrap_or((true, true));
    if (pointer && response.hovered()) || (focus && response.has_focus()) {
        controls::footer_hint(ui, response, Some(text));
    }
}

/// A titled group box in Setup's bold heading role.
pub(super) fn heading_group(ui: &mut ui::Ui, rect: ui::Rect, title: &str) {
    controls::group_with_font(
        ui,
        rect,
        title,
        controls::font_roles::setup_heading_font_id(),
    );
}

impl DesktopShell {
    /// Every multiplayer phase draws here; the match itself owns its view.
    pub(in crate::desktop) fn original_multiplayer(&mut self, ui: &mut ui::Ui) {
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (space, _) =
                            ui.allocate_exact_size(viewport.max(MENU_SIZE), ui::Sense::hover());
                        let origin = ui::pos2(
                            (space.center().x - MENU_SIZE.x / 2.0).floor(),
                            (space.center().y - MENU_SIZE.y / 2.0).floor(),
                        );
                        let area = ui::Rect::from_min_size(origin, MENU_SIZE);
                        if self.menu_panel.original_texture(248).is_none() {
                            ui.painter().rect_filled(area, 0.0, PARCHMENT);
                        }
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        controls::at(ui, area, "original-multiplayer", |ui| {
                            self.multiplayer_screen(ui, origin);
                        });
                    });
            });
        self.connection_dialogs(ui.ctx());
    }

    /// A new message stays in the bubble until the pointer moves (for hover
    /// help) or the keyboard focus moves (for focus help), so the result of
    /// a click is not hidden behind the hint of the button just pressed.
    fn hints_allowed(&self, ui: &ui::Ui) -> (bool, bool) {
        type Anchor = (String, Option<ui::Pos2>, Option<ui::Id>);
        let message = &self.multiplayer.message;
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let focus = ui.ctx().memory(|memory| memory.focused());
        let key = ui::Id::new("multiplayer-message-anchor");
        // An activation may repeat the last message; it still holds hints.
        let activated = ui.input(|input| {
            input.pointer.any_click()
                || input.key_pressed(ui::Key::Enter)
                || input.key_pressed(ui::Key::Space)
        });
        ui.ctx()
            .data_mut(|data| match data.get_temp::<Anchor>(key) {
                Some((shown, at, focused)) if &shown == message && !activated => (
                    match (at, pointer) {
                        (Some(at), Some(pointer)) => at.distance(pointer) > 4.0,
                        (at, pointer) => at.is_some() != pointer.is_some(),
                    },
                    focused != focus,
                ),
                _ => {
                    data.insert_temp(key, (message.clone(), pointer, focus));
                    let idle = message.is_empty() && !activated;
                    (idle, idle)
                }
            })
    }

    fn multiplayer_screen(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let allowed = self.hints_allowed(ui);
        ui.ctx()
            .data_mut(|data| data.insert_temp(ui::Id::new(HINTS_ALLOWED), allowed));
        Layout::new(&self.menu_panel, 198, origin).apply_font(ui);
        self.menu_panel
            .image(ui.painter(), 227, origin + ui::vec2(0.0, -23.0));
        self.menu_panel
            .image(ui.painter(), 248, origin + ui::vec2(3.0, 5.0));
        let menu = matches!(self.multiplayer.phase, Phase::Menu);
        if menu {
            self.multiplayer_menu_tabs(ui, origin);
            if self.multiplayer.reconnect_target.is_some() {
                let reconnect = controls::button(
                    ui,
                    at(origin, 464.0, 2.0, 84.0, 22.0),
                    "multiplayer-reconnect",
                    "Reconnect",
                    self.multiplayer.discovery.is_none(),
                    false,
                );
                action_hint(
                    ui,
                    &reconnect,
                    "Reconnect to the interrupted game without re-entering its address.",
                );
                if reconnect.clicked()
                    && let Err(error) = self.reconnect_last_game()
                {
                    self.multiplayer.message = error;
                }
            }
        } else {
            let title = if self.multiplayer.between_round.is_some() {
                "Between rounds"
            } else if self.hosting().is_some() {
                "Your game"
            } else {
                "Game lobby"
            };
            controls::selection_button(
                ui,
                at(origin, 4.0, controls::TAB_Y, 120.0, controls::TAB_HEIGHT),
                "multiplayer-lobby-tab",
                title,
                true,
                true,
            );
        }
        let back = art_button(
            ui,
            &self.menu_panel,
            at(origin, 554.0, 0.0, 80.0, 25.0),
            "multiplayer-back",
            if menu { "Back" } else { "Leave game" },
            true,
            [451, 452, 451],
        );
        action_hint(
            ui,
            &back,
            if menu {
                "Return to the main menu."
            } else {
                "Leave this game and return to the multiplayer menu."
            },
        );
        let summary = match &self.multiplayer.phase {
            Phase::Menu => {
                match self.multiplayer.page {
                    MenuPage::Internet => self.internet_tab(ui, origin),
                    MenuPage::Rooms => self.rooms_tab(ui, origin),
                    MenuPage::Lan => self.lan_tab(ui, origin),
                    MenuPage::Options => self.options_tab(ui, origin),
                }
                None
            }
            // The running match owns its own view.
            Phase::Match { .. } if self.multiplayer.between_round.is_none() => None,
            _ if self.multiplayer.between_round.is_some() => {
                self.between_round_page(ui, origin + ui::vec2(0.0, 26.0))
            }
            _ => self.lobby_page(ui, origin),
        };
        let note = summary.and_then(|summary| self.lobby_actions(ui, origin, summary));
        self.password_dialog(ui, origin);
        let message = match note {
            Some(note) if self.multiplayer.message.is_empty() => note,
            Some(note) => format!("{}\n{note}", self.multiplayer.message),
            None if menu && self.multiplayer.message.is_empty() => self.menu_tab_help(),
            None => self.multiplayer.message.clone(),
        };
        controls::at(
            ui,
            at(origin, 119.0, 380.0, 490.0, 40.0),
            "multiplayer-status",
            |ui| controls::hint_status(ui, &message),
        );
        if back.clicked() {
            if menu {
                self.request_back();
            } else {
                self.apply_lobby_input(LobbyInput {
                    leave: true,
                    ..LobbyInput::default()
                });
            }
        }
    }

    fn multiplayer_menu_tabs(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let mut tabs = Vec::new();
        let mut chosen = None;
        for (page, caption, x, width) in MENU_TABS {
            let response = controls::selection_button(
                ui,
                at(origin, x, controls::TAB_Y, width, controls::TAB_HEIGHT),
                ("multiplayer-tab", caption),
                caption,
                true,
                self.multiplayer.page == page,
            );
            if controls::button_press(ui, &response) {
                self.request_frontend_control_waveform(24);
            }
            if response.clicked() {
                chosen = Some(page);
            }
            tabs.push(response);
        }
        if let Some(index) = controls::tab_navigation(ui, &tabs) {
            chosen = Some(MENU_TABS[index].0);
            self.request_frontend_waveform(24);
        }
        let selected = MENU_TABS
            .iter()
            .position(|tab| tab.0 == self.multiplayer.page)
            .unwrap_or(0);
        controls::tab_semantics(ui, "Multiplayer pages", &tabs, selected);
        if let Some(page) = chosen
            && page != self.multiplayer.page
        {
            self.open_multiplayer_tab(page);
        }
        // The Internet tabs list games as soon as they are shown.
        if matches!(self.multiplayer.page, MenuPage::Internet | MenuPage::Rooms)
            && !self.multiplayer.listed
            && self.multiplayer.discovery.is_none()
            && !self.in_room()
        {
            self.multiplayer.listed = true;
            self.find_games();
        }
    }

    fn open_multiplayer_tab(&mut self, page: MenuPage) {
        self.multiplayer.page = page;
        self.multiplayer.message.clear();
        self.multiplayer.selected_listing = None;
        let connection = match page {
            MenuPage::Internet | MenuPage::Rooms => settings::Connection::Internet,
            MenuPage::Lan => settings::Connection::Lan,
            MenuPage::Options => return,
        };
        if matches!(page, MenuPage::Internet | MenuPage::Rooms) {
            self.multiplayer.listed = false;
        }
        if self.multiplayer.connection != connection {
            self.multiplayer.connection = connection;
            self.save_multiplayer_settings();
        }
    }
}
