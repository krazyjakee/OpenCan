//! DesktopShell gameplay input routing, cursor confinement and control settings UI.
use super::*;
use crate::desktop::{DesktopShell, View, hotseat, match_ui};

impl DesktopShell {
    fn restore_game_controls(&mut self) {
        if self.game_input.restored {
            return;
        }
        self.game_input.restored = true;
        let Some(store) = &self.walk_preferences else {
            return;
        };
        let result = self
            .user_storage_allowed(store.directory())
            .and_then(|()| store::load(store.directory()));
        match result {
            Ok(Some(bindings)) => {
                self.game_input.draft = bindings.clone();
                self.game_input.applied = bindings;
                self.game_input.message = "Saved game controls restored.".to_owned();
            }
            Ok(None) => {}
            Err(error) => {
                self.game_input.message = format!("Default game controls retained: {error}")
            }
        }
    }

    pub(crate) fn begin_game_input(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        self.restore_game_controls();
        ctx.data_mut(|data| {
            data.insert_temp(
                ui::Id::new("classic129-controls"),
                self.game_input.applied.classic,
            )
        });
        self.classic_overlay_input(ctx, input);
        let settings = self.shell.view() == View::Settings;
        if self.game_input.in_settings && !settings {
            self.game_input.draft = self.game_input.applied.clone();
            self.game_input.capture = None;
            self.game_input.shortcut_capture = None;
        }
        self.game_input.in_settings = settings;
        let context = self.hotseat_input_context();
        let control_focused = self.game_input.focus.is_some()
            && ctx.memory(|memory| memory.focused()) == self.game_input.focus;
        let direct = self.game_input.immersive;
        let menu_open = self
            .shell
            .app()
            .session()
            .is_some_and(|session| match_ui::match_menu_is_open(ctx, session.id()));
        if direct {
            // Tab/assistive navigation transfers the classic palette to its
            // native controls. Immersive world acquisition must retain that
            // ownership, including both input routing and later paint focus.
            self.game_input.world_active = context.is_some()
                && !menu_open
                && !ctx.text_edit_focused()
                && (!self.game_input.classic_ui.weapons || self.game_input.classic_ui.world_keys);
        } else if !control_focused || context.is_none() {
            self.game_input.world_active = false;
        }
        self.game_input.pointer = crate::world_pointer::WorldPointer::latest(ctx);
        // Play keeps the pointer in the window, so edge scrolling works and a
        // click never lands outside; with classic controls the mouse keeps
        // moving the camera at an edge, as the original's re-centred pointer
        // (42b8bf) does. Pausing, a menu or leaving the match lets it go.
        let confine = self.shell.view() == View::Match
            && context.is_some_and(|context| !context.paused)
            && !menu_open
            && !self.game_input.settings_open;
        // Original controls: the mouse itself moves the camera (428b30)
        // unless the weapon panel holds it. Chat here is pointer-driven too.
        crate::world_pointer::set_mouse_camera(
            ctx,
            confine
                && self.game_input.applied.mouse_play == MousePlay::default()
                && !self.game_input.classic_ui.chat
                && !self.game_input.classic_ui.weapons,
        );
        if confine != self.game_input.confined {
            self.game_input.confined = confine;
            ctx.send_viewport_cmd(ui::ViewportCommand::ConfineCursor(confine));
        }
        crate::world_pointer::set_show_pointer(
            ctx,
            self.game_input.applied.mouse_play != MousePlay::default()
                && self.shell.view() == View::Match
                && !menu_open
                && !self.game_input.settings_open
                && !self.game_input.classic_ui.chat
                && !self.game_input.classic_ui.weapons,
        );
        crate::world_pointer::set_edge_pan(
            ctx,
            self.game_input.applied.mouse_play.edge_pan
                && self.shell.view() == View::Match
                && !menu_open
                && !self.game_input.settings_open
                && !self.game_input.classic_ui.chat
                && !self.game_input.classic_ui.weapons,
        );
        let mut world = context.is_some()
            && !self.game_input.settings_open
            && !self.game_input.classic_ui.chat
            && !menu_open
            && ((self.game_input.world_active && (control_focused || direct))
                || (self.game_input.classic_ui.weapons && self.game_input.classic_ui.world_keys));
        if input.events.iter().any(|event| {
            matches!(
                event,
                ui::Event::Key {
                    key: ui::Key::Escape,
                    pressed: true,
                    ..
                }
            )
        }) {
            if let Some(id) = self.game_input.focus {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
            self.game_input.world_active = false;
            world = false;
        }
        self.game_input.gamepad_to_menu = !world || self.game_input.classic_ui.weapons;
        if world && !self.game_input.enabled {
            self.game_input
                .adopt_menu_pad(self.controller_router.active_pad());
        }
        let capturing =
            self.game_input.capture.is_some() || self.game_input.shortcut_capture.is_some();
        if (context.map(|context| context.epoch) != self.game_input.scope
            || world != self.game_input.enabled
            || capturing != self.game_input.native_capture)
            && let Some(controller) = &mut self.controller
        {
            controller.discard_old_presses();
        }
        self.game_input.native_capture = capturing;
        self.controller_input(input);
        world &= self.game_input.world_active
            || (self.game_input.classic_ui.weapons && self.game_input.classic_ui.world_keys);
        // The immersive match has no on-screen command view to return to,
        // so Select only leaves world control in the accessible layout.
        if world
            && !direct
            && self.game_input.pad_events.iter().any(|event| {
                matches!(
                    event,
                    GamepadEvent::Button {
                        id,
                        button: GameButton::Select,
                        pressed: true,
                    } if self.game_input.active_pad.is_none_or(|active| active == *id)
                )
            })
        {
            if let Some(id) = self.game_input.focus {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
            self.game_input.world_active = false;
            world = false;
            self.game_input.gamepad_to_menu = true;
        }
        self.game_input.capture_binding(ctx, input);
        if self.game_input.classic_ui.weapons {
            self.game_input.pad_events.clear();
        }
        //444270 reads queued WM_CHAR bytes beside the ordinary controls, so
        //observe typed text before routing.
        if world && !capturing && self.hotseat_cheat_codes_enabled() {
            let codes = self.game_input.observe_cheat_typing(&mut input.events);
            for code in codes {
                self.hotseat_action(hotseat::HotseatAction::ActivateCheat(code.raw()));
            }
        }
        let commands = self.game_input.route(input, context, world && !capturing);
        for mut command in commands {
            if self.game_input.applied.classic && self.classic_hotseat_direction_available() {
                command.input = match command.input {
                    GameInput::Press(Control::WalkLeft) => {
                        GameInput::Shortcut(Shortcut::PlacementLeft)
                    }
                    GameInput::Press(Control::WalkRight) => {
                        GameInput::Shortcut(Shortcut::PlacementRight)
                    }
                    other => other,
                };
            }
            if let GameInput::Shortcut(shortcut) = command.input
                && !shortcut.gameplay()
            {
                if self.classic_shortcut(ctx, shortcut) {
                    input
                        .events
                        .retain(|event| !matches!(event, ui::Event::Text(_)));
                    break;
                }
                continue;
            }
            if self.game_input.classic_ui.weapons
                && matches!(
                    command.input,
                    GameInput::Press(Control::Fire)
                        | GameInput::Release(Control::Fire)
                        | GameInput::ClassicFire(_)
                )
            {
                self.cancel_game_controls();
                break;
            }
            if self.game_input.applied.mouse_play != MousePlay::default()
                && matches!(
                    command.input,
                    GameInput::Press(Control::Fire | Control::AimUp | Control::AimDown)
                )
            {
                self.reselect_spent_rope();
            }
            if !self.submit_hotseat_input(command) {
                if let Some(id) = self.game_input.focus {
                    ctx.memory_mut(|memory| memory.surrender_focus(id));
                }
                // Cancel an accepted prefix before this frame's logic pump;
                // deferring to the next frame could commit partial input.
                self.cancel_game_controls();
                break;
            }
        }
    }

    pub(crate) fn cancel_game_controls(&mut self) {
        self.game_input.world_active = false;
        self.game_input.cancel();
        let mut input = ui::RawInput {
            focused: false,
            ..Default::default()
        };
        let commands = self
            .game_input
            .route(&mut input, self.hotseat_input_context(), false);
        for command in commands {
            if !self.submit_hotseat_input(command) {
                break;
            }
        }
        self.game_input.focus = None;
    }

    pub(crate) fn game_control_settings(&mut self, ui: &mut ui::Ui) {
        self.restore_game_controls();
        if self.game_input.settings_open {
            ui.label(&self.controller_message);
            if ui.button("Retry controller input").clicked() {
                self.cancel_game_controls();
                self.controller_init_requested = true;
            }
        }
        if !self.game_input.settings_ui(ui) {
            return;
        }
        let result = self
            .walk_preferences
            .as_ref()
            .ok_or("Control storage unavailable; applied for this run.".to_owned())
            .and_then(|store| {
                self.user_storage_allowed(store.directory())
                    .and_then(|()| store::save(store.directory(), &self.game_input.applied))
            });
        self.game_input.message = match result {
            Ok(()) => "Game controls applied and saved.".to_owned(),
            Err(error) => format!("Game controls applied for this run. Save failed: {error}"),
        };
    }

    pub(crate) fn game_control_focus(&mut self, ui: &mut ui::Ui) {
        if self.hotseat_input_context().is_none() {
            ui.label("The match engine does not accept gameplay controls yet.");
            return;
        }
        let response = ui.button("Control worm");
        self.game_input.focus = Some(response.id);
        if response.gained_focus()
            || (response.has_focus() && !ui.clip_rect().contains_rect(response.rect))
        {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        if response.clicked() {
            self.game_input.world_active = true;
            response.request_focus();
        }
        ui.small("Activate Control worm to use game bindings; Escape / controller Select returns to HUD navigation. Charge/fire uses press/release.");
        if ui.button("Edit game controls").clicked() {
            self.cancel_game_controls();
            self.game_input.settings_open = true;
        }
        if !self.game_input.message.is_empty() {
            ui.label(&self.game_input.message);
        }
        if self.game_input.settings_open {
            let mut open = true;
            ui::Window::new("Game control settings")
                .open(&mut open)
                .vscroll(true)
                .show(ui.ctx(), |ui| {
                    self.game_control_settings(ui);
                });
            self.game_input.settings_open = open;
            if !open {
                self.game_input.capture = None;
                self.game_input.shortcut_capture = None;
                self.game_input.draft = self.game_input.applied.clone();
            }
        }
    }
}
