//! One focus model for mouse, keyboard and controller.
//!
//! Widgets register a rectangle every frame. Directions move focus to the
//! nearest item ahead (distance along the axis plus three times the drift
//! across it, zero drift when the boxes overlap on that axis), using the
//! rectangles from the previous frame. Hover focuses, click and Enter
//! activate. A modal draws its items in a higher scope, and only the top
//! scope can be reached.

use std::collections::HashMap;
use w2_ui as ui;
use w2_ui::{Id, Key, Modifiers, Pos2, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// The device the player used last; prompts and the cursor follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Device {
    #[default]
    Keyboard,
    Mouse,
    Xbox,
    PlayStation,
}

impl Device {
    /// The prompt set for a pad; pads without their own set use Xbox's.
    pub fn pad(kind: w2_platform::controller::PadKind) -> Self {
        match kind {
            w2_platform::controller::PadKind::Xbox => Self::Xbox,
            w2_platform::controller::PadKind::PlayStation => Self::PlayStation,
        }
    }

    pub fn is_pad(self) -> bool {
        matches!(self, Self::Xbox | Self::PlayStation)
    }
}

/// What the player asked for this frame, after focus movement.
#[derive(Clone, Copy, Debug, Default)]
pub struct Actions {
    pub dir: Option<Dir>,
    pub activate: bool,
    pub back: bool,
    /// X / West: the screen's context action.
    pub alt: bool,
    /// F1 / North / Menu: start.
    pub menu: bool,
    pub tab_prev: bool,
    pub tab_next: bool,
    /// Any key or button press (the title screen's "press any button").
    pub any: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    /// Left/right change the value instead of moving focus.
    Adjust,
    /// A text field: typing keys belong to it while it has keyboard focus.
    Text,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    id: Id,
    rect: Rect,
    scope: u32,
    kind: Kind,
}

/// The outcome of registering one item.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemState {
    pub focused: bool,
    pub hovered: bool,
    /// Click, or Enter/South while focused.
    pub activated: bool,
    /// −1/+1 from Left/Right on a focused `Adjust` item, or the wheel.
    pub step: i32,
    /// The item became focused this frame.
    pub gained: bool,
    /// Where a click landed, relative to the item (0..1), if clicked.
    pub click_at: Option<(f32, f32)>,
    pub enabled: bool,
}

#[derive(Default)]
pub struct Nav {
    focus: Option<Id>,
    gained: Option<Id>,
    items: Vec<Item>,
    previous: Vec<Item>,
    scope: u32,
    top_scope: u32,
    remembered: HashMap<u32, Id>,
    /// Autofocus asked for during the last frame, the first per scope.
    preferred: HashMap<u32, Id>,
    /// The same, being collected this frame.
    preferring: HashMap<u32, Id>,
    pub actions: Actions,
    pub device: Device,
    pointer_moved: bool,
    last_pointer: Option<Pos2>,
    /// Text field holding keyboard focus last frame.
    typing: Option<Id>,
    /// Focus moved this frame (for the move sound).
    pub moved: bool,
    /// Ask the next `begin` to report the pad as the last device.
    pad_activity: Option<Device>,
}

const KEY_EVENTS: [Key; 18] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Enter,
    Key::Space,
    Key::Escape,
    Key::Backspace,
    Key::W,
    Key::A,
    Key::S,
    Key::D,
    Key::Q,
    Key::E,
    Key::X,
    Key::F1,
    Key::Tab,
    Key::Home,
];

impl Nav {
    /// The pad was used: prompts switch to its glyphs.
    pub fn note_pad(&mut self, device: Device) {
        self.pad_activity = Some(device);
    }

    pub fn focused(&self) -> Option<Id> {
        self.focus
    }

    pub fn typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Focus `id` now (opening a screen, restoring after a modal).
    pub fn set_focus(&mut self, id: Id) {
        if self.focus != Some(id) {
            self.gained = Some(id);
        }
        self.focus = Some(id);
    }

    /// Prefer `id` when the scope has no remembered focus (autofocus).
    pub fn prefer(&mut self, id: Id) {
        self.preferring.entry(self.scope).or_insert(id);
    }

    /// Forget every remembered focus (a new screen).
    pub fn reset(&mut self) {
        self.remembered.clear();
        self.focus = None;
        self.preferred.clear();
    }

