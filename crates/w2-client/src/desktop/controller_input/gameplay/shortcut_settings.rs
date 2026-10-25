use super::{settings::CaptureKind, *};

impl GameplayInput {
    pub(super) fn capture_shortcut(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        let Some((shortcut, kind, id)) = self.shortcut_capture else {
            return;
        };
        let mut canceled = !super::super::routing::window_available(input)
            || ctx.memory(|memory| memory.focused()) != Some(id);
        let mut candidates = Vec::new();
        input.events.retain(|event| {
            match event {
                ui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if *pressed && *key == ui::Key::Escape {
                        canceled = true;
                    }
                    if *pressed
                        && !repeat
                        && !modifiers.any()
                        && kind == CaptureKind::Key
                        && !self.held.contains(&Binding::Key(*key))
                    {
                        candidates.push(Binding::Key(*key));
                    }
                    self.track_shortcut_binding(Binding::Key(*key), *pressed);
                }
                ui::Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    ..
                } => {
                    if *pressed
                        && !modifiers.any()
                        && kind == CaptureKind::Mouse
                        && !self.held.contains(&Binding::Mouse(*button))
                    {
                        candidates.push(Binding::Mouse(*button));
                    }
                    self.track_shortcut_binding(Binding::Mouse(*button), *pressed);
                }
                _ => {}
            }
            !matches!(
                event,
                ui::Event::Key { pressed: true, .. }
                    | ui::Event::PointerButton { pressed: true, .. }
                    | ui::Event::Text(_)
                    | ui::Event::Copy
                    | ui::Event::Cut
                    | ui::Event::Paste(_)
                    | ui::Event::Ime(_)
            )
        });
        for event in &self.pad_events {
            match event {
                GamepadEvent::Disconnected { .. } => canceled = true,
                GamepadEvent::Button {
                    button,
                    pressed: true,
                    ..
                } => {
                    if *button == GameButton::Select {
                        canceled = true;
                    }
                    if kind == CaptureKind::Pad && !self.held.contains(&Binding::Pad(*button)) {
                        candidates.push(Binding::Pad(*button));
                    }
                }
                _ => {}
            }
        }
        if canceled {
            self.shortcut_capture = None;
            self.message = "Shortcut capture canceled. Controls retained.".into();
        } else if !candidates.is_empty() {
            self.shortcut_capture = None;
            self.message = if candidates.len() != 1 {
                "Use one input at a time. Controls retained.".into()
            } else {
                match self.draft.bind_shortcut(shortcut, candidates[0]) {
                    Ok(()) => "Shortcut selected. Apply controls to use it.".into(),
                    Err(error) => error.into(),
                }
            };
        }
    }

    fn track_shortcut_binding(&mut self, binding: Binding, pressed: bool) {
        if pressed && !self.held.contains(&binding) {
            self.held.push(binding);
        }
        if !pressed {
            self.held.retain(|held| *held != binding);
        }
    }

    pub(super) fn shortcut_settings_ui(&mut self, ui: &mut ui::Ui) {
        ui.collapsing("Classic shortcuts", |ui| {
            for shortcut in Shortcut::ALL.into_iter().filter(|s| s.remappable()) {
                let index = shortcut as usize;
                ui.push_id(("classic-shortcut", index), |ui| {
                    ui.label(shortcut.label());
                    ui.horizontal_wrapped(|ui| {
                        let keys = self.draft.shortcuts.keys[index]
                            .map_or("Unbound".into(), |key| key.name().to_owned());
                        let mouse = self.draft.shortcuts.mouse[index]
                            .map_or("Unbound".into(), |value| format!("{value:?}"));
                        let pad = self.draft.shortcuts.pads[index]
                            .map_or("Unbound".into(), |value| format!("{value:?}"));
                        for (kind, value) in [
                            (CaptureKind::Key, keys),
                            (CaptureKind::Mouse, mouse),
                            (CaptureKind::Pad, pad),
                        ] {
                            let response = ui.button(format!("{kind:?}: {value}"));
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_label(format!("{} {kind:?} {value}", shortcut.label()));
                            });
                            if response.clicked() {
                                response.request_focus();
                                self.capture = None;
                                self.shortcut_capture = Some((shortcut, kind, response.id));
                            }
                            if response.gained_focus() {
                                response.scroll_to_me(Some(ui::Align::Center));
                            }
                        }
                        if ui.small_button("Clear shortcut").clicked() {
                            self.draft.shortcuts.keys[index] = None;
                            self.draft.shortcuts.mouse[index] = None;
                            self.draft.shortcuts.pads[index] = None;
                            self.shortcut_capture = None;
                        }
                    });
                });
            }
        });
    }
}
