//! The original frontend's multiplayer dialogs (frontend.exe language 2057
//! templates 402, 198, 203 and 205), laid out at their dialog-unit
//! rectangles. Modern ENet/Noray/nohub settings, Quick Join, private games
//! and join codes, readiness and leaving sit in an explicit extension row
//! below the original canvas.
//!
//! Original flow: Multiplayer → 402 (Internet or Lan, IPX or TCP) → 198 (Games
//! Available, Join A Game, In Lobby, Create a Game) → 203 for the host or 205
//! for a joined player (Players & Teams, chat, Having a Look, team list, Go).
//! Owner-drawn button artwork was chosen in code that has not been recovered;
//! those buttons use the shared classic face. IPX, which has no modern
//! transport, stays visible and disabled with its reason; the service-wide
//! chat and player list show a room's (`rooms`). The door, Settings, Apply
//! and passwords are in `room`.
use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry};
use dialog_geometry::Layout;
use w2_net::lobby::{Member, Slot};

mod between_round;
mod connection;
mod extensions;
mod games;
mod lobby;

/// 203 and 205 are 285 DU (463 px) tall, taller than the 431 px menu.
const CANVAS: ui::Vec2 = ui::vec2(636.0, 463.0);
const EXTENSION: f32 = 132.0;

pub(super) fn du(origin: ui::Pos2, units: [i32; 4]) -> ui::Rect {
    dialog_geometry::rect(origin, units)
}

/// Runtime-created tab faces stay anchored to the imported parent rectangle.
pub(super) fn tab_rect(
    layout: &Layout,
    control: u32,
    fallback: [i32; 4],
    x: i32,
    width: i32,
    height: i32,
) -> ui::Rect {
    du(layout.control(control, fallback).min, [x, 0, width, height])
}

/// This computer's address on its default route. Connecting a UDP socket
/// sends nothing; it only selects the local interface.
pub(super) fn local_address() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        })
        .map_or_else(
            |_| "Unavailable".to_owned(),
            |address| address.ip().to_string(),
        )
}

/// A static caption drawn in the original control font.
fn caption(ui: &mut ui::Ui, rect: ui::Rect, text: &str) {
    controls::label(ui, rect, text);
}

#[derive(Clone, Copy)]
pub(super) struct PlayerIcon {
    pub nation: u8,
    pub teams: Option<usize>,
    pub checked: Option<bool>,
}

/// A bordered list box filled with rows; returns the clicked row.
pub(super) fn list_box(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: &str,
    rows: &[(String, bool, bool)],
) -> Option<usize> {
    list_box_with_nations(ui, rect, salt, rows, None)
}