    /// Read input and move focus. Call once per frame before any item.
    pub fn begin(&mut self, ctx: &ui::Context) {
        self.previous = std::mem::take(&mut self.items);
        self.preferred = std::mem::take(&mut self.preferring);
        self.top_scope = self
            .previous
            .iter()
            .map(|item| item.scope)
            .max()
            .unwrap_or(0);
        self.scope = 0;
        self.moved = false;
        self.gained = None;
        self.typing = ctx.memory(|memory| memory.focused()).filter(|id| {
            self.previous
                .iter()
                .any(|item| item.id == *id && item.kind == Kind::Text)
        });
        let typing = self.typing.is_some();
        let mut actions = Actions::default();
        let mut keyboard = false;
        ctx.input_mut(|input| {
            let pointer = input.pointer.hover_pos();
            self.pointer_moved = pointer.is_some()
                && self.last_pointer.is_some_and(|last| pointer.is_some_and(|p| last.distance(p) > 0.5));
            if self.last_pointer.is_none() && pointer.is_some() && input.pointer.delta().length() > 0.0 {
                self.pointer_moved = true;
            }
            self.last_pointer = pointer;
            if self.pointer_moved || input.pointer.any_click() {
                self.device = Device::Mouse;
            }
            if input.pointer.secondary_clicked() && !typing {
                actions.back = true;
            }
            let pressed = |input: &ui::InputState, key: Key| {
                input.events.iter().any(|event| {
                    matches!(event, ui::Event::Key { key: k, pressed: true, modifiers, .. }
                        if *k == key && !modifiers.ctrl && !modifiers.alt && !modifiers.command)
                })
            };
            for key in KEY_EVENTS {
                if !pressed(input, key) {
                    continue;
                }
                let shift = input.modifiers.shift;
                let letters = matches!(key, Key::W | Key::A | Key::S | Key::D | Key::Q | Key::E | Key::X | Key::Space | Key::Backspace | Key::Home);
                if typing && (letters || matches!(key, Key::ArrowLeft | Key::ArrowRight)) {
                    continue;
                }
                keyboard = true;
                actions.any = true;
                match key {
                    Key::ArrowUp | Key::W => actions.dir = Some(Dir::Up),
                    Key::ArrowDown | Key::S => actions.dir = Some(Dir::Down),
                    Key::ArrowLeft | Key::A => actions.dir = Some(Dir::Left),
                    Key::ArrowRight | Key::D => actions.dir = Some(Dir::Right),
                    Key::Enter if typing => actions.dir = Some(Dir::Down),
                    Key::Enter | Key::Space => actions.activate = true,
                    Key::Escape | Key::Backspace => actions.back = true,
                    Key::Q => actions.tab_prev = true,
                    Key::E => actions.tab_next = true,
                    Key::X => actions.alt = true,
                    Key::F1 => actions.menu = true,
                    Key::Tab => {
                        actions.dir = Some(if shift { Dir::Up } else { Dir::Down });
                    }
                    _ => {}
                }
                // The menu owns these keys; w2-ui's own focus never sees them.
                input.consume_key(Modifiers::NONE, key);
                input.consume_key(Modifiers::SHIFT, key);
            }
            if !typing
                && input.events.iter().any(|event| {
                    matches!(event, ui::Event::Key { pressed: true, key, .. } if !KEY_EVENTS.contains(key))
                })
            {
                actions.any = true;
            }
        });
        if let Some(device) = self.pad_activity.take() {
            self.device = device;
        } else if keyboard {
            self.device = Device::Keyboard;
        }
        if typing && actions.back {
            // Esc leaves the field first.
            if let Some(id) = self.typing {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
            actions.back = false;
        }
        self.actions = actions;

        let candidates: Vec<Item> = self
            .previous
            .iter()
            .copied()
            .filter(|item| item.scope == self.top_scope)
            .collect();
        let current = self
            .focus
            .and_then(|id| candidates.iter().find(|item| item.id == id).copied());
        if current.is_none() && !candidates.is_empty() {
            let pick = self
                .remembered
                .get(&self.top_scope)
                .copied()
                .filter(|id| candidates.iter().any(|item| item.id == *id))
                .or(self
                    .preferred
                    .get(&self.top_scope)
                    .copied()
                    .filter(|id| candidates.iter().any(|item| item.id == *id)))
                .unwrap_or(candidates[0].id);
            self.set_focus(pick);
        }
        if let (Some(dir), Some(current)) = (self.actions.dir, current) {
            let horizontal = matches!(dir, Dir::Left | Dir::Right);
            if !(horizontal && current.kind == Kind::Adjust) {
                if let Some(next) = nearest(&candidates, current, dir) {
                    self.set_focus(next);
                    self.moved = true;
                }
                if current.kind == Kind::Text {
                    ctx.memory_mut(|memory| memory.surrender_focus(current.id));
                }
            }
        }
        if let Some(focus) = self.focus {
            self.remembered.insert(self.top_scope, focus);
        }
    }

    /// Items registered until `leave_scope` belong to a scope above the
    /// current one (a modal over its screen).
    pub fn enter_scope(&mut self) {
        self.scope += 1;
    }

    pub fn leave_scope(&mut self) {
        self.scope = self.scope.saturating_sub(1);
    }

    /// Whether items in the current scope can be reached this frame.
    pub fn live(&self) -> bool {
        self.scope >= self.top_scope
    }

    /// Register an item and report its state.
    pub fn item(
        &mut self,
        ui: &ui::Ui,
        id: Id,
        rect: Rect,
        kind: Kind,
        enabled: bool,
    ) -> ItemState {
        self.items.push(Item {
            id,
            rect,
            scope: self.scope,
            kind,
        });
        let live = self.live();
        let response = ui.interact(rect, id, ui::Sense::click());
        let mut state = ItemState {
            enabled,
            ..ItemState::default()
        };
        if !live {
            return state;
        }
        state.hovered = response.hovered();
        if state.hovered && self.pointer_moved && self.focus != Some(id) {
            self.set_focus(id);
            self.moved = true;
        }
        if response.clicked() && self.focus != Some(id) {
            self.set_focus(id);
        }
        state.focused = self.focus == Some(id);
        state.gained = self.gained == Some(id);
        if response.clicked() {
            state.activated = enabled;
            state.click_at = ui.input(|input| input.pointer.interact_pos()).map(|pos| {
                (
                    (pos.x - rect.left()) / rect.width().max(1.0),
                    (pos.y - rect.top()) / rect.height().max(1.0),
                )
            });
        }
        if state.focused && self.actions.activate && kind != Kind::Text {
            state.activated = enabled;
        }
        if state.focused && kind == Kind::Adjust && enabled {
            match self.actions.dir {
                Some(Dir::Left) => state.step = -1,
                Some(Dir::Right) => state.step = 1,
                _ => {}
            }
        }
        if state.hovered && kind == Kind::Adjust && enabled {
            let wheel = ui.input(|input| input.raw_scroll_delta.y);
            if wheel > 0.5 {
                state.step = 1;
            } else if wheel < -0.5 {
                state.step = -1;
            }
        }
        state
    }
}

/// The nearest candidate ahead of `from` in `dir`.
fn nearest(candidates: &[Item], from: Item, dir: Dir) -> Option<Id> {
    let a = from.rect;
    candidates
        .iter()
        .filter(|item| item.id != from.id)
        .filter_map(|item| {
            let b = item.rect;
            let (along, drift) = match dir {
                Dir::Up | Dir::Down => {
                    let along = if dir == Dir::Down {
                        b.center().y - a.center().y
                    } else {
                        a.center().y - b.center().y
                    };
                    let overlap = a.left() < b.right() && b.left() < a.right();
                    (
                        along,
                        if overlap {
                            0.0
                        } else {
                            (b.center().x - a.center().x).abs()
                        },
                    )
                }
                Dir::Left | Dir::Right => {
                    let along = if dir == Dir::Right {
                        b.center().x - a.center().x
                    } else {
                        a.center().x - b.center().x
                    };
                    let overlap = a.top() < b.bottom() && b.top() < a.bottom();
                    (
                        along,
                        if overlap {
                            0.0
                        } else {
                            (b.center().y - a.center().y).abs()
                        },
                    )
                }
            };
            (along > 4.0).then_some((along + drift * 3.0, item.id))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use w2_ui::{pos2, vec2};

    fn item(n: u64, x: f32, y: f32) -> Item {
        Item {
            id: Id::new(n),
            rect: Rect::from_min_size(pos2(x, y), vec2(10.0, 10.0)),
            scope: 0,
            kind: Kind::Button,
        }
    }

    #[test]
    fn prefers_aligned_items() {
        let items = [item(0, 0.0, 0.0), item(1, 0.0, 40.0), item(2, 30.0, 25.0)];
        assert_eq!(nearest(&items, items[0], Dir::Down), Some(Id::new(1u64)));
        assert_eq!(nearest(&items, items[0], Dir::Right), Some(Id::new(2u64)));
        assert_eq!(nearest(&items, items[0], Dir::Up), None);
    }
}
