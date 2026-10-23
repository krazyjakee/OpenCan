use w2_platform::controller::GameButton;
use w2_ui::{Key, PointerButton};

pub use w2_replay::Control;

pub fn control_label(control: Control) -> &'static str {
    match control {
        Control::WalkLeft => "Walk left",
        Control::WalkRight => "Walk right",
        Control::Jump => "Jump",
        Control::Backflip => "Vertical jump / backflip",
        Control::AimUp => "Aim up",
        Control::AimDown => "Aim down",
        Control::PreviousWeapon => "Previous weapon",
        Control::NextWeapon => "Next weapon",
        Control::Fuse => "Change fuse",
        Control::Fire => "Charge / fire",
        Control::Skip => "Skip turn",
        Control::Pause => "Pause",
        Control::LowBounce => "Low bounce",
        Control::HighBounce => "High bounce",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Key(Key),
    Mouse(PointerButton),
    Pad(GameButton),
}

/// Pointer play beyond button bindings. The classic preset turns all of it
/// off; the modern preset turns all of it on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MousePlay {
    /// The crosshair follows the pointer.
    pub aim: bool,
    /// The wheel selects the next worm when the rules allow it.
    pub wheel_worm: bool,
    /// The pointer at a screen edge moves the camera; dragging no longer does.
    pub edge_pan: bool,
}

impl MousePlay {
    pub const ON: Self = Self {
        aim: true,
        wheel_worm: true,
        edge_pan: true,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub classic: bool,
    pub shortcuts: super::ShortcutBindings,
    pub keys: [Key; 14],
    pub pads: [GameButton; 14],
    ///The original twelve defaults retain their buttons; new actions begin
    ///unbound on controllers until another binding is cleared in Settings.
    pub pad_enabled: [bool; 14],
    pub mouse: [Option<PointerButton>; 14],
    /// A second key per action, so arrows and WASD can share one layout.
    pub alt_keys: [Option<Key>; 14],
    pub mouse_play: MousePlay,
}

impl Default for Bindings {
    fn default() -> Self {
        Self::modern()
    }
}

impl Bindings {
    /// The layout before the classic and modern presets were merged. Saved
    /// controls from older versions decode on top of it.
    pub(super) fn legacy() -> Self {
        Self {
            classic: false,
            shortcuts: super::ShortcutBindings::default(),
            keys: [
                Key::A,
                Key::D,
                Key::W,
                Key::S,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::Q,
                Key::E,
                Key::F,
                Key::Space,
                Key::X,
                Key::P,
                Key::Minus,
                Key::Plus,
            ],
            pads: [
                GameButton::Left,
                GameButton::Right,
                GameButton::South,
                GameButton::East,
                GameButton::Up,
                GameButton::Down,
                GameButton::LeftShoulder,
                GameButton::RightShoulder,
                GameButton::LeftTrigger,
                GameButton::RightTrigger,
                GameButton::North,
                GameButton::Start,
                GameButton::West,
                GameButton::West,
            ],
            pad_enabled: [
                true, true, true, true, true, true, true, true, true, true, true, true, false,
                false,
            ],
            mouse: [
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(PointerButton::Secondary),
                Some(PointerButton::Middle),
                Some(PointerButton::Primary),
                None,
                None,
                None,
                None,
            ],
            alt_keys: [None; 14],
            mouse_play: MousePlay::default(),
        }
    }

    pub fn classic() -> Self {
        //Classic primary click chooses a target or a palette entry. Space
        //owns firing; right click opens the weapon panel instead of cycling.
        let mut bindings = Self {
            classic: true,
            shortcuts: super::ShortcutBindings::classic(),
            mouse: [None; 14],
            ..Self::legacy()
        };
        super::shortcuts::classic_keys(&mut bindings.keys);
        bindings
    }

    /// The classic keyboard with WASD beside the arrows, Space to jump, and
    /// the mouse to aim, fire, pick worms and move the camera. Targeted
    /// weapons still take a left click on the map. Z fires from the keyboard.
    pub fn modern() -> Self {
        let mut bindings = Self::classic();
        bindings.keys[Control::Fire as usize] = Key::Z;
        for (control, key) in [
            (Control::WalkLeft, Key::A),
            (Control::WalkRight, Key::D),
            (Control::Jump, Key::Space),
            (Control::Backflip, Key::S),
        ] {
            bindings.alt_keys[control as usize] = Some(key);
        }
        bindings.mouse[Control::Fire as usize] = Some(PointerButton::Primary);
        bindings.mouse[Control::Fuse as usize] = Some(PointerButton::Middle);
        bindings.mouse_play = MousePlay::ON;
        bindings
    }

    pub fn shortcut(&self, binding: Binding) -> Option<super::Shortcut> {
        self.shortcuts.lookup(binding)
    }

    pub fn bind_shortcut(
        &mut self,
        shortcut: super::Shortcut,
        binding: Binding,
    ) -> Result<(), &'static str> {
        if self.lookup(binding).is_some() {
            return Err("That input is assigned to a gameplay control.");
        }
        self.shortcuts.bind(shortcut, binding)
    }

    pub fn lookup(&self, binding: Binding) -> Option<Control> {
        Control::ALL.into_iter().find(|control| match binding {
            Binding::Key(key) => {
                self.keys[*control as usize] == key || self.alt_keys[*control as usize] == Some(key)
            }
            Binding::Mouse(button) => self.mouse[*control as usize] == Some(button),
            Binding::Pad(button) => {
                self.pad_enabled[*control as usize] && self.pads[*control as usize] == button
            }
        })
    }
    pub fn bind(&mut self, control: Control, binding: Binding) -> Result<(), &'static str> {
        if binding == Binding::Pad(GameButton::Select) {
            return Err("Controller Select is reserved for canceling capture.");
        }
        if let Binding::Key(key) = binding
            && (matches!(key, Key::Escape | Key::Tab)
                || (key == Key::Enter && control != Control::Jump))
        {
            return Err("Escape, Tab and Enter are reserved for navigation.");
        }
        if self.lookup(binding).is_some_and(|other| other != control) {
            return Err("That input is assigned to another action.");
        }
        if self.shortcut(binding).is_some() {
            return Err("That input is assigned to a classic shortcut.");
        }
        match binding {
            Binding::Key(key) => self.keys[control as usize] = key,
            Binding::Mouse(button) => self.mouse[control as usize] = Some(button),
            Binding::Pad(button) => {
                self.pads[control as usize] = button;
                self.pad_enabled[control as usize] = true;
            }
        }
        Ok(())
    }
    /// Set an action's second key, under the same rules as its first.
    pub fn bind_alt_key(&mut self, control: Control, key: Key) -> Result<(), &'static str> {
        let primary = self.keys[control as usize];
        self.bind(control, Binding::Key(key))?;
        self.keys[control as usize] = primary;
        self.alt_keys[control as usize] = Some(key);
        Ok(())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut copy = self.clone();
        for control in Control::ALL {
            copy.bind(control, Binding::Key(self.keys[control as usize]))?;
            if let Some(key) = self.alt_keys[control as usize] {
                copy.bind_alt_key(control, key)?;
            }
            if self.pad_enabled[control as usize] {
                copy.bind(control, Binding::Pad(self.pads[control as usize]))?;
            }
            if let Some(button) = self.mouse[control as usize] {
                copy.bind(control, Binding::Mouse(button))?;
            }
        }
        for shortcut in super::Shortcut::ALL {
            for binding in self.shortcuts.bindings(shortcut) {
                copy.bind_shortcut(shortcut, binding)?;
            }
        }
        Ok(())
    }
}