pub(super) fn list_box_with_nations(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: &str,
    rows: &[(String, bool, bool)],
    nations: Option<(
        &crate::desktop::frontend_ui::MenuPanel,
        &[Option<PlayerIcon>],
    )>,
) -> Option<usize> {
    interactive_list(ui, rect, salt, rows, nations, ListKind::Silent).0
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ListKind {
    Silent,
    Report,
    Tree,
}

/// Original 44976d report presses and 44b2ea/44bb10 tree presses. Keep
/// unrelated list classes silent. Keyboard/semantic activation is a portable
/// equivalent; release must not repeat a pointer-press cue.
pub(super) fn row_cue(ui: &ui::Ui, response: &ui::Response, kind: ListKind) -> Option<u32> {
    if kind == ListKind::Silent || !response.enabled() {
        return None;
    }
    let pressed = ui.input(|input| input.pointer.button_pressed(ui::PointerButton::Primary));
    let released = ui.input(|input| input.pointer.button_released(ui::PointerButton::Primary));
    if pressed && response.hovered() {
        let (now, point) = ui.input(|input| (input.time, input.pointer.interact_pos()));
        let point = point?;
        let key = ui::Id::new("multiplayer-tree-press");
        let double = ui.ctx().data_mut(|data| {
            let previous = data.get_temp::<(ui::Id, f64, ui::Pos2)>(key);
            let double = kind == ListKind::Tree
                && previous.is_some_and(|(id, time, position)| {
                    id == response.id
                        && (0.0..=0.5).contains(&(now - time))
                        && position.distance(point) <= 4.0
                });
            if double {
                data.remove::<(ui::Id, f64, ui::Pos2)>(key);
            } else {
                data.insert_temp(key, (response.id, now, point));
            }
            double
        });
        return Some(if double { 9 } else { 25 });
    }
    (response.clicked() && !released).then_some(25)
}

pub(super) fn interactive_list(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: &str,
    rows: &[(String, bool, bool)],
    nations: Option<(
        &crate::desktop::frontend_ui::MenuPanel,
        &[Option<PlayerIcon>],
    )>,
    kind: ListKind,
) -> (Option<usize>, Option<u32>) {
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    ui.ctx()
        .data_mut(|data| data.remove::<usize>(ui::Id::new(("multiplayer-hovered-row", salt))));
    let mut clicked = None;
    let mut cue = None;
    controls::at(ui, rect.shrink(2.0), salt, |ui| {
        ui::ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut responses = Vec::new();
                for (index, (text, selected, enabled)) in rows.iter().enumerate() {
                    let nation =
                        nations.and_then(|(_, values)| values.get(index).copied().flatten());
                    let cell = nations.and_then(|(panel, _)| {
                        use crate::frontend_menu::image_lists::{List, player_index};
                        if kind == ListKind::Report {
                            panel.original_image_cell(List::Small, if *selected { 9 } else { 17 })
                        } else if kind == ListKind::Tree {
                            //44b67d/44b77f: player with teams11;44b533: team5.
                            panel.original_image_cell(
                                List::Small,
                                match nation {
                                    Some(icon) if icon.teams == Some(0) => 3,
                                    Some(_) => 11,
                                    None => 5,
                                },
                            )
                        } else {
                            let icon = nation?;
                            panel.original_image_cell(
                                List::Large,
                                player_index(
                                    icon.nation,
                                    icon.teams,
                                    icon.checked.unwrap_or(*selected),
                                )?,
                            )
                        }
                    });
                    let response = if let Some((texture, uv, size)) = cell {
                        ui.horizontal(|ui| {
                            let (_, icon) = ui.allocate_space(size);
                            ui.painter()
                                .image(texture.id(), icon, uv, ui::Color32::WHITE);
                            let label = controls::list_row(ui, text, *selected, *enabled);
                            let icon_response = ui.interact(
                                icon,
                                label.id,
                                if *enabled {
                                    ui::Sense::click()
                                } else {
                                    ui::Sense::hover()
                                },
                            );
                            label.union(icon_response)
                        })
                        .inner
                    } else {
                        controls::list_row(ui, text, *selected, *enabled)
                    };
                    if let Some(nation) = nation {
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_description(format!("Nation {}", nation.nation));
                        });
                    }
                    if response.hovered() {
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(ui::Id::new(("multiplayer-hovered-row", salt)), index)
                        });
                    }
                    cue = cue.or_else(|| row_cue(ui, &response, kind));
                    if response.clicked() {
                        clicked = Some(index);
                    }
                    responses.push(response);
                }
                if let Some(index) = controls::list_navigation(ui, &responses) {
                    clicked = Some(index);
                    if kind != ListKind::Silent {
                        cue = Some(25);
                    }
                }
            });
    });
    (clicked, cue)
}

/// A listed game: its accessible label (the full text), the name and
/// player-count columns, and 0x449dd6's light: 1 an open game, 2 a
/// password-protected one, 0 one that cannot be joined.
#[derive(Debug)]
pub(super) struct GameRow {
    pub(super) label: String,
    pub(super) name: String,
    pub(super) players: Option<u8>,
    pub(super) light: u8,
    pub(super) selected: bool,
    pub(super) enabled: bool,
}

impl GameRow {
    /// A placeholder line, such as "No games", that cannot be chosen.
    pub(super) fn notice(text: &str) -> Self {
        Self {
            label: text.to_owned(),
            name: text.to_owned(),
            players: None,
            light: 0,
            selected: false,
            enabled: false,
        }
    }

