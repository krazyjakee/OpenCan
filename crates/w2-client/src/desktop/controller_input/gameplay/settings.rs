use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureKind {
    Key,
    /// An action's second key.
    AltKey,
    Mouse,
    Pad,
}

impl GameplayInput {
    pub fn capture_binding(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        if self.shortcut_capture.is_some() {
            self.capture_shortcut(ctx, input);
            return;
        }
        let Some((control, kind, id)) = self.capture else {
            return;
        };
        let available = super::super::routing::window_available(input);
        let focused = ctx.memory(|memory| memory.focused()) == Some(id);
        let mut candidate = None;
        let mut multiple = false;
        let mut canceled = !available || !focused;
        // Capture consumes presses/text before navigation or gameplay sees them.
        // Preserve releases and all physical history, including rejected edges.
        input.events.retain(|event| {
            let binding = match event {
                ui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => {
                    if *key == ui::Key::Escape {
                        canceled = true;
                    }
                    //'=' and '+' share one physical key, as gameplay routes them.
                    let plus = (*key == ui::Key::Plus || *key == ui::Key::Equals)
                        && !modifiers.alt
                        && !modifiers.ctrl
                        && !modifiers.command
                        && !modifiers.mac_cmd;
                    if matches!(kind, CaptureKind::Key | CaptureKind::AltKey)
                        && (!modifiers.any() || plus)
                    {
                        Some(Binding::Key(if plus { ui::Key::Plus } else { *key }))
                    } else {
                        None
                    }
                }
                ui::Event::PointerButton {
                    button,
                    pressed: true,
                    modifiers,
                    ..
                } if kind == CaptureKind::Mouse && !modifiers.any() => {
                    Some(Binding::Mouse(*button))
                }
                _ => None,
            };
            if let Some(binding) = binding
                && !self.held.contains(&binding)
                && candidate.replace(binding).is_some()
            {
                multiple = true;
            }
            match event {
                ui::Event::Key { key, pressed, .. } => self.track(Binding::Key(*key), *pressed),
                ui::Event::PointerButton {
                    button, pressed, ..
                } => self.track(Binding::Mouse(*button), *pressed),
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
            if matches!(event, GamepadEvent::Disconnected { .. }) {
                canceled = true;
            }
            if let GamepadEvent::Button {
                button,
                pressed: true,
                ..
            } = event
            {
                if *button == GameButton::Select {
                    canceled = true;
                }
                if kind == CaptureKind::Pad
                    && !self.held.contains(&Binding::Pad(*button))
                    && candidate.replace(Binding::Pad(*button)).is_some()
                {
                    multiple = true;
                }
            }
        }
        if canceled {
            self.capture = None;
            self.message = "Binding capture canceled. Controls retained.".to_owned();
        } else if let Some(binding) = candidate {
            self.capture = None;
            self.message = if multiple {
                "Use one input at a time. Controls retained.".to_owned()
            } else {
                match match (kind, binding) {
                    (CaptureKind::AltKey, Binding::Key(key)) => {
                        self.draft.bind_alt_key(control, key)
                    }
                    _ => self.draft.bind(control, binding),
                } {
                    Ok(()) => "Binding selected. Apply controls to use it.".to_owned(),
                    Err(error) => error.to_owned(),
                }
            };
        }
    }

    fn track(&mut self, binding: Binding, pressed: bool) {
        if pressed && !self.held.contains(&binding) {
            self.held.push(binding);
        } else if !pressed {
            self.held.retain(|held| *held != binding);
        }
    }

    pub fn settings_ui(&mut self, ui: &mut ui::Ui) -> bool {
        ui.heading("Game controls");
        ui.label("Select a binding, then press one input. Escape / controller Select cancels. Stick: walk and aim.");
        ui.small("Double-tap vertical jump for a backflip.");
        ui.horizontal_wrapped(|ui| {
            for (classic, label) in [
                (false, "Modern game controls"),
                (true, "Classic game controls"),
            ] {
                if ui.button(label).clicked() {
                    self.draft = if classic {
                        Bindings::classic()
                    } else {
                        Bindings::modern()
                    };
                    self.capture = None;
                    self.shortcut_capture = None;
                    self.message = format!("{label} selected. Apply controls to use them.");
                }
            }
        });
        let play = &mut self.draft.mouse_play;
        ui.checkbox(&mut play.aim, "Mouse aims the crosshair");
        ui.checkbox(&mut play.wheel_worm, "Mouse wheel selects a worm");
        ui.checkbox(&mut play.edge_pan, "Screen edges move the camera");
        let mut apply = false;
        for control in Control::ALL {
            let index = control as usize;
            ui.label(control_label(control));
            ui.horizontal_wrapped(|ui| {
                for (kind, label) in [
                    (
                        CaptureKind::Key,
                        format!("Keyboard: {}", self.draft.keys[index].name()),
                    ),
                    (
                        CaptureKind::AltKey,
                        format!(
                            "Second key: {}",
                            self.draft.alt_keys[index].map_or("Unbound", |key| key.name())
                        ),
                    ),
                    (
                        CaptureKind::Mouse,
                        format!(
                            "Mouse: {}",
                            self.draft.mouse[index]
                                .map_or("Unbound".to_owned(), |button| format!("{button:?}"))
                        ),
                    ),
                    (
                        CaptureKind::Pad,
                        if self.draft.pad_enabled[index] {
                            format!("Controller: {:?}", self.draft.pads[index])
                        } else {
                            "Controller: Unbound".to_owned()
                        },
                    ),
                ] {
                    let response = ui
                        .push_id((index, kind as u8), |ui| ui.button(&label))
                        .inner;
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label(format!("{} {label}", control_label(control)));
                    });
                    if response.clicked() {
                        self.shortcut_capture = None;
                        response.request_focus();
                        self.capture = Some((control, kind, response.id));
                        self.message =
                            format!("Press a {kind:?} input for {}.", control_label(control));
                    }
                    if response.gained_focus() {
                        response.scroll_to_me(Some(ui::Align::Center));
                    }
                }
                if ui.small_button("Clear second key").clicked() {
                    self.draft.alt_keys[index] = None;
                    self.capture = None;
                }
                if ui.small_button("Clear mouse").clicked() {
                    self.draft.mouse[index] = None;
                    self.capture = None;
                }
                if ui.small_button("Clear controller").clicked() {
                    self.draft.pad_enabled[index] = false;
                    self.capture = None;
                }
            });
        }
        self.shortcut_settings_ui(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Apply game controls").clicked() {
                match self.draft.validate() {
                    Ok(()) => {
                        self.applied = self.draft.clone();
                        self.capture = None;
                        self.shortcut_capture = None;
                        self.cancel();
                        apply = true;
                    }
                    Err(error) => self.message = error.to_owned(),
                }
            }
            if ui.button("Cancel control edits").clicked() {
                self.draft = self.applied.clone();
                self.capture = None;
                self.shortcut_capture = None;
                self.message = "Control edits canceled.".to_owned();
            }
            if ui.button("Default game controls").clicked() {
                self.draft = Bindings::default();
                self.capture = None;
                self.shortcut_capture = None;
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        apply
    }
}
