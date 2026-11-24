use crate::{Id, Pos2, Rect, Vec2, pos2, vec2};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::BitOr;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ViewportId(pub Id);
impl ViewportId {
    pub const ROOT: Self = Self(Id::NULL);
}
#[derive(Clone, Debug, Default)]
pub struct ViewportInfo {
    pub native_pixels_per_point: Option<f32>,
    pub focused: Option<bool>,
    pub minimized: Option<bool>,
    pub visible: Option<bool>,
    pub occluded: Option<bool>,
}
impl ViewportInfo {
    pub fn visible(&self) -> Option<bool> {
        self.visible
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub mac_cmd: bool,
    pub command: bool,
}
impl Modifiers {
    pub const NONE: Self = Self {
        alt: false,
        ctrl: false,
        shift: false,
        mac_cmd: false,
        command: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub fn is_none(self) -> bool {
        self == Self::NONE
    }
    pub fn any(self) -> bool {
        !self.is_none()
    }
    pub fn matches_logically(self, pattern: Self) -> bool {
        self.alt == pattern.alt
            && self.shift == pattern.shift
            && (!pattern.ctrl || self.ctrl)
            && (!pattern.command || self.command)
            && (!pattern.mac_cmd || self.mac_cmd)
            && (pattern.ctrl
                || pattern.command
                || pattern.mac_cmd
                || !(self.ctrl || self.command || self.mac_cmd))
    }
}
impl BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self {
            alt: self.alt || rhs.alt,
            ctrl: self.ctrl || rhs.ctrl,
            shift: self.shift || rhs.shift,
            mac_cmd: self.mac_cmd || rhs.mac_cmd,
            command: self.command || rhs.command,
        }
    }
}
/// Declares `Key`, its `ALL` table and canonical `name()` from one list. A
/// variant spelled differently from its name gives the name after `=`.
macro_rules! keys {
    ($($key:ident $(= $name:literal)?),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub enum Key {
            $($key),*
        }
        impl Key {
            pub const ALL: &'static [Self] = &[$(Self::$key),*];
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$key => keys!(@name $key $($name)?)),*
                }
            }
        }
    };
    (@name $key:ident $name:literal) => { $name };
    (@name $key:ident) => { stringify!($key) };
}
keys! {
    ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Escape, Tab, Backspace, Enter, Space, Insert,
    Delete, Home, End, PageUp, PageDown, Copy, Cut, Paste, Colon, Comma, Backslash, Slash, Pipe,
    Questionmark, OpenBracket, CloseBracket, Backtick, Minus, Period, Plus, Equals, Semicolon,
    Quote, Num0 = "0", Num1 = "1", Num2 = "2", Num3 = "3", Num4 = "4", Num5 = "5", Num6 = "6",
    Num7 = "7", Num8 = "8", Num9 = "9", A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S,
    T, U, V, W, X, Y, Z, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16,
    F17, F18, F19, F20,
}
impl Key {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|key| key.name().eq_ignore_ascii_case(name))
            .or(match name {
                "Left" => Some(Self::ArrowLeft),
                "Right" => Some(Self::ArrowRight),
                "Up" => Some(Self::ArrowUp),
                "Down" => Some(Self::ArrowDown),
                "Return" => Some(Self::Enter),
                ":" => Some(Self::Colon),
                "," => Some(Self::Comma),
                "\\" => Some(Self::Backslash),
                "/" => Some(Self::Slash),
                "|" => Some(Self::Pipe),
                "?" => Some(Self::Questionmark),
                "[" => Some(Self::OpenBracket),
                "]" => Some(Self::CloseBracket),
                "`" => Some(Self::Backtick),
                "-" => Some(Self::Minus),
                "." => Some(Self::Period),
                "+" => Some(Self::Plus),
                "=" => Some(Self::Equals),
                ";" => Some(Self::Semicolon),
                "'" => Some(Self::Quote),
                _ => None,
            })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Extra1,
    Extra2,
}
impl PointerButton {
    const fn bit(self) -> u8 {
        match self {
            Self::Primary => 1 << 0,
            Self::Secondary => 1 << 1,
            Self::Middle => 1 << 2,
            Self::Extra1 => 1 << 3,
            Self::Extra2 => 1 << 4,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
    Cancel,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseWheelUnit {
    Point,
    Line,
    Page,
}
#[derive(Clone, Debug)]
pub enum ImeEvent {
    Enabled,
    Preedit {
        text: String,
        active_range_chars: Option<std::ops::Range<usize>>,
    },
    Commit(String),
    Disabled,
}
#[derive(Clone, Debug)]
pub enum Event {
    Copy,
    Cut,
    Paste(String),
    Text(String),
    Key {
        key: Key,
        physical_key: Option<Key>,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
    },
    ModifiersChanged(Modifiers),
    PointerMoved(Pos2),
    PointerGone,
    /// The mouse's own relative motion in device units (about one per screen
    /// pixel), reported even while the pointer is held at a window edge.
    MouseMotion(Vec2),
    PointerButton {
        pos: Pos2,
        button: PointerButton,
        pressed: bool,
        modifiers: Modifiers,
    },
    MouseWheel {
        unit: MouseWheelUnit,
        delta: Vec2,
        modifiers: Modifiers,
        phase: TouchPhase,
    },
    WindowFocused(bool),
    Ime(ImeEvent),
    AccessKitActionRequest(crate::accesskit::ActionRequest),
}
/// Outcome of a `ViewportCommand::PickFile` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDialogResult {
    Chosen(std::path::PathBuf),
    Cancelled,
}
#[derive(Clone, Debug)]
pub struct RawInput {
    pub viewport_id: ViewportId,
    pub viewports: BTreeMap<ViewportId, ViewportInfo>,
    pub screen_rect: Option<Rect>,
    pub max_texture_side: Option<usize>,
    pub time: Option<f64>,
    pub predicted_dt: f32,
    pub modifiers: Modifiers,
    pub events: Vec<Event>,
    pub focused: bool,
    pub file_dialog: Option<FileDialogResult>,
}
impl Default for RawInput {
    fn default() -> Self {
        Self {
            viewport_id: ViewportId::ROOT,
            viewports: [(ViewportId::ROOT, ViewportInfo::default())].into(),
            screen_rect: None,
            max_texture_side: None,
            time: None,
            predicted_dt: 1.0 / 60.0,
            modifiers: Modifiers::NONE,
            events: Vec::new(),
            focused: true,
            file_dialog: None,
        }
    }
}
impl RawInput {
    pub fn take(&mut self) -> Self {
        let mut next = self.clone();
        next.events = std::mem::take(&mut self.events);
        next.file_dialog = self.file_dialog.take();
        next
    }
    pub fn viewport(&self) -> &ViewportInfo {
        self.viewports.get(&self.viewport_id).unwrap_or_else(|| {
            self.viewports
                .get(&ViewportId::ROOT)
                .expect("root viewport")
        })
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct PointerState {
    pub pos: Option<Pos2>,
    pub previous_pos: Option<Pos2>,
    down: u8,
    pressed: u8,
    released: u8,
    /// This frame's summed `Event::MouseMotion`.
    pub motion: Vec2,
}
impl PointerState {
    pub(crate) fn clear_transient(&mut self) {
        self.pressed = 0;
        self.released = 0;
    }
    pub fn hover_pos(&self) -> Option<Pos2> {
        self.pos
    }
    pub fn interact_pos(&self) -> Option<Pos2> {
        self.pos
    }
    pub fn delta(&self) -> Vec2 {
        self.pos
            .zip(self.previous_pos)
            .map_or(Vec2::ZERO, |(a, b)| a - b)
    }
    pub fn any_down(&self) -> bool {
        self.down != 0
    }
    pub fn any_released(&self) -> bool {
        self.released != 0
    }
    pub fn any_click(&self) -> bool {
        self.any_released()
    }
    pub fn button_down(&self, button: PointerButton) -> bool {
        self.down & button.bit() != 0
    }
    pub fn button_pressed(&self, button: PointerButton) -> bool {
        self.pressed & button.bit() != 0
    }
    pub fn button_released(&self, button: PointerButton) -> bool {
        self.released & button.bit() != 0
    }
    pub fn primary_down(&self) -> bool {
        self.button_down(PointerButton::Primary)
    }
    pub fn primary_clicked(&self) -> bool {
        self.button_released(PointerButton::Primary)
    }
    pub fn secondary_clicked(&self) -> bool {
        self.button_released(PointerButton::Secondary)
    }
}
#[derive(Clone, Debug)]
pub struct InputState {
    pub raw: RawInput,
    pub events: Vec<Event>,
    pub modifiers: Modifiers,
    pub pointer: PointerState,
    pub keys_down: BTreeSet<Key>,
    pub smooth_scroll_delta: Vec2,
    pub raw_scroll_delta: Vec2,
    pub focused: bool,
    pub time: f64,
    pub predicted_dt: f32,
    pub max_texture_side: usize,
    pub screen_rect: Rect,
    /// A native file dialog closed this frame.
    pub file_dialog: Option<FileDialogResult>,
}
impl Default for InputState {
    fn default() -> Self {
        Self {
            raw: RawInput::default(),
            events: Vec::new(),
            modifiers: Modifiers::NONE,
            pointer: PointerState::default(),
            keys_down: BTreeSet::new(),
            smooth_scroll_delta: Vec2::ZERO,
            raw_scroll_delta: Vec2::ZERO,
            focused: true,
            time: 0.0,
            predicted_dt: 1.0 / 60.0,
            max_texture_side: 16384,
            // Unspecified headless viewports allow unconstrained widget layout.
            // The native host supplies its actual screen rectangle each frame.
            screen_rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(10000.0, 10000.0)),
            file_dialog: None,
        }
    }
}
impl InputState {
    pub fn begin_frame(&mut self, raw: RawInput) {
        self.pointer.previous_pos = self.pointer.pos;
        self.pointer.clear_transient();
        self.pointer.motion = Vec2::ZERO;
        self.modifiers = raw.modifiers;
        self.focused = raw.focused;
        self.events = raw.events.clone();
        self.file_dialog = raw.file_dialog.clone();
        self.smooth_scroll_delta = Vec2::ZERO;
        self.raw_scroll_delta = Vec2::ZERO;
        self.predicted_dt = raw.predicted_dt;
        self.time = raw.time.unwrap_or(self.time + f64::from(raw.predicted_dt));
        if let Some(rect) = raw.screen_rect {
            self.screen_rect = rect;
        }
        if let Some(max) = raw.max_texture_side {
            self.max_texture_side = max;
        }
        for event in &self.events {
            match event {
                Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } => {
                    self.modifiers = *modifiers;
                    if *pressed {
                        self.keys_down.insert(*key);
                    } else {
                        self.keys_down.remove(key);
                    }
                }
                Event::ModifiersChanged(modifiers) => self.modifiers = *modifiers,
                Event::PointerMoved(pos) => self.pointer.pos = Some(*pos),
                Event::PointerGone => self.pointer.pos = None,
                Event::MouseMotion(delta) => self.pointer.motion += *delta,
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } => {
                    self.pointer.pos = Some(*pos);
                    self.modifiers = *modifiers;
                    if *pressed {
                        self.pointer.down |= button.bit();
                        self.pointer.pressed |= button.bit();
                    } else {
                        self.pointer.down &= !button.bit();
                        self.pointer.released |= button.bit();
                    }
                }
                Event::MouseWheel { unit, delta, .. } => {
                    let multiplier = match unit {
                        MouseWheelUnit::Point => 1.0,
                        MouseWheelUnit::Line => 24.0,
                        MouseWheelUnit::Page => self.screen_rect.height(),
                    };
                    self.raw_scroll_delta += *delta * multiplier;
                    self.smooth_scroll_delta += *delta * multiplier;
                }
                Event::WindowFocused(focused) => {
                    self.focused = *focused;
                    if !focused {
                        self.keys_down.clear();
                        self.pointer.down = 0;
                    }
                }
                _ => {}
            }
        }
        if !self.focused {
            self.keys_down.clear();
            self.pointer.down = 0;
        }
        self.raw = raw;
    }
    pub fn key_down(&self, key: Key) -> bool {
        self.keys_down.contains(&key)
    }
    pub fn key_pressed(&self, key: Key) -> bool {
        self.events
            .iter()
            .any(|event| matches!(event, Event::Key { key:k, pressed:true, .. } if *k == key))
    }
    pub fn consume_key(&mut self, modifiers: Modifiers, key: Key) -> bool {
        self.count_and_consume_key(modifiers, key) > 0
    }
    pub fn count_and_consume_key(&mut self, modifiers: Modifiers, key: Key) -> usize {
        let mut count = 0;
        self.events.retain(|event| { let take = matches!(event, Event::Key { key:k,pressed:true,modifiers:m,.. } if *k==key && m.matches_logically(modifiers)); count += usize::from(take); !take });
        count
    }
    pub fn viewport(&self) -> &ViewportInfo {
        self.raw.viewport()
    }
    pub fn screen_rect(&self) -> Rect {
        self.screen_rect
    }
    pub fn content_rect(&self) -> Rect {
        self.screen_rect
    }
    pub fn has_accesskit_action_request(&self, id: Id, action: crate::accesskit::Action) -> bool {
        self.events.iter().any(|event| matches!(event, Event::AccessKitActionRequest(request) if request.target_node == crate::accesskit::NodeId(id.value()) && request.action == action))
    }
    pub fn consume_accesskit_action_requests(
        &mut self,
        id: Id,
        mut consume: impl FnMut(&crate::accesskit::ActionRequest) -> bool,
    ) {
        self.events.retain(|event| !matches!(event, Event::AccessKitActionRequest(request) if request.target_node == crate::accesskit::NodeId(id.value()) && consume(request)));
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct EventFilter {
    pub tab: bool,
    pub horizontal_arrows: bool,
    pub vertical_arrows: bool,
    pub escape: bool,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusDirection {
    #[default]
    None,
    Next,
    Previous,
    Up,
    Down,
    Left,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unspecified_viewport_retains_the_last_explicit_screen_rectangle() {
        let mut input = InputState::default();
        let actual = Rect::from_min_size(pos2(10.0, 20.0), vec2(960.0, 600.0));
        input.begin_frame(RawInput {
            screen_rect: Some(actual),
            ..RawInput::default()
        });
        assert_eq!(input.screen_rect(), actual);
        input.begin_frame(RawInput::default());
        assert_eq!(input.screen_rect(), actual);
    }
    #[test]
    fn canonical_key_names_roundtrip_without_control_record_delimiters() {
        for key in Key::ALL {
            let name = key.name();
            assert_eq!(Key::from_name(name), Some(*key));
            assert!(
                !name
                    .chars()
                    .any(|character| matches!(character, ',' | '\n' | '\r')),
                "{key:?}: {name:?}"
            );
        }
        assert_eq!(Key::Comma.name(), "Comma");
    }
    #[test]
    fn native_punctuation_characters_resolve_to_canonical_keys() {
        for (symbol, key) in [
            (":", Key::Colon),
            (",", Key::Comma),
            ("\\", Key::Backslash),
            ("/", Key::Slash),
            ("|", Key::Pipe),
            ("?", Key::Questionmark),
            ("[", Key::OpenBracket),
            ("]", Key::CloseBracket),
            ("`", Key::Backtick),
            ("-", Key::Minus),
            (".", Key::Period),
            ("+", Key::Plus),
            ("=", Key::Equals),
            (";", Key::Semicolon),
            ("'", Key::Quote),
        ] {
            assert_eq!(Key::from_name(symbol), Some(key));
            assert_ne!(key.name(), symbol);
        }
    }
    #[test]
    fn focus_loss_and_regain_between_redraws_retire_old_held_gestures() {
        let mut input = InputState::default();
        input.keys_down.insert(Key::Space);
        input.pointer.down |= PointerButton::Primary.bit();
        input.begin_frame(RawInput {
            events: vec![Event::WindowFocused(false), Event::WindowFocused(true)],
            ..RawInput::default()
        });
        assert!(input.focused);
        assert!(!input.key_down(Key::Space));
        assert!(!input.pointer.any_down());
    }
    #[test]
    fn mouse_motion_sums_within_one_frame_only() {
        let mut input = InputState::default();
        input.begin_frame(RawInput {
            events: vec![
                Event::MouseMotion(vec2(3.0, -1.0)),
                Event::MouseMotion(vec2(4.0, -2.0)),
            ],
            ..RawInput::default()
        });
        assert_eq!(input.pointer.motion, vec2(7.0, -3.0));
        // Relative motion never moves the pointer position.
        assert_eq!(input.pointer.pos, None);
        input.begin_frame(RawInput::default());
        assert_eq!(input.pointer.motion, Vec2::ZERO);
    }
    #[test]
    fn holds_keys_across_frames_and_clears_on_focus_loss() {
        let mut input = InputState::default();
        input.begin_frame(RawInput {
            events: vec![Event::Key {
                key: Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        });
        assert!(input.key_down(Key::ArrowLeft));
        assert!(input.consume_key(Modifiers::NONE, Key::ArrowLeft));
        assert!(!input.key_pressed(Key::ArrowLeft));
        input.begin_frame(RawInput::default());
        assert!(input.key_down(Key::ArrowLeft));
        input.begin_frame(RawInput {
            focused: false,
            ..RawInput::default()
        });
        assert!(!input.key_down(Key::ArrowLeft));
    }
}