    pub(super) fn light(open: bool, protected: bool) -> u8 {
        match (open, protected) {
            (false, _) => 0,
            (true, true) => 2,
            (true, false) => 1,
        }
    }

    /// 0x449dd6: light 1 shows strip icon 9, light 2 icon 10, else 17.
    fn icon(&self) -> usize {
        match self.light {
            1 => 9,
            2 => 10,
            _ => 17,
        }
    }

    /// 0x488896 sorts by the light first: open, protected, then the rest.
    fn rank(&self) -> u8 {
        match self.light {
            1 => 0,
            2 => 1,
            _ => 2,
        }
    }
}

/// The games list's sort column (0x488864 re-sorts on a header click).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum GameSort {
    #[default]
    Name,
    Players,
}

/// 0x4499b4/0x4886c6: two columns, the game two thirds and its player count
/// one third, sorted by light and then the chosen header's column. Returns
/// the chosen row's index in `rows`.
pub(super) fn games_list(
    ui: &mut ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    rect: ui::Rect,
    salt: &str,
    rows: &[GameRow],
    sort: &mut GameSort,
) -> Option<usize> {
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    let inner = rect.shrink(2.0);
    let split = inner.left() + inner.width() * 2.0 / 3.0;
    let header = 13.0;
    for (column, title, bounds) in [
        (
            GameSort::Name,
            "Game",
            ui::Rect::from_min_max(inner.min, ui::pos2(split, inner.top() + header)),
        ),
        (
            GameSort::Players,
            "Players",
            ui::Rect::from_min_max(
                ui::pos2(split, inner.top()),
                ui::pos2(inner.right(), inner.top() + header),
            ),
        ),
    ] {
        if controls::button(ui, bounds, (salt, title), title, true, false).clicked() {
            *sort = column;
        }
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        let (a_row, b_row) = (&rows[a], &rows[b]);
        a_row
            .rank()
            .cmp(&b_row.rank())
            .then_with(|| match sort {
                GameSort::Name => a_row.name.to_lowercase().cmp(&b_row.name.to_lowercase()),
                GameSort::Players => b_row.players.cmp(&a_row.players),
            })
            .then(a.cmp(&b))
    });
    let body = ui::Rect::from_min_max(ui::pos2(inner.left(), inner.top() + header), inner.max);
    let mut clicked = None;
    controls::at(ui, body, salt, |ui| {
        ui::ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut responses = Vec::new();
                for &index in &order {
                    let cell = panel.original_image_cell(
                        crate::frontend_menu::image_lists::List::Small,
                        rows[index].icon(),
                    );
                    let response = game_row(ui, cell, &rows[index], split);
                    if response.clicked() {
                        clicked = Some(index);
                    }
                    responses.push(response);
                }
                if let Some(at) = controls::list_navigation(ui, &responses) {
                    clicked = Some(order[at]);
                }
            });
    });
    clicked
}

fn game_row(
    ui: &mut ui::Ui,
    cell: Option<(&ui::TextureHandle, ui::Rect, ui::Vec2)>,
    row: &GameRow,
    split: f32,
) -> ui::Response {
    let row_height = if row.players.is_some() {
        cell.map_or(13.0, |(_, _, size)| size.y)
    } else {
        13.0
    };
    let (id, rect) = ui.allocate_space(ui::vec2(ui.available_width(), row_height));
    let response = ui
        .add_enabled_ui(row.enabled, |ui| ui.interact(rect, id, ui::Sense::click()))
        .inner;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let selection = controls::classic_selection(ui);
    if row.selected {
        painter.rect_filled(rect, 0.0, selection.bg_fill);
    }
    let ink = if row.selected {
        selection.stroke.color
    } else if response.enabled() {
        ui::Color32::BLACK
    } else {
        ui::Color32::from_rgb(166, 166, 166)
    };
    let mut text_left = rect.left() + 2.0;
    if let Some((texture, uv, size)) = cell.filter(|_| row.players.is_some()) {
        painter.image(
            texture.id(),
            ui::Rect::from_min_size(ui::pos2(text_left, rect.top()), size),
            uv,
            ui::Color32::WHITE,
        );
        text_left += size.x + 2.0;
    }
    let font = controls::font_roles::current(ui);
    painter.text(
        ui::pos2(text_left, rect.center().y),
        ui::Align2::LEFT_CENTER,
        &row.name,
        font.clone(),
        ink,
    );
    if let Some(players) = row.players {
        painter.text(
            ui::pos2(split + 2.0, rect.center().y),
            ui::Align2::LEFT_CENTER,
            players.to_string(),
            font,
            ink,
        );
    }
    response.widget_info(|| controls::selected_info(&row.label, &response, row.selected));
    controls::selection_semantics(ui, &response, row.selected, false);
    controls::selection_focus(ui, &response, row.selected);
    response
        .on_hover_text(&row.label)
        .on_disabled_hover_text(&row.label)
}

