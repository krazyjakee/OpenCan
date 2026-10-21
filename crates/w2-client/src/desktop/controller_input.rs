//! Compose native controller events through the existing keyboard/focus route.
use super::*;
use w2_platform::controller::{GamepadInput, MenuAction};

pub(super) mod gameplay;
mod routing;

impl DesktopShell {
    pub(super) fn controller_input(&mut self, input: &mut ui::RawInput) {
        let focused = routing::window_available(input);
        if std::mem::take(&mut self.controller_init_requested) {
            self.game_input.reset_pad();
            self.controller = None;
            self.controller_router = w2_platform::controller::MenuController::default();
            match GamepadInput::open() {
                Ok(controller) => {
                    self.controller = Some(controller);
                    self.controller_message = "Controller ready: D-pad/stick moves focus, South activates, East goes Back.".to_owned();
                }
                Err(error) => {
                    self.controller = None;
                    self.controller_message =
                        format!("Controller unavailable: {error}. Retry in Settings.");
                }
            }
        }
        let events = self
            .controller
            .as_mut()
            .map(|controller| controller.poll_events(focused))
            .unwrap_or_default();
        if events.iter().any(|event| {
            matches!(
                event,
                w2_platform::controller::GamepadEvent::Button { pressed: true, .. }
                    | w2_platform::controller::GamepadEvent::Disconnected { .. }
            ) || matches!(event, w2_platform::controller::GamepadEvent::Axis { value, .. }
                if value.is_finite() && value.abs() >= 0.6)
        }) {
            self.note_frontend_attract_pad_activity();
        }
        #[cfg(test)]
        if !self.controller_test_events.is_empty() {
            self.note_frontend_attract_pad_activity();
        }
        for event in events {
            if self.classic_overlay_pad(event) {
                continue;
            }
            self.game_input.pad_event(event);
            if let Some(event) = event.menu() {
                self.controller_router.handle(event, focused);
            }
        }
        if self.game_input.capture.is_some()
            || self.game_input.shortcut_capture.is_some()
            || !self.game_input.gamepad_to_menu
        {
            // Keep physical menu history but give the whole batch to capture or
            // world controls; no synthetic navigation keys enter gameplay.
            while self.controller_router.next_action(false).is_some() {}
            return;
        }
        #[cfg(test)]
        for _ in 0..w2_platform::controller::MAX_EVENTS_PER_POLL {
            let Some(event) = self.controller_test_events.pop_front() else {
                break;
            };
            self.controller_router.handle(event, focused);
        }
        // Held directions repeat on the same once-per-frame route.
        self.controller_router.frame(focused);
        let action = match routing::next_input(
            &mut self.controller_router,
            self.walk_keys.capture.is_some(),
            focused,
        ) {
            Some(routing::ControllerInput::CancelCapture) => {
                self.clear_walk_key_capture();
                self.walk_keys.message = "Key capture canceled. Bindings retained.".to_owned();
                return;
            }
            Some(routing::ControllerInput::Menu(action)) => action,
            None => return,
        };
        let (key, modifiers) = match action {
            MenuAction::Next => (ui::Key::Tab, ui::Modifiers::NONE),
            MenuAction::Previous => (ui::Key::Tab, ui::Modifiers::SHIFT),
            MenuAction::Activate => (ui::Key::Enter, ui::Modifiers::NONE),
            MenuAction::Back => (ui::Key::Escape, ui::Modifiers::NONE),
            MenuAction::Left => (ui::Key::ArrowLeft, ui::Modifiers::NONE),
            MenuAction::Right => (ui::Key::ArrowRight, ui::Modifiers::NONE),
        };
        for pressed in [true, false] {
            input.events.push(ui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
    }
}
