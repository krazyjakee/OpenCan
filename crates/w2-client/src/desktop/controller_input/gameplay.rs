//! Modern input edges assigned to the engine owner's next tick, never UI time.
use w2_platform::controller::{GameButton, GamepadEvent, MAX_EVENTS_PER_POLL};
use w2_sim::TickIndex;
use w2_ui as ui;

mod bindings;
#[cfg(test)]
mod cheat_tests;
mod classic_ui;
// The modern menu's Controls page.
mod modern;
#[cfg(test)]
mod mouse_tests;
mod settings;
mod shortcut_settings;
mod shortcuts;
mod store;
pub use bindings::{Binding, Bindings, Control, MousePlay, control_label};
pub(crate) use modern::{Column, Target};
pub use shortcuts::{Shortcut, ShortcutBindings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputContext {
    pub tick: TickIndex,
    /// Changes whenever the authoritative actor/turn input owner changes.
    pub epoch: u64,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameInput {
    Press(Control),
    Release(Control),
    /// A fresh discrete gesture, ordered with presses and releases. The
    /// desktop consumes presentation shortcuts before simulation admission.
    Shortcut(Shortcut),
    ///Classic Space swaps with Return in the recovered attached context.
    ///Retain the producer identity so playback needs no saved UI preset.
    ClassicFire(bool),
    /// Stop held movement/aim and abandon charge without firing.
    Cancel,
    /// Modern pointer aim held up (1), down (-1) or released (0). It aims as
    /// the aim keys do but does not close the choice of the next worm.
    PointerAim(i8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputCommand {
    pub tick: TickIndex,
    pub epoch: u64,
    pub ordinal: u64,
    pub input: GameInput,
}

#[derive(Default)]
pub(crate) struct GameplayInput {
    pub applied: Bindings,
    pub draft: Bindings,
    pub capture: Option<(Control, settings::CaptureKind, ui::Id)>,
    pub shortcut_capture: Option<(Shortcut, settings::CaptureKind, ui::Id)>,
    pub(in crate::desktop) classic_ui: classic_ui::ClassicUi,
    pub message: String,
    pub settings_open: bool,
    pub(in crate::desktop) immersive: bool,
    pub(in crate::desktop) controls_open: bool,
    pub focus: Option<ui::Id>,
    // The response ID identifies a focusable widget; merely tabbing to it
    // does not activate gameplay. This latch belongs to presentation routing.
    pub(in crate::desktop) world_active: bool,
    pub pad_events: Vec<GamepadEvent>,
    held: Vec<Binding>,
    axes: [i8; 2],
    active_pad: Option<usize>,
    enabled: bool,
    window_available: bool,
    scope: Option<u64>,
    active: [bool; 14],
    ordinal: u64,
    cancel_pending: bool,
    restored: bool,
    paused: bool,
    pub gamepad_to_menu: bool,
    native_capture: bool,
    in_settings: bool,
    ///Original444270 typed-word buffer, fed beside ordinary controls.
    cheat_typing: w2_sim::cheat_codes::CheatTyping,
    /// The match canvas's last pointer hint; `None` outside a painted match.
    pub(in crate::desktop) pointer: Option<crate::world_pointer::WorldPointer>,
    /// Mouse presses left to the interface (a map target, or off the world);
    /// their releases go there too.
    passed_buttons: Vec<ui::PointerButton>,
    /// The crosshair follows the pointer once it moves over the world, until
    /// a key or stick aims instead.
    aim_follow: bool,
    /// The pointer aim last sent to the match: 1 up, -1 down, 0 none.
    mouse_axis: i8,
    /// The walk the pointer is holding to turn the worm: -1 left, 1 right.
    mouse_walk: i8,
    /// Set while the pointer itself presses, so its own presses do not hand
    /// the aim back to the keys.
    steering: bool,
    /// A left click took the worm while another could still be chosen, so
    /// the pointer may aim (and so commit to it) this turn.
    worm_taken: bool,
    /// The left click that took the worm is still down; its release is
    /// swallowed too.
    taking: bool,
    /// The pointer is held inside the window.
    pub(in crate::desktop) confined: bool,
    /// Wheel travel towards the next worm, in notches.
    wheel: f32,
    /// Keys pressed while the worm hung on the rope, with the climb they
    /// started; each keeps that meaning until it is released.
    climbing: Vec<(Binding, Control)>,
}

impl GameplayInput {
    pub fn new() -> Self {
        Self {
            gamepad_to_menu: true,
            ..Self::default()
        }
    }
    /// Feed one frame's typed bytes, and Backspace as byte 8, to the `444270`
    /// buffer, returning the codes Backspace completed. The original binds no
    /// letters, so typing a word there never moves the worm; here P pauses, R
    /// replays and the modern layout walks with letters. While a `**` word is
    /// open, letter presses are dropped before the controls, shortcuts and
    /// the interface see them. Their releases pass, which keeps held history
    /// balanced, and Backspace keeps its own binding as in the original.
    pub(in crate::desktop) fn observe_cheat_typing(
        &mut self,
        events: &mut Vec<ui::Event>,
    ) -> Vec<w2_sim::cheat_codes::CheatCode> {
        let mut codes = Vec::new();
        let typing = &mut self.cheat_typing;
        events.retain(|event| {
            let bytes: &[u8] = match event {
                ui::Event::Text(text) => text.as_bytes(),
                ui::Event::Key {
                    key: ui::Key::Backspace,
                    pressed: true,
                    ..
                } => b"\x08",
                // The native layer queues a letter's key press before its
                // text, so the open word decides before this letter joins it.
                ui::Event::Key {
                    key, pressed: true, ..
                } if (ui::Key::A..=ui::Key::Z).contains(key) => return !typing.word_open(),
                _ => return true,
            };
            for &byte in bytes {
                codes.extend(typing.push(byte));
            }
            true
        });
        codes
    }
    pub fn pad_event(&mut self, event: GamepadEvent) {
        if self.pad_events.len() < MAX_EVENTS_PER_POLL {
            self.pad_events.push(event);
        } else {
            self.cancel_pending = true;
        }
    }

    pub fn route(
        &mut self,
        input: &mut ui::RawInput,
        context: Option<InputContext>,
        world_focused: bool,
    ) -> Vec<InputCommand> {
        let available = super::routing::window_available(input);
        let scope = context.map(|context| context.epoch);
        let enabled = available
            && world_focused
            && context.is_some()
            && self.capture.is_none()
            && self.shortcut_capture.is_none();
        let paused = context.is_none_or(|context| context.paused);
        let transition = scope != self.scope || enabled != self.enabled || paused != self.paused;
        let mut actions = Vec::with_capacity(MAX_EVENTS_PER_POLL);
        let window_lost = self.window_available && !available;
        if transition || self.cancel_pending || window_lost {
            // A complete press/release may still be queued at the engine's
            // next tick. Ownership loss must cancel it even with no held key.
            if self.active.iter().any(|active| *active)
                || self.mouse_axis != 0
                || (self.enabled && (!enabled || scope != self.scope || (!self.paused && paused)))
                || (self.cancel_pending && self.scope.is_some())
                || window_lost
            {
                Self::emit(&mut actions, GameInput::Cancel);
            }
            self.active = [false; 14];
            self.mouse_axis = 0;
        }
        self.cancel_pending = false;
        if scope != self.scope {
            self.worm_taken = false;
        }
        self.scope = scope;
        self.enabled = enabled;
        self.window_available = available;
        self.paused = paused;
        // Ownership acquisition consumes this frame's gestures. Held history is
        // still updated, preventing a release/repeat from becoming a fresh fire.
        let accepts = enabled && !transition;
        input.events.retain(|event| {
            let edge = match event {
                ui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if *key == ui::Key::Tab && self.classic_ui.weapons {
                        self.edge(Binding::Key(*key), *pressed, false, paused, &mut actions);
                        return true;
                    }
                    //A logical '+' commonly carries Shift. Match only that
                    //printable key exception; Ctrl/Alt/command chords remain
                    //navigation/editor input. Its physical '=' release still
                    //retires a held '+' after Shift is released first.
                    let plus = (*key == ui::Key::Plus
                        || (*key == ui::Key::Equals && modifiers.shift))
                        && !modifiers.alt
                        && !modifiers.ctrl
                        && !modifiers.command
                        && !modifiers.mac_cmd;
                    let key = if plus
                        || (!pressed
                            && *key == ui::Key::Equals
                            && self.held.contains(&Binding::Key(ui::Key::Plus)))
                    {
                        ui::Key::Plus
                    } else {
                        *key
                    };
                    Some((
                        Binding::Key(key),
                        *pressed,
                        !repeat && (!modifiers.any() || plus),
                    ))
                }
                ui::Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    ..
                } => {
                    // While a worm can still be chosen the pointer aims but
                    // does not walk: walking would commit to this worm. A left
                    // click with the pointer behind the worm takes the worm,
                    // so it turns round, instead of firing the other way.
                    if *button == ui::PointerButton::Primary {
                        if *pressed
                            && accepts
                            && self.applied.mouse_play.aim
                            && !self.worm_taken
                            && self.mouse_routed(*button)
                            && self
                                .pointer
                                .is_some_and(|pointer| pointer.worm_choice && pointer.turn != 0)
                        {
                            self.worm_taken = true;
                            self.taking = true;
                            self.aim_follow = true;
                            return false;
                        }
                        if !pressed && std::mem::take(&mut self.taking) {
                            return false;
                        }
                    }
                    if *pressed && !self.mouse_routed(*button) {
                        if !self.passed_buttons.contains(button) {
                            self.passed_buttons.push(*button);
                        }
                        return true;
                    }
                    if !pressed && self.passed_buttons.contains(button) {
                        self.passed_buttons.retain(|passed| passed != button);
                        return true;
                    }
                    Some((Binding::Mouse(*button), *pressed, !modifiers.any()))
                }
                ui::Event::PointerMoved(_) => {
                    if self.pointer.is_some_and(|pointer| pointer.over_world) {
                        self.aim_follow = true;
                    }
                    None
                }
                ui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if enabled
                    && self.applied.mouse_play.wheel_worm
                    && !modifiers.any()
                    && self.pointer.is_some_and(|pointer| pointer.over_world) =>
                {
                    let notches = match unit {
                        ui::MouseWheelUnit::Point => delta.y / 50.0,
                        ui::MouseWheelUnit::Line | ui::MouseWheelUnit::Page => delta.y,
                    };
                    // Either direction picks the next worm: the original
                    // game has no previous-worm command.
                    self.wheel += notches.abs();
                    if self.wheel >= 1.0 {
                        self.wheel = 0.0;
                        if accepts && !paused {
                            Self::emit(&mut actions, GameInput::Shortcut(Shortcut::CycleWorm));
                        }
                    }
                    return false;
                }
                _ => None,
            };
            if let Some((binding, pressed, fresh)) = edge {
                self.edge(binding, pressed, accepts && fresh, paused, &mut actions);
                !(enabled
                    && (self.applied.lookup(binding).is_some()
                        || self.applied.shortcut(binding).is_some()))
            } else {
                true
            }
        });
        for event in std::mem::take(&mut self.pad_events) {
            let id = match event {
                GamepadEvent::Button { id, .. }
                | GamepadEvent::Axis { id, .. }
                | GamepadEvent::Disconnected { id } => id,
            };
            if matches!(event, GamepadEvent::Disconnected { .. }) {
                if self.active_pad == Some(id) {
                    self.active_pad = None;
                    self.axes = [0; 2];
                    self.held
                        .retain(|binding| !matches!(binding, Binding::Pad(_)));
                    if enabled || self.active.iter().any(|active| *active) {
                        Self::emit(&mut actions, GameInput::Cancel);
                    }
                    self.active = [false; 14];
                    self.mouse_axis = 0;
                    self.message = "Controller disconnected. Keyboard/mouse remain available; reconnect or Retry controller input in Settings.".to_owned();
                }
                continue;
            }
            if self.active_pad.is_none() {
                let claims = matches!(event, GamepadEvent::Button { pressed: true, .. })
                    || matches!(event, GamepadEvent::Axis { value, .. } if value.is_finite() && (0.6..=1.0).contains(&value.abs()));
                if !claims {
                    continue;
                }
                self.active_pad = Some(id);
            }
            if self.active_pad != Some(id) {
                continue;
            }
            match event {
                GamepadEvent::Button {
                    button, pressed, ..
                } => self.edge(Binding::Pad(button), pressed, accepts, paused, &mut actions),
                GamepadEvent::Axis {
                    horizontal, value, ..
                } => {
                    if !value.is_finite() || value.abs() > 1.0 {
                        continue;
                    }
                    let index = usize::from(!horizontal);
                    let previous = self.axes[index];
                    let next = if value >= 0.6 {
                        1
                    } else if value <= -0.6 {
                        -1
                    } else if value.abs() <= 0.25 {
                        0
                    } else {
                        previous
                    };
                    self.axes[index] = next;
                    if previous != next {
                        let control = |direction| match (horizontal, direction) {
                            (true, -1) => Control::WalkLeft,
                            (true, _) => Control::WalkRight,
                            (false, -1) => Control::AimDown,
                            (false, _) => Control::AimUp,
                        };
                        if previous != 0 {
                            self.axis_edge(control(previous), false, accepts, paused, &mut actions);
                        }
                        if next != 0 {
                            self.axis_edge(control(next), true, accepts, paused, &mut actions);
                        }
                    }
                }
                _ => {}
            }
        }
        self.steer_pointer(accepts, paused, &mut actions);
        if actions.len() > MAX_EVENTS_PER_POLL {
            actions.clear();
            Self::emit(&mut actions, GameInput::Cancel);
            self.active = [false; 14];
            self.mouse_axis = 0;
            self.message =
                "Input burst exceeded the command limit. Controls canceled; press again."
                    .to_owned();
        }
        let Some(context) = context else {
            return Vec::new();
        };
        let mut commands = Vec::with_capacity(actions.len());
        for action in actions {
            let Some(ordinal) = self.ordinal.checked_add(1) else {
                self.active = [false; 14];
                self.mouse_axis = 0;
                self.message = "Input command identity is exhausted. Return to setup.".to_owned();
                break;
            };
            self.ordinal = ordinal;
            commands.push(InputCommand {
                tick: context.tick,
                epoch: context.epoch,
                ordinal,
                input: action,
            });
        }
        commands
    }

    fn edge(
        &mut self,
        binding: Binding,
        pressed: bool,
        accepts: bool,
        paused: bool,
        actions: &mut Vec<GameInput>,
    ) {
        let was_held = self.held.contains(&binding);
        if pressed && !was_held {
            // Key/button sets are finite; no unbounded arbitrary event storage.
            self.held.push(binding);
        } else if !pressed {
            self.held.retain(|held| *held != binding);
        }
        let climb = self
            .climbing
            .iter()
            .find(|(held, _)| *held == binding)
            .map(|(_, control)| *control)
            .or_else(|| {
                (pressed && !was_held)
                    .then(|| self.rope_climb(binding))
                    .flatten()
            });
        if let Some(control) = climb {
            if pressed {
                if !self.climbing.contains(&(binding, control)) {
                    self.climbing.push((binding, control));
                }
            } else {
                self.climbing.retain(|(held, _)| *held != binding);
            }
        }
        let Some(control) = climb.or_else(|| self.applied.lookup(binding)) else {
            if pressed
                && !was_held
                && accepts
                && let Some(shortcut) = self.applied.shortcut(binding)
                && (!paused || !shortcut.gameplay())
            {
                Self::emit(actions, GameInput::Shortcut(shortcut));
            }
            return;
        };
        if pressed {
            if matches!(
                control,
                Control::AimUp | Control::AimDown | Control::WalkLeft | Control::WalkRight
            ) {
                self.aim_follow = false;
            }
            if accepts && !was_held && (!paused || control == Control::Pause) {
                if !self.active[control as usize] {
                    Self::emit(
                        actions,
                        if control == Control::Fire && self.applied.classic {
                            GameInput::ClassicFire(true)
                        } else if control == Control::Jump && self.applied.classic {
                            GameInput::Shortcut(Shortcut::AttachedWeapon)
                        } else {
                            GameInput::Press(control)
                        },
                    );
                }
                self.active[control as usize] = control.held();
            }
        } else if self.active[control as usize] && !self.control_held(control) {
            // A release on lost ownership cancels charge; it never fires.
            Self::emit(
                actions,
                if accepts && !paused {
                    if control == Control::Fire && self.applied.classic {
                        GameInput::ClassicFire(false)
                    } else {
                        GameInput::Release(control)
                    }
                } else {
                    GameInput::Cancel
                },
            );
            self.active[control as usize] = false;
        }
    }

    /// Modern controls climb the rope with W and S, as the arrows do, in place
    /// of their jump and backflip. Enter still lets go of the rope.
    fn rope_climb(&self, binding: Binding) -> Option<Control> {
        if self.applied.mouse_play == MousePlay::default()
            || !self.pointer.is_some_and(|pointer| pointer.on_rope)
        {
            return None;
        }
        match binding {
            Binding::Key(ui::Key::W) => Some(Control::AimUp),
            Binding::Key(ui::Key::S) => Some(Control::AimDown),
            _ => None,
        }
    }

    /// A walk key or the stick, not the pointer's own held walk.
    fn player_walking(&self) -> bool {
        self.axes[0] != 0
            || self.held.iter().any(|binding| {
                matches!(
                    self.applied.lookup(*binding),
                    Some(Control::WalkLeft | Control::WalkRight)
                )
            })
    }

    fn control_held(&self, control: Control) -> bool {
        self.held.iter().any(|binding| {
            self.climbing
                .iter()
                .find(|(held, _)| held == binding)
                .map_or_else(|| self.applied.lookup(*binding), |(_, climb)| Some(*climb))
                == Some(control)
        }) || match control {
            Control::WalkLeft => self.axes[0] == -1 || self.mouse_walk == -1,
            Control::WalkRight => self.axes[0] == 1 || self.mouse_walk == 1,
            Control::AimUp => self.axes[1] == 1,
            Control::AimDown => self.axes[1] == -1,
            _ => false,
        }
    }

    /// Whether a mouse press goes to gameplay. Off the battlefield it stays
    /// with the interface, as does a left click that picks a map target, and
    /// every click while the weapon panel is open.
    fn mouse_routed(&self, button: ui::PointerButton) -> bool {
        match self.pointer {
            None => true,
            Some(pointer) => {
                pointer.over_world
                    && !self.classic_ui.weapons
                    && !(button == ui::PointerButton::Primary && pointer.map_target)
            }
        }
    }

    /// Point the worm at the pointer. A pointer well behind the worm holds an
    /// ordinary walk towards it until the worm turns round; otherwise pointer
    /// aim is held up or down until the crosshair points at the pointer,
    /// starting two steps away and stopping one step short, since the hint is
    /// a frame old. Pointer aim leaves the next-worm choice open, so it
    /// starts at once; walking commits to the worm, so it waits for a worm to
    /// be taken while another could still be chosen.
    fn steer_pointer(&mut self, accepts: bool, paused: bool, actions: &mut Vec<GameInput>) {
        if !self.active[Control::WalkLeft as usize] && !self.active[Control::WalkRight as usize] {
            self.mouse_walk = 0;
        }
        //A walk the player holds always wins. Held aim stops a walking worm,
        //and turning towards a pointer behind it presses the opposite walk,
        //so the pointer neither aims nor turns until the walk is let go.
        let pointer = self
            .pointer
            .filter(|pointer| self.applied.mouse_play.aim && self.aim_follow && pointer.over_world)
            .filter(|_| accepts && !paused && !self.player_walking());
        let walk = pointer
            .filter(|pointer| self.worm_taken || !pointer.worm_choice)
            .map_or(0, |pointer| pointer.turn);
        let aim = match pointer.and_then(|pointer| pointer.aim_steps) {
            Some(_) if walk != 0 => 0,
            Some(steps) => {
                if self.mouse_axis != 0 && steps * i32::from(self.mouse_axis) > 1 {
                    self.mouse_axis
                } else if steps >= 2 {
                    1
                } else if steps <= -2 {
                    -1
                } else {
                    0
                }
            }
            None => 0,
        };
        self.steering = true;
        let previous = std::mem::replace(&mut self.mouse_walk, walk);
        self.hold(
            previous,
            walk,
            [Control::WalkLeft, Control::WalkRight],
            accepts,
            paused,
            actions,
        );
        self.steering = false;
        if std::mem::replace(&mut self.mouse_axis, aim) != aim {
            Self::emit(
                actions,
                if accepts {
                    GameInput::PointerAim(aim)
                } else {
                    GameInput::Cancel
                },
            );
        }
    }

    /// Move a pointer-held direction from `previous` to `next`, each -1, 0 or
    /// 1, pressing `controls[0]` for -1 and `controls[1]` for 1.
    fn hold(
        &mut self,
        previous: i8,
        next: i8,
        controls: [Control; 2],
        accepts: bool,
        paused: bool,
        actions: &mut Vec<GameInput>,
    ) {
        if previous == next {
            return;
        }
        let control = |direction: i8| controls[usize::from(direction > 0)];
        if previous != 0 {
            self.axis_edge(control(previous), false, accepts, paused, actions);
        }
        if next != 0 {
            self.axis_edge(control(next), true, accepts, paused, actions);
        }
    }

    fn axis_edge(
        &mut self,
        control: Control,
        pressed: bool,
        accepts: bool,
        paused: bool,
        actions: &mut Vec<GameInput>,
    ) {
        if pressed && !self.steering {
            // The stick walks and aims instead of the pointer.
            self.aim_follow = false;
        }
        if pressed && accepts && !paused && !self.active[control as usize] {
            self.active[control as usize] = true;
            Self::emit(actions, GameInput::Press(control));
        } else if !pressed && self.active[control as usize] && !self.control_held(control) {
            self.active[control as usize] = false;
            Self::emit(
                actions,
                if accepts && !paused {
                    GameInput::Release(control)
                } else {
                    GameInput::Cancel
                },
            );
        }
    }

    fn emit(actions: &mut Vec<GameInput>, input: GameInput) {
        // One overflow marker is enough to discard the entire batch safely.
        if actions.len() <= MAX_EVENTS_PER_POLL {
            actions.push(input);
        }
    }

    pub fn cancel(&mut self) {
        self.cancel_pending = true;
    }
    pub fn reset_pad(&mut self) {
        self.cancel();
        self.active_pad = None;
        self.axes = [0; 2];
        self.held
            .retain(|binding| !matches!(binding, Binding::Pad(_)));
        self.pad_events.clear();
        self.enabled = false;
    }

    pub fn adopt_menu_pad(&mut self, pad: Option<usize>) {
        if self.active_pad != pad {
            self.cancel();
            self.active_pad = pad;
            self.axes = [0; 2];
            self.held
                .retain(|binding| !matches!(binding, Binding::Pad(_)));
        }
    }
}

impl super::super::DesktopShell {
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
        if self.game_input.immersive && self.hotseat_input_context().is_some()
            && input.events.iter().any(|event| matches!(event, ui::Event::Key {key:ui::Key::F10,pressed:true,repeat:false,modifiers,..} if modifiers.ctrl && !modifiers.alt && !modifiers.shift))
        {
            self.game_input.controls_open = !self.game_input.controls_open;
            self.cancel_game_controls();
            input.events.retain(|event| !matches!(event, ui::Event::Key {key:ui::Key::F10,..}));
        }
        self.classic_overlay_input(ctx, input);
        let settings = self.shell.view() == super::super::View::Settings;
        if self.game_input.in_settings && !settings {
            self.game_input.draft = self.game_input.applied.clone();
            self.game_input.capture = None;
            self.game_input.shortcut_capture = None;
        }
        self.game_input.in_settings = settings;
        let context = self.hotseat_input_context();
        let control_focused = self.game_input.focus.is_some()
            && ctx.memory(|memory| memory.focused()) == self.game_input.focus;
        let direct = self.game_input.immersive && !self.game_input.controls_open;
        let menu_open =
            self.shell.app().session().is_some_and(|session| {
                super::super::match_ui::match_menu_is_open(ctx, session.id())
            });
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
        // Modern controls keep the pointer in the window during play, so edge
        // scrolling works and a click never lands outside. Pausing, a menu or
        // leaving the match lets it go.
        let confine = self.game_input.applied.mouse_play != MousePlay::default()
            && self.shell.view() == super::super::View::Match
            && context.is_some_and(|context| !context.paused)
            && !menu_open
            && !self.game_input.settings_open
            && !self.game_input.controls_open;
        if confine != self.game_input.confined {
            self.game_input.confined = confine;
            ctx.send_viewport_cmd(ui::ViewportCommand::ConfineCursor(confine));
        }
        crate::world_pointer::set_show_pointer(
            ctx,
            self.game_input.applied.mouse_play != MousePlay::default()
                && self.shell.view() == super::super::View::Match
                && !menu_open
                && !self.game_input.settings_open
                && !self.game_input.classic_ui.chat
                && !self.game_input.classic_ui.weapons,
        );
        crate::world_pointer::set_edge_pan(
            ctx,
            self.game_input.applied.mouse_play.edge_pan
                && self.shell.view() == super::super::View::Match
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
        if world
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
            if direct {
                self.game_input.controls_open = true;
            }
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
                self.hotseat_action(super::super::hotseat::HotseatAction::ActivateCheat(
                    code.raw(),
                ));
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