/// Lobby chat lines, already formatted by the chat box (`Name: text`,
/// `Name waves`, `[anonymous]`, `*Whisper*`, feedback), in the original
/// colour roles darkened for the white list background.
pub(super) fn chat_box(ui: &mut ui::Ui, rect: ui::Rect, lines: &[crate::network_chat::ChatLine]) {
    use w2_net::chat::ChatColour;
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    controls::at(ui, rect.shrink(2.0), "multiplayer-chat", |ui| {
        ui::ScrollArea::vertical()
            .id_salt("multiplayer-chat")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in lines {
                    let ink = match line.colour {
                        ChatColour::Normal => ui::Color32::BLACK,
                        ChatColour::Action => ui::Color32::from_rgb(0, 128, 0),
                        ChatColour::Anonymous => ui::Color32::from_rgb(144, 112, 0),
                        ChatColour::Private => ui::Color32::from_rgb(0, 0, 192),
                        ChatColour::Whisper => ui::Color32::from_rgb(96, 96, 96),
                    };
                    // The lobby's own line style (0x4510db), not the match's.
                    ui.label(ui::RichText::new(line.lobby.clone()).color(ink));
                }
            });
    });
}

/// An owner-drawn original button (faces: normal, hot, disabled) when its
/// art is installed, else the shared classic face.
fn art_button(
    ui: &mut ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    rect: ui::Rect,
    id: &str,
    text: &str,
    enabled: bool,
    faces: [u16; 3],
) -> ui::Response {
    if panel.original_texture(faces[0]).is_some() {
        controls::bitmap_button(ui, panel, rect, faces, text, enabled, false)
    } else {
        controls::button(ui, rect, id, text, enabled, false)
    }
}

/// The original lists' hover help (0x449857, 0x44a624, 0x48868d and
/// their siblings): after the common-controls delay, the hint beside the
/// pointer. Its text is also given to assistive technology by the caller.
pub(super) fn list_hint(ui: &ui::Ui, rect: ui::Rect, salt: &str, text: &str) {
    let key = ui::Id::new(("multiplayer-hint", salt));
    let response = ui.interact(rect, key, ui::Sense::hover());
    controls::footer_hint(ui, &response, Some(text));
    let now = ui.input(|input| input.time);
    let pointed = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| rect.contains(pointer));
    if !pointed {
        ui.ctx().data_mut(|data| data.remove::<f64>(key));
        return;
    }
    let since = ui.ctx().data_mut(|data| {
        let since = data.get_temp::<f64>(key).unwrap_or(now);
        data.insert_temp(key, since);
        since
    });
    if now - since < 0.5 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(0.5));
        return;
    }
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let painter = ui
        .ctx()
        .layer_painter(ui::LayerId::new(ui::Order::Tooltip, key));
    let galley = painter.layout_no_wrap(
        text.trim().to_owned(),
        controls::font_roles::current(ui),
        ui::Color32::BLACK,
    );
    let area = ui::Rect::from_min_size(
        pointer + ui::vec2(0.0, 20.0),
        galley.size() + ui::vec2(8.0, 4.0),
    );
    painter.rect_filled(area, 0.0, ui::Color32::from_rgb(255, 255, 225));
    painter.rect_stroke(
        area,
        0.0,
        ui::Stroke::new(1.0, ui::Color32::BLACK),
        ui::StrokeKind::Inside,
    );
    painter.galley(area.min + ui::vec2(4.0, 2.0), galley, ui::Color32::BLACK);
}

