//! Ordinary classic overlays. They borrow the same menu and never manufacture
//! stock, targets, charge releases, pause commands or a chat transport.
use super::*;
use crate::desktop::{DesktopShell, hotseat::HotseatHud};
use w2_app::SessionId;

mod chat_panel;

#[derive(Default)]
pub(in crate::desktop) struct ClassicUi {
    owner: Option<SessionId>,
    pub(in crate::desktop) weapons: bool,
    pub(in crate::desktop) chat: bool,
    opening: bool,
    pub(super) world_keys: bool,
    chat_draft: String,
    /// Bumped by an F-key prefill so the draft reopens with its caret at
    /// the end of `/msg Name `.
    chat_prefills: u32,
    /// This frame's chat-editor inputs, in arrival order, for the original
    /// KeyClick/KeyErase choice (443ea0).
    chat_keys: Vec<crate::network_chat::ChatEditKey>,
    /// Whether the draft owned focus last frame; keys elsewhere are silent.
    chat_focused: bool,
    /// The original top panel's words and the last committed tick
    /// they were stepped to.
    panel: chat_panel::PanelMotion,
    panel_tick: Option<u64>,
}

impl DesktopShell {
    pub(in crate::desktop) fn classic_overlay_pad(&mut self, event: GamepadEvent) -> bool {
        if !(self.game_input.classic_ui.weapons || self.game_input.classic_ui.chat) {
            return false;
        }
        let GamepadEvent::Button {
            id,
            button,
            pressed,
        } = event
        else {
            if matches!(event, GamepadEvent::Axis { .. }) {
                self.game_input.classic_ui.world_keys = false;
            }
            return false;
        };
        let owner = self
            .controller_router
            .active_pad()
            .or(self.game_input.active_pad);
        if owner.is_some_and(|owner| owner != id) {
            return false;
        }
        let shortcut = self.game_input.applied.shortcut(Binding::Pad(button));
        let closes = button == GameButton::Select
            || (self.game_input.classic_ui.weapons && shortcut == Some(Shortcut::WeaponMenu))
            || (self.game_input.classic_ui.chat && shortcut == Some(Shortcut::Chat));
        if closes && pressed {
            self.game_input.classic_ui.weapons = false;
            self.game_input.classic_ui.chat = false;
            self.game_input.classic_ui.chat_keys.clear();
            self.cancel_game_controls();
        } else if pressed {
            self.game_input.classic_ui.world_keys = false;
        }
        closes
    }

    pub(in crate::desktop) fn classic_shortcut(
        &mut self,
        ctx: &ui::Context,
        shortcut: Shortcut,
    ) -> bool {
        match shortcut {
            //4403e0 builds the chat panel only for a network match; offline the
            //original chat key does nothing.
            Shortcut::Chat if !self.classic_chat_available() => false,
            Shortcut::WeaponMenu | Shortcut::Chat => {
                //Cancel reaches the same owner before another queued key can
                //be interpreted as Fire. The overlay does not pause ticks.
                self.cancel_game_controls();
                if shortcut == Shortcut::WeaponMenu {
                    self.game_input.classic_ui.weapons = !self.game_input.classic_ui.weapons;
                    self.game_input.classic_ui.chat = false;
                } else {
                    self.game_input.classic_ui.chat = !self.game_input.classic_ui.chat;
                    self.game_input.classic_ui.weapons = false;
                    self.game_input.classic_ui.panel.chat_key();
                }
                self.game_input.classic_ui.opening = true;
                self.game_input.classic_ui.world_keys = true;
                self.game_input.classic_ui.chat_keys.clear();
                true
            }
            Shortcut::CycleNames => {
                let key = ui::Id::new("classic129-label-detail");
                ctx.data_mut(|data| {
                    let old = data.get_temp::<u8>(key).unwrap_or(0);
                    data.insert_temp(key, (old + 1) % 3);
                });
                false
            }
            Shortcut::CenterWorm | Shortcut::CycleDetail => {
                self.game_input.message = self
                    .classic_hotseat_view(shortcut)
                    .err()
                    .unwrap_or_default();
                false
            }
            _ => false,
        }
    }

