//! Bounded host menu input. No simulation, resource path or audio capability.
//! Buttons are modern UI controls; no original game dispatch IDs are assigned.

use std::collections::VecDeque;

pub const MAX_EVENTS_PER_POLL: usize = 64;
pub const MAX_MENU_ACTIONS: usize = 16;
/// A held direction repeats after 20 UI frames, then every 5 frames: about
/// 400 ms and 100 ms at the 20 ms repaint used while a pad is connected.
pub const REPEAT_DELAY_FRAMES: u16 = 20;
pub const REPEAT_INTERVAL_FRAMES: u16 = 5;

/// Modern host bindings, independent of original simulation dispatch IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameButton {
    Down,
    Up,
    South,
    East,
    Left,
    Right,
    North,
    West,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    Start,
    Select,
}

impl GameButton {
    pub const ALL: [Self; 14] = [
        Self::Down,
        Self::Up,
        Self::South,
        Self::East,
        Self::Left,
        Self::Right,
        Self::North,
        Self::West,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftTrigger,
        Self::RightTrigger,
        Self::Start,
        Self::Select,
    ];

    fn menu(self) -> Option<MenuButton> {
        Some(match self {
            Self::Down => MenuButton::Down,
            Self::Up => MenuButton::Up,
            Self::South => MenuButton::South,
            Self::East => MenuButton::East,
            Self::Left => MenuButton::Left,
            Self::Right => MenuButton::Right,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GamepadEvent {
    Button {
        id: usize,
        button: GameButton,
        pressed: bool,
    },
    Axis {
        id: usize,
        horizontal: bool,
        value: f32,
    },
    Disconnected {
        id: usize,
    },
}

impl GamepadEvent {
    pub fn menu(self) -> Option<PadEvent> {
        Some(match self {
            Self::Button {
                id,
                button,
                pressed,
            } => {
                let button = button.menu()?;
                if pressed {
                    PadEvent::Press { id, button }
                } else {
                    PadEvent::Release { id, button }
                }
            }
            Self::Axis {
                id,
                horizontal: false,
                value,
            } => PadEvent::VerticalAxis { id, value },
            Self::Disconnected { id } => PadEvent::Disconnected { id },
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Next,
    Previous,
    Activate,
    Back,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButton {
    Down,
    Up,
    South,
    East,
    Left,
    Right,
}

impl MenuButton {
    fn directional(self) -> bool {
        matches!(self, Self::Down | Self::Up | Self::Left | Self::Right)
    }
    fn action(self) -> MenuAction {
        match self {
            Self::Down => MenuAction::Next,
            Self::Up => MenuAction::Previous,
            Self::South => MenuAction::Activate,
            Self::East => MenuAction::Back,
            Self::Left => MenuAction::Left,
            Self::Right => MenuAction::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadEvent {
    Press { id: usize, button: MenuButton },
    Release { id: usize, button: MenuButton },
    VerticalAxis { id: usize, value: f32 },
    Disconnected { id: usize },
}

#[derive(Default)]
pub struct MenuController {
    active: Option<usize>,
    held: u8,
    axis: i8,
    pending: VecDeque<MenuAction>,
    /// The held direction and the UI frames it has been held.
    repeat: Option<(MenuAction, u16)>,
}

impl MenuController {
    /// Current navigation device; gameplay adopts it on explicit world focus.
    pub fn active_pad(&self) -> Option<usize> {
        self.active
    }
    pub fn handle(&mut self, event: PadEvent, focused: bool) {
        if !focused {
            self.pending.clear();
            self.repeat = None;
        }
        let id = match event {
            PadEvent::Press { id, .. }
            | PadEvent::Release { id, .. }
            | PadEvent::VerticalAxis { id, .. }
            | PadEvent::Disconnected { id } => id,
        };
        if let PadEvent::Disconnected { .. } = event {
            if self.active == Some(id) {
                *self = Self::default();
            }
            return;
        }
        if self.active.is_none() {
            let claim = matches!(event, PadEvent::Press { .. })
                || matches!(event, PadEvent::VerticalAxis { value, .. } if value.is_finite() && (0.6..=1.0).contains(&value.abs()));
            if !claim {
                return;
            }
            self.active = Some(id);
        }
        if self.active != Some(id) {
            return;
        }
        let action = match event {
            PadEvent::Press { button, .. } => {
                let bit = 1 << button as u8;
                let fresh = self.held & bit == 0;
                self.held |= bit;
                if fresh && button.directional() {
                    self.repeat = Some((button.action(), 0));
                }
                fresh.then(|| button.action())
            }
            PadEvent::Release { button, .. } => {
                self.held &= !(1 << button as u8);
                if self
                    .repeat
                    .is_some_and(|(action, _)| action == button.action())
                {
                    self.repeat = None;
                }
                None
            }
            PadEvent::VerticalAxis { value, .. } => {
                if !value.is_finite() || value.abs() > 1.0 {
                    return;
                }
                let direction = if value >= 0.6 {
                    1
                } else if value <= -0.6 {
                    -1
                } else if value.abs() <= 0.25 {
                    0
                } else {
                    self.axis
                };
                let fresh = direction != self.axis;
                self.axis = direction;
                if fresh {
                    self.repeat = match direction {
                        1 => Some((MenuAction::Previous, 0)),
                        -1 => Some((MenuAction::Next, 0)),
                        _ => None,
                    };
                }
                if fresh && direction != 0 {
                    Some(if direction > 0 {
                        MenuAction::Previous
                    } else {
                        MenuAction::Next
                    })
                } else {
                    None
                }
            }
            PadEvent::Disconnected { .. } => None,
        };
        if focused
            && let Some(action) = action
            && self.pending.len() < MAX_MENU_ACTIONS
        {
            self.pending.push_back(action);
        }
    }

    /// Advance held-direction repeat once per UI frame. A repeat is queued only
    /// when nothing else is pending; Activate and Back never repeat.
    pub fn frame(&mut self, focused: bool) {
        if !focused {
            self.repeat = None;
            return;
        }
        if let Some((action, frames)) = &mut self.repeat {
            *frames = frames.saturating_add(1);
            let due = *frames >= REPEAT_DELAY_FRAMES
                && (*frames - REPEAT_DELAY_FRAMES).is_multiple_of(REPEAT_INTERVAL_FRAMES);
            if due && self.pending.is_empty() {
                self.pending.push_back(*action);
            }
        }
    }

    /// Deliver one action per UI frame so focus settles before later activation.
    /// Unfocused input is drained but never replayed when focus returns.
    pub fn next_action(&mut self, focused: bool) -> Option<MenuAction> {
        if !focused {
            self.pending.clear();
            return None;
        }
        self.pending.pop_front()
    }
}

/// Which button labels a pad carries, for on-screen prompts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadKind {
    /// A/B/X/Y and LB/RB; also the fallback for Nintendo and generic pads.
    #[default]
    Xbox,
    /// ✕ ○ □ △ and L1/R1.
    PlayStation,
}

/// Sony's USB vendor id.
const SONY_VENDOR: u16 = 0x054C;

impl PadKind {
    /// Sony pads by vendor id; licensed third-party PlayStation pads carry
    /// another vendor's id, so their name is checked too.
    pub fn identify(vendor: Option<u16>, name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        let named = ["playstation", "dualshock", "dualsense", "ps3", "ps4", "ps5"]
            .iter()
            .any(|word| name.contains(word));
        if vendor == Some(SONY_VENDOR) || named {
            Self::PlayStation
        } else {
            Self::Xbox
        }
    }
}

pub struct GamepadInput {
    gilrs: gilrs::Gilrs,
    accept_after: std::time::SystemTime,
    focused: bool,
    /// The playing pulse; dropping a gilrs effect stops it, so it is kept
    /// until the next pulse replaces it.
    rumble: Option<gilrs::ff::Effect>,
}

impl GamepadInput {
    pub fn open() -> Result<Self, String> {
        gilrs::Gilrs::new()
            .map(|gilrs| Self {
                gilrs,
                accept_after: std::time::SystemTime::now(),
                focused: false,
                rumble: None,
            })
            .map_err(|error| error.to_string())
    }

    pub fn has_connected_pad(&self) -> bool {
        self.gilrs.gamepads().next().is_some()
    }

    /// The labels on pad `id`; unknown pads use the Xbox set.
    pub fn pad_kind(&self, id: usize) -> PadKind {
        self.gilrs
            .gamepads()
            .find(|(pad, _)| usize::from(*pad) == id)
            .map(|(_, pad)| PadKind::identify(pad.vendor_id(), pad.name()))
            .unwrap_or_default()
    }

    /// Some connected pad accepts force feedback (never on macOS or the web
    /// in gilrs 0.11; Windows needs a pad Windows.Gaming.Input treats as a
    /// gamepad; Linux needs a writable event device).
    pub fn rumble_supported(&self) -> bool {
        self.gilrs.gamepads().any(|(_, pad)| pad.is_ff_supported())
    }

    /// One pulse on pad `id`, both motors at `strength` (0..1). Pads without
    /// force feedback, or that refuse the effect, stay still.
    pub fn rumble(&mut self, id: usize, strength: f32, duration_ms: u32) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks};
        if !strength.is_finite() || strength <= 0.0 || duration_ms == 0 {
            return;
        }
        let Some(pad) = self
            .gilrs
            .gamepads()
            .find(|(pad, gamepad)| usize::from(*pad) == id && gamepad.is_ff_supported())
            .map(|(pad, _)| pad)
        else {
            return;
        };
        let magnitude = (strength.min(1.0) * f32::from(u16::MAX)) as u16;
        let play_for = Ticks::from_ms(duration_ms);
        let scheduling = Replay {
            play_for,
            ..Default::default()
        };
        let mut builder = EffectBuilder::new();
        for kind in [
            BaseEffectType::Strong { magnitude },
            BaseEffectType::Weak { magnitude },
        ] {
            builder.add_effect(BaseEffect {
                kind,
                scheduling,
                ..Default::default()
            });
        }
        let effect = builder
            .repeat(Repeat::For(play_for))
            .gamepads(&[pad])
            .finish(&mut self.gilrs);
        if let Ok(effect) = effect
            && effect.play().is_ok()
        {
            self.rumble = Some(effect);
        }
    }

    pub fn poll(&mut self, router: &mut MenuController, focused: bool) {
        for event in self.poll_events(focused) {
            if let Some(event) = event.menu() {
                router.handle(event, focused);
            }
        }
    }

    /// One bounded native drain; callers route each event to its current owner.
    pub fn poll_events(&mut self, focused: bool) -> Vec<GamepadEvent> {
        use gilrs::{Axis, Button, EventType};
        if !focused || !self.focused {
            self.discard_old_presses();
        }
        self.focused = focused;
        let mut events = Vec::with_capacity(MAX_EVENTS_PER_POLL);
        for _ in 0..MAX_EVENTS_PER_POLL {
            let Some(event) = self.gilrs.next_event() else {
                break;
            };
            // Bounded drains can leave a native backlog across several frames.
            // Old presses/axis changes must not acquire a new input owner.
            // Always retain releases/disconnection for held-state cleanup.
            if event.time <= self.accept_after
                && matches!(
                    event.event,
                    EventType::ButtonPressed(..) | EventType::AxisChanged(..)
                )
            {
                continue;
            }
            let id = usize::from(event.id);
            let button = |button| match button {
                Button::DPadDown => Some(GameButton::Down),
                Button::DPadUp => Some(GameButton::Up),
                Button::South => Some(GameButton::South),
                Button::East => Some(GameButton::East),
                Button::DPadLeft => Some(GameButton::Left),
                Button::DPadRight => Some(GameButton::Right),
                Button::North => Some(GameButton::North),
                Button::West => Some(GameButton::West),
                Button::LeftTrigger => Some(GameButton::LeftShoulder),
                Button::RightTrigger => Some(GameButton::RightShoulder),
                Button::LeftTrigger2 => Some(GameButton::LeftTrigger),
                Button::RightTrigger2 => Some(GameButton::RightTrigger),
                Button::Start => Some(GameButton::Start),
                Button::Select => Some(GameButton::Select),
                _ => None,
            };
            let event = match event.event {
                EventType::ButtonPressed(value, _) => {
                    button(value).map(|button| GamepadEvent::Button {
                        id,
                        button,
                        pressed: true,
                    })
                }
                EventType::ButtonReleased(value, _) => {
                    button(value).map(|button| GamepadEvent::Button {
                        id,
                        button,
                        pressed: false,
                    })
                }
                EventType::AxisChanged(Axis::LeftStickY, value, _) => Some(GamepadEvent::Axis {
                    id,
                    horizontal: false,
                    value,
                }),
                EventType::AxisChanged(Axis::LeftStickX, value, _) => Some(GamepadEvent::Axis {
                    id,
                    horizontal: true,
                    value,
                }),
                EventType::Disconnected => Some(GamepadEvent::Disconnected { id }),
                _ => None,
            };
            if let Some(event) = event {
                events.push(event);
            }
        }
        self.gilrs.inc();
        events
    }

    pub fn discard_old_presses(&mut self) {
        self.accept_after = std::time::SystemTime::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sony_and_playstation_named_pads_get_playstation_labels() {
        assert_eq!(
            PadKind::identify(Some(0x054C), "Wireless Controller"),
            PadKind::PlayStation
        );
        assert_eq!(
            PadKind::identify(Some(0x0F0D), "HORI PS4 Mini Wired Gamepad"),
            PadKind::PlayStation
        );
        assert_eq!(
            PadKind::identify(None, "DualSense Wireless Controller"),
            PadKind::PlayStation
        );
        for (vendor, name) in [
            (Some(0x045E), "Xbox Wireless Controller"),
            (Some(0x057E), "Nintendo Switch Pro Controller"),
            (None, "Generic USB Joystick"),
        ] {
            assert_eq!(PadKind::identify(vendor, name), PadKind::Xbox, "{name}");
        }
    }
    #[test]
    fn normalized_gameplay_buttons_preserve_edges_and_only_menu_inputs_navigate() {
        for button in GameButton::ALL {
            for pressed in [true, false] {
                let event = GamepadEvent::Button {
                    id: 9,
                    button,
                    pressed,
                };
                if let Some(menu) = event.menu() {
                    assert!(matches!(menu, PadEvent::Press { id: 9, .. }) == pressed);
                } else {
                    assert!(!matches!(
                        button,
                        GameButton::Down
                            | GameButton::Up
                            | GameButton::Left
                            | GameButton::Right
                            | GameButton::South
                            | GameButton::East
                    ));
                }
            }
        }
        assert_eq!(
            GamepadEvent::Axis {
                id: 9,
                horizontal: true,
                value: 0.9
            }
            .menu(),
            None
        );
        assert_eq!(
            GamepadEvent::Disconnected { id: 9 }.menu(),
            Some(PadEvent::Disconnected { id: 9 })
        );
    }
    /// Advance `frames` UI frames, collecting the actions delivered.
    fn frames(router: &mut MenuController, frames: u16) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        for _ in 0..frames {
            router.frame(true);
            actions.extend(router.next_action(true));
        }
        actions
    }
    #[test]
    fn held_directions_repeat_after_the_delay_and_stop_on_release() {
        let mut router = MenuController::default();
        router.handle(
            PadEvent::Press {
                id: 4,
                button: MenuButton::Down,
            },
            true,
        );
        assert_eq!(router.next_action(true), Some(MenuAction::Next));
        let held = frames(&mut router, REPEAT_DELAY_FRAMES - 1);
        assert!(held.is_empty(), "no repeat before the delay: {held:?}");
        let repeats = frames(&mut router, 1 + 2 * REPEAT_INTERVAL_FRAMES);
        assert_eq!(repeats, vec![MenuAction::Next; 3]);
        router.handle(
            PadEvent::Release {
                id: 4,
                button: MenuButton::Down,
            },
            true,
        );
        assert!(frames(&mut router, 3 * REPEAT_DELAY_FRAMES).is_empty());
        // A held stick repeats the same way and stops in the dead zone.
        router.handle(PadEvent::VerticalAxis { id: 4, value: 0.9 }, true);
        assert_eq!(router.next_action(true), Some(MenuAction::Previous));
        assert_eq!(
            frames(&mut router, REPEAT_DELAY_FRAMES),
            vec![MenuAction::Previous]
        );
        router.handle(PadEvent::VerticalAxis { id: 4, value: 0.0 }, true);
        assert!(frames(&mut router, 3 * REPEAT_DELAY_FRAMES).is_empty());
    }
    #[test]
    fn activation_never_repeats_and_focus_loss_cancels_a_held_direction() {
        let mut router = MenuController::default();
        router.handle(
            PadEvent::Press {
                id: 4,
                button: MenuButton::South,
            },
            true,
        );
        assert_eq!(router.next_action(true), Some(MenuAction::Activate));
        assert!(frames(&mut router, 3 * REPEAT_DELAY_FRAMES).is_empty());
        router.handle(
            PadEvent::Press {
                id: 4,
                button: MenuButton::Right,
            },
            true,
        );
        assert_eq!(router.next_action(true), Some(MenuAction::Right));
        router.frame(false);
        assert!(frames(&mut router, 3 * REPEAT_DELAY_FRAMES).is_empty());
        // A pending action is delivered before any repeat is queued.
        router.handle(
            PadEvent::Release {
                id: 4,
                button: MenuButton::Right,
            },
            true,
        );
        router.handle(
            PadEvent::Press {
                id: 4,
                button: MenuButton::Left,
            },
            true,
        );
        assert_eq!(frames(&mut router, 1), vec![MenuAction::Left]);
    }
    fn press(router: &mut MenuController, button: MenuButton, focused: bool) {
        router.handle(PadEvent::Press { id: 4, button }, focused);
    }
    fn release(router: &mut MenuController, button: MenuButton) {
        router.handle(PadEvent::Release { id: 4, button }, true);
    }
    #[test]
    fn real_press_edges_queue_once_in_order_until_release() {
        let mut router = MenuController::default();
        for button in [MenuButton::Down, MenuButton::South, MenuButton::East] {
            press(&mut router, button, true);
            press(&mut router, button, true);
        }
        assert_eq!(router.next_action(true), Some(MenuAction::Next));
        assert_eq!(router.next_action(true), Some(MenuAction::Activate));
        assert_eq!(router.next_action(true), Some(MenuAction::Back));
        assert_eq!(router.next_action(true), None);
        release(&mut router, MenuButton::South);
        press(&mut router, MenuButton::South, true);
        assert_eq!(router.next_action(true), Some(MenuAction::Activate));
    }
    #[test]
    fn focus_loss_and_disconnect_drop_pending_actions_without_replaying_held_buttons() {
        let mut router = MenuController::default();
        press(&mut router, MenuButton::South, true);
        assert_eq!(router.next_action(false), None);
        press(&mut router, MenuButton::South, true);
        assert_eq!(router.next_action(true), None);
        release(&mut router, MenuButton::South);
        press(&mut router, MenuButton::South, false);
        assert_eq!(router.next_action(true), None);
        router.handle(PadEvent::Disconnected { id: 4 }, true);
        router.handle(
            PadEvent::Press {
                id: 7,
                button: MenuButton::South,
            },
            true,
        );
        assert_eq!(router.next_action(true), Some(MenuAction::Activate));
    }
    #[test]
    fn axis_hysteresis_ignores_idle_devices_noise_and_nonfinite_values() {
        let mut router = MenuController::default();
        router.handle(PadEvent::VerticalAxis { id: 9, value: 0.0 }, true);
        for value in [f32::NAN, f32::INFINITY, 2.0] {
            router.handle(PadEvent::VerticalAxis { id: 9, value }, true);
        }
        assert_eq!(router.active, None);
        for value in [0.7, 0.9, 0.5, 0.3] {
            router.handle(PadEvent::VerticalAxis { id: 4, value }, true);
        }
        assert_eq!(router.next_action(true), Some(MenuAction::Previous));
        assert_eq!(router.next_action(true), None);
        router.handle(PadEvent::VerticalAxis { id: 4, value: 0.0 }, true);
        router.handle(PadEvent::VerticalAxis { id: 4, value: -0.7 }, true);
        assert_eq!(router.next_action(true), Some(MenuAction::Next));
        router.handle(
            PadEvent::Press {
                id: 9,
                button: MenuButton::South,
            },
            true,
        );
        assert_eq!(router.next_action(true), None);
    }
    #[test]
    fn input_bursts_have_finite_action_storage_and_cannot_survive_focus_loss() {
        let mut router = MenuController::default();
        for _ in 0..100 {
            press(&mut router, MenuButton::Down, true);
            release(&mut router, MenuButton::Down);
        }
        assert_eq!(router.pending.len(), MAX_MENU_ACTIONS);
        router.next_action(false);
        assert_eq!(router.next_action(true), None);
        assert!(router.pending.is_empty());
    }
}