/// Actual last painted row under the pointer, including its image cell. The
/// caller draws the hint before this frame's rows, so this uses the prior frame.
pub(super) fn hovered_row(ui: &ui::Ui, salt: &str) -> Option<usize> {
    ui.ctx()
        .data(|data| data.get_temp::<usize>(ui::Id::new(("multiplayer-hovered-row", salt))))
}

/// A Nation's number as the selector shows it; 0 is no Nation.
pub(super) fn nation_text(nation: u8) -> String {
    if nation == 0 {
        "—".to_owned()
    } else {
        nation.to_string()
    }
}

/// 41fda0 appends394's30 cells then395's22 cells. 40ee24 draws
/// itemData's44x36 cell; 40efce admits only Nation1..49. The final two
/// pixels in395 are strip padding, not part of its last cell.
fn large_nation_flag(
    ui: &ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    nation: u8,
    area: ui::Rect,
) -> bool {
    if !(1..=49).contains(&nation) {
        return false;
    }
    let Some((texture, uv, _)) = panel.original_image_cell(
        crate::frontend_menu::image_lists::List::Nations,
        usize::from(nation),
    ) else {
        return false;
    };
    let rect = ui::Rect::from_center_size(area.center(), ui::vec2(44.0, 36.0));
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .image(texture.id(), rect, uv, ui::Color32::WHITE);
    true
}

fn nation_selector(
    ui: &mut ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    nation: &mut u8,
    rect: ui::Rect,
) {
    controls::at(ui, rect, "multiplayer-nation", |ui| {
        //40efce sets both the selected face and list rows to40 pixels.
        ui.style_mut().spacing.interact_size.y = 40.0;
        let pictured = (1..=49).contains(nation)
            && panel
                .original_image_cell(
                    crate::frontend_menu::image_lists::List::Nations,
                    usize::from(*nation),
                )
                .is_some();
        let selected = ui::RichText::new(nation_text(*nation)).color(if pictured {
            ui::Color32::TRANSPARENT
        } else {
            ui::Color32::BLACK
        });
        let combo = ui::ComboBox::from_id_salt("multiplayer-nation")
            .width(rect.width())
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for choice in 1..=49 {
                    let pictured = panel
                        .original_image_cell(
                            crate::frontend_menu::image_lists::List::Nations,
                            usize::from(choice),
                        )
                        .is_some();
                    let response = ui.selectable_value(
                        nation,
                        choice,
                        ui::RichText::new(format!("Nation {choice}")).color(if pictured {
                            ui::Color32::TRANSPARENT
                        } else {
                            ui::Color32::BLACK
                        }),
                    );
                    large_nation_flag(ui, panel, choice, response.rect);
                    controls::focus(ui, &response);
                }
            });
        let face = ui::Rect::from_min_max(
            combo.response.rect.min + ui::vec2(2.0, 0.0),
            ui::pos2(
                combo.response.rect.right() - 16.0,
                combo.response.rect.bottom(),
            ),
        );
        large_nation_flag(ui, panel, *nation, face);
        ui.ctx()
            .accesskit_node_builder(combo.response.id, |node| node.set_label("Nation"));
        controls::resource_hint(ui, &combo.response, panel.original_string(386));
        controls::focus(ui, &combo.response);
        combo
            .response
            .on_hover_text(format!("Nation {}", nation_text(*nation)));
    });
}

/// A single-line edit at its template rectangle, labelled for assistive
/// technology by `name`.
fn edit(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: &str,
    name: &str,
    text: &mut String,
    enabled: bool,
) -> ui::Response {
    limited_edit(ui, rect, salt, name, text, enabled, 200)
}