    pub(in crate::desktop) fn classic_overlay_input(
        &mut self,
        ctx: &ui::Context,
        input: &mut ui::RawInput,
    ) {
        let owner = self.shell.app().session().map(|session| session.id());
        if self.game_input.classic_ui.owner != owner {
            self.game_input.classic_ui = ClassicUi {
                owner,
                ..ClassicUi::default()
            };
        }
        if !(self.game_input.classic_ui.weapons || self.game_input.classic_ui.chat) {
            return;
        }
        //Once an overlay owns focus, its close gesture is consumed before the
        //match menu/editor can observe it. Releases still retire held history.
        let mut close = false;
        let chat_keys = self.game_input.classic_ui.chat && self.classic_chat_available();
        if chat_keys && self.game_input.classic_ui.chat_focused {
            use crate::network_chat::ChatEditKey;
            for event in &input.events {
                let key = match event {
                    ui::Event::Text(_)
                    | ui::Event::Paste(_)
                    | ui::Event::Ime(ui::ImeEvent::Commit(_)) => Some(ChatEditKey::Typed),
                    ui::Event::Key {
                        key, pressed: true, ..
                    } => match key {
                        ui::Key::Backspace => Some(ChatEditKey::Backspace),
                        ui::Key::Enter => Some(ChatEditKey::Return),
                        ui::Key::ArrowLeft => Some(ChatEditKey::Left),
                        ui::Key::ArrowRight => Some(ChatEditKey::Right),
                        ui::Key::Delete => Some(ChatEditKey::Delete),
                        ui::Key::Home => Some(ChatEditKey::Home),
                        ui::Key::End => Some(ChatEditKey::End),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(key) = key
                    && self.game_input.classic_ui.chat_keys.len() < 64
                {
                    self.game_input.classic_ui.chat_keys.push(key);
                }
            }
        }
        input.events.retain(|event| {
            //Composing in a network match: F-keys are the original machine
            //shortcuts (prefill `/msg Name `; with Ctrl, toggle exclusion).
            if chat_keys
                && let ui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } = event
                && let Some(n) = function_key(*key)
            {
                if *pressed
                    && let Some(text) = self.classic_chat_shortcut(n, modifiers.ctrl)
                    && !modifiers.ctrl
                {
                    self.game_input.classic_ui.chat_draft =
                        crate::network_chat::admit_chat_draft(&text);
                    self.game_input.classic_ui.chat_prefills += 1;
                    self.game_input.classic_ui.opening = true;
                    self.game_input
                        .classic_ui
                        .chat_keys
                        .push(crate::network_chat::ChatEditKey::Prefill);
                }
                return false;
            }
            if matches!(
                event,
                ui::Event::Key {
                    key: ui::Key::Tab,
                    pressed: true,
                    ..
                } | ui::Event::AccessKitActionRequest(_)
            ) {
                self.game_input.classic_ui.world_keys = false;
            }
            let binding = match event {
                ui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !modifiers.any() => {
                    if *key == ui::Key::Escape {
                        close = true;
                        return false;
                    }
                    Some(Binding::Key(*key))
                }
                ui::Event::PointerButton {
                    button,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.any() => Some(Binding::Mouse(*button)),
                _ => None,
            };
            let matching = binding
                .and_then(|binding| self.game_input.applied.shortcut(binding))
                .is_some_and(|shortcut| {
                    (shortcut == Shortcut::WeaponMenu && self.game_input.classic_ui.weapons)
                        || (shortcut == Shortcut::Chat && self.game_input.classic_ui.chat)
                });
            close |= matching;
            !matching
        });
        if close {
            self.game_input.classic_ui.weapons = false;
            self.game_input.classic_ui.chat = false;
            //Closing (4441ae) is silent and drops this frame's editor keys.
            self.game_input.classic_ui.chat_keys.clear();
            self.game_input.classic_ui.chat_focused = false;
            self.cancel_game_controls();
            if let Some(id) = self.game_input.focus {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
        }
    }

    pub(in crate::desktop) fn classic_overlays_ui(&mut self, ui: &mut ui::Ui, hud: &HotseatHud) {
        self.classic_hotseat_overlay(
            self.game_input.classic_ui.weapons || self.game_input.classic_ui.chat,
        );
        //The network F-key panel shows its tick diagnostics only while the
        //chat composer, where F-keys address its rows, is open.
        let chat = self.game_input.classic_ui.chat;
        ui.ctx()
            .data_mut(|data| data.insert_temp(ui::Id::new("classic129-chat-open"), chat));
        self.classic_palette_changed(self.game_input.classic_ui.weapons);
        let fraction =
            self.classic_palette_fraction()
                .unwrap_or(if self.game_input.classic_ui.weapons {
                    0x10000
                } else {
                    0
                });
        if self.game_input.classic_ui.weapons || fraction != 0 {
            let interactive = self.game_input.classic_ui.weapons;
            let mut open = interactive;
            let viewport = ui.ctx().content_rect();
            let panel = crate::desktop::match_ui::weapon_palette_panel_at(viewport, hud, fraction);
            let id = ui::Id::new("classic129-weapon-panel");
            let layer = ui::LayerId::new(ui::Order::Foreground, id);
            ui.ctx()
                .register_floating_area(layer, palette_pointer_area(panel, interactive));
            let mut palette_ui = ui::Ui::new(
                ui.ctx().clone(),
                id,
                ui::UiBuilder::new().max_rect(panel).layer_id(layer),
            );
            palette_ui.set_enabled(ui.is_enabled() && interactive);
            palette_ui.set_clip_rect(viewport);
            let response = palette_ui.interact(panel, id.with("surface"), ui::Sense::hover());
            let requested = self.classic_hotseat_palette(&mut palette_ui, hud, fraction);
            if interactive
                && response.hovered()
                && let Some(pointer) = palette_ui.input(|input| input.pointer.hover_pos())
                && self.classic_palette_pointer(
                    &palette_ui.painter().with_clip_rect(viewport),
                    pointer,
                )
            {
                palette_ui
                    .ctx()
                    .set_hover_cursor(response.id, ui::CursorIcon::Hidden);
            }

            let opening = std::mem::take(&mut self.game_input.classic_ui.opening);
            if interactive && !opening && response.clicked_elsewhere() {
                open = false;
            }
            if let Some(action) = requested {
                self.hotseat_action(action);
                if self.hotseat.message.is_empty() {
                    open = false;
                }
            }
            if interactive && !open {
                self.game_input.classic_ui.weapons = false;
                self.classic_palette_changed(false);
                // Hand the pointer back to the battlefield in this same pass,
                // before the world below asks whether it is hovered.
                ui.ctx()
                    .register_floating_area(layer, palette_pointer_area(panel, false));
                self.cancel_game_controls();
            }
        }
        if self.classic_chat_available() {
            self.classic_chat_panel(ui);
        } else if self.game_input.classic_ui.chat {
            self.game_input.classic_ui.chat = false;
            self.game_input.classic_ui.chat_focused = false;
            self.cancel_game_controls();
        }
    }
}

/// The area where the weapon panel holds the pointer. Only an open panel
/// does: once it closes, the original routes the mouse to the world again
/// (the target cursor 407c00 opens on selection, 412aa0 owns the next click)
/// while the panel merely slides away. A sliding panel that still covered
/// the battlefield would leave the world unhovered, so the system pointer
/// showed and the target cursor stopped following the mouse.
fn palette_pointer_area(panel: ui::Rect, interactive: bool) -> ui::Rect {
    if interactive {
        panel
    } else {
        ui::Rect::NOTHING
    }
}

/// F1..F12 as a 1-based machine shortcut number.
fn function_key(key: ui::Key) -> Option<usize> {
    use ui::Key::*;
    [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12]
        .iter()
        .position(|candidate| *candidate == key)
        .map(|i| i + 1)
}

/// The original colour roles: actions green, anonymous yellow, private blue.
fn chat_text(line: &crate::network_chat::ChatLine) -> ui::RichText {
    use w2_net::chat::ChatColour;
    let text = ui::RichText::new(line.text.clone());
    match line.colour {
        ChatColour::Normal => text,
        ChatColour::Action => text.color(ui::Color32::from_rgb(96, 208, 96)),
        ChatColour::Anonymous => text.color(ui::Color32::from_rgb(232, 216, 72)),
        ChatColour::Private => text.color(ui::Color32::from_rgb(112, 160, 255)),
        ChatColour::Whisper => text.color(ui::Color32::from_rgb(160, 160, 160)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the battlefield under `pointer` is hovered while the weapon
    /// panel registers `area`, over two passes so the previous pass's
    /// floating geometry is settled too.
    fn world_hovered(area: ui::Rect, pointer: ui::Pos2) -> bool {
        let context = ui::Context::default();
        let mut hovered = false;
        for _ in 0..2 {
            let input = ui::RawInput {
                events: vec![ui::Event::PointerMoved(pointer)],
                ..Default::default()
            };
            context.run_ui(input, |ui| {
                let id = ui::Id::new("synthetic-weapon-panel");
                ui.ctx()
                    .register_floating_area(ui::LayerId::new(ui::Order::Foreground, id), area);
                hovered = ui
                    .interact(
                        ui.max_rect(),
                        ui::Id::new("synthetic-world"),
                        ui::Sense::hover(),
                    )
                    .hovered();
            });
        }
        hovered
    }

    #[test]
    fn a_closing_weapon_panel_hands_the_pointer_back_to_the_battlefield() {
        let panel = ui::Rect::from_min_size(ui::pos2(40.0, 40.0), ui::vec2(150.0, 200.0));
        let open = palette_pointer_area(panel, true);
        let closing = palette_pointer_area(panel, false);
        // Open, the panel owns the pointer over it but not beside it.
        assert!(!world_hovered(open, panel.center()));
        assert!(world_hovered(open, ui::pos2(400.0, 400.0)));
        // Sliding away after a choice, it no longer hides the world from the
        // pointer, so the target cursor follows it and the system pointer
        // stays hidden over the battlefield.
        assert!(world_hovered(closing, panel.center()));
    }
}