/// `edit` with the original control's character limit.
pub(super) fn limited_edit(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: &str,
    name: &str,
    text: &mut String,
    enabled: bool,
    limit: usize,
) -> ui::Response {
    let ink = ui.visuals().override_text_color;
    controls::at(ui, rect, salt, |ui| {
        //The custom coloured-edit caller supplies ink before the fixed-font
        //child scope; preserve it across classic_style's ordinary black reset.
        if let Some(ink) = ink {
            ui.visuals_mut().override_text_color = Some(ink);
        }
        let response = ui.add_enabled(
            enabled,
            ui::TextEdit::singleline(text)
                .char_limit(limit)
                .desired_width(rect.width()),
        );
        let label = response.id;
        ui.ctx()
            .accesskit_node_builder(label, |node| node.set_label(name.to_owned()));
        response
    })
}

/// What a lobby page shows, captured before drawing.
struct LobbyView {
    host: bool,
    local: PeerId,
    members: Vec<Member>,
    slots: Vec<Slot>,
    names: Vec<String>,
    chat: Vec<crate::network_chat::ChatLine>,
    chat_revision: u64,
    ready: bool,
    blocker: Option<String>,
    setup: Option<NetworkSetup>,
    starting: bool,
}

#[derive(Default)]
struct LobbyInput {
    claim: Option<usize>,
    release: Option<usize>,
    ready: Option<bool>,
    say: bool,
    start: bool,
    leave: bool,
    dismiss: Option<PeerId>,
}

impl LobbyView {
    fn member_name(&self, peer: PeerId) -> String {
        self.members
            .iter()
            .find(|member| member.peer == peer)
            .map_or_else(
                || format!("Player {}", peer.0),
                |member| member.name.clone(),
            )
    }
    fn team_name(&self, slot: usize) -> String {
        self.names
            .get(slot)
            .cloned()
            .unwrap_or_else(|| format!("Team {}", slot + 1))
    }
    fn plays(&self, peer: PeerId) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.owner == SlotOwner::Peer(peer))
    }
}

impl DesktopShell {
    /// Protocol-choice click from the user's RT_WAVE 322. The imported bytes
    /// already passed bounded decoding off the UI thread; Effects gain/mute applies.
    pub(super) fn multiplayer_protocol_click(&mut self) {
        let Some(bytes) = self.menu_panel.original_sample(322) else {
            return;
        };
        let result = w2_platform::audio::AudioInput::new(
            std::io::Cursor::new(bytes.clone()),
            bytes.len() as u64,
            w2_platform::audio::AudioFormat::Wav,
        )
        .and_then(|input| self.audio.replace(AudioChannel::Effects, input));
        self.audio_message = match result {
            Ok(()) => "Playing multiplayer protocol click.".to_owned(),
            Err(error) => format!("Multiplayer protocol click unavailable: {error}"),
        };
    }
    /// The pages inside the shared original menu frame (its Back and Exit).
    pub(in crate::desktop) fn multiplayer(&mut self, ui: &mut ui::Ui) {
        ui.heading("Multiplayer");
        let (space, _) =
            ui.allocate_exact_size(CANVAS + ui::vec2(0.0, EXTENSION), ui::Sense::hover());
        self.multiplayer_pages(ui, space.min);
    }

    fn multiplayer_pages(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        controls::at(
            ui,
            ui::Rect::from_min_size(origin, CANVAS),
            "original-multiplayer",
            |ui| {
                if matches!(self.multiplayer.phase, Phase::Menu) {
                    match self.multiplayer.page {
                        MenuPage::Connection => self.connection_page(ui, origin),
                        MenuPage::Internet | MenuPage::Lan => self.games_page(ui, origin),
                    }
                } else if self.multiplayer.between_round.is_some() {
                    self.between_round_page(ui, origin);
                } else {
                    self.lobby_page(ui, origin);
                }
                self.password_dialog(ui, origin);
            },
        );
        controls::at(
            ui,
            ui::Rect::from_min_size(
                origin + ui::vec2(0.0, CANVAS.y),
                ui::vec2(CANVAS.x, EXTENSION),
            ),
            "multiplayer-extensions",
            |ui| self.multiplayer_extensions(ui),
        );
        self.connection_dialogs(ui.ctx());
        self.servers_dialog(ui.ctx());
    }
}
