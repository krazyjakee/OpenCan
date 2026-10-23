//! Hooks for the modern menu's Controls page. It uses the same capture flow,
//! validation and storage as the Settings page, but applies a binding as
//! soon as one is chosen instead of waiting for "Apply game controls".
use super::settings::CaptureKind;
use super::*;

/// A row on the Controls page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Control(Control),
    Shortcut(Shortcut),
}

/// A column on the Controls page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Key,
    AltKey,
    Mouse,
    Pad,
}

impl Column {
    fn kind(self) -> CaptureKind {
        match self {
            Self::Key => CaptureKind::Key,
            Self::AltKey => CaptureKind::AltKey,
            Self::Mouse => CaptureKind::Mouse,
            Self::Pad => CaptureKind::Pad,
        }
    }

    fn from_kind(kind: CaptureKind) -> Self {
        match kind {
            CaptureKind::Key => Self::Key,
            CaptureKind::AltKey => Self::AltKey,
            CaptureKind::Mouse => Self::Mouse,
            CaptureKind::Pad => Self::Pad,
        }
    }
}

impl GameplayInput {
    /// Wait for one input for `target`; `id` must hold the UI focus while
    /// waiting (losing it, Escape or controller Select cancels).
    pub(crate) fn begin_capture(&mut self, target: Target, column: Column, id: ui::Id) {
        if matches!((target, column), (Target::Shortcut(_), Column::AltKey)) {
            self.message = "Shortcuts take one key.".to_owned();
            return;
        }
        self.capture = None;
        self.shortcut_capture = None;
        match target {
            Target::Control(control) => self.capture = Some((control, column.kind(), id)),
            Target::Shortcut(shortcut) => {
                self.shortcut_capture = Some((shortcut, column.kind(), id));
            }
        }
        self.message = String::new();
    }

    /// The row and column waiting for an input, if any.
    pub(crate) fn capturing(&self) -> Option<(Target, Column)> {
        if let Some((control, kind, _)) = self.capture {
            return Some((Target::Control(control), Column::from_kind(kind)));
        }
        self.shortcut_capture
            .map(|(shortcut, kind, _)| (Target::Shortcut(shortcut), Column::from_kind(kind)))
    }

    pub(crate) fn cancel_capture(&mut self) {
        self.capture = None;
        self.shortcut_capture = None;
    }

    /// The draft binding shown in one cell, `None` when unbound.
    pub(crate) fn cell_binding(&self, target: Target, column: Column) -> Option<Binding> {
        let draft = &self.draft;
        match target {
            Target::Control(control) => {
                let index = control as usize;
                match column {
                    Column::Key => Some(Binding::Key(draft.keys[index])),
                    Column::AltKey => draft.alt_keys[index].map(Binding::Key),
                    Column::Mouse => draft.mouse[index].map(Binding::Mouse),
                    Column::Pad => {
                        draft.pad_enabled[index].then_some(Binding::Pad(draft.pads[index]))
                    }
                }
            }
            Target::Shortcut(shortcut) => {
                let index = shortcut as usize;
                match column {
                    Column::Key => draft.shortcuts.keys[index].map(Binding::Key),
                    Column::AltKey => None,
                    Column::Mouse => draft.shortcuts.mouse[index].map(Binding::Mouse),
                    Column::Pad => draft.shortcuts.pads[index].map(Binding::Pad),
                }
            }
        }
    }

    /// Unbind one cell of the draft. Gameplay controls always keep a key.
    pub(crate) fn clear_binding(
        &mut self,
        target: Target,
        column: Column,
    ) -> Result<(), &'static str> {
        match (target, column) {
            (Target::Control(_), Column::Key) => {
                return Err("Every action keeps a keyboard key. Choose another key instead.");
            }
            (Target::Control(control), Column::AltKey) => {
                self.draft.alt_keys[control as usize] = None;
            }
            (Target::Control(control), Column::Mouse) => self.draft.mouse[control as usize] = None,
            (Target::Control(control), Column::Pad) => {
                self.draft.pad_enabled[control as usize] = false;
            }
            (Target::Shortcut(shortcut), column) => {
                let index = shortcut as usize;
                match column {
                    Column::Key => self.draft.shortcuts.keys[index] = None,
                    Column::AltKey => {}
                    Column::Mouse => self.draft.shortcuts.mouse[index] = None,
                    Column::Pad => self.draft.shortcuts.pads[index] = None,
                }
            }
        }
        Ok(())
    }

    /// Start the draft from the classic or modern preset.
    pub(crate) fn choose_preset(&mut self, classic: bool) {
        self.cancel_capture();
        self.draft = if classic {
            Bindings::classic()
        } else {
            Bindings::modern()
        };
    }

    /// The draft's pointer play switches, edited in place.
    pub(crate) fn mouse_play(&mut self) -> &mut super::MousePlay {
        &mut self.draft.mouse_play
    }

    /// Whether the draft differs from the controls in use.
    pub(crate) fn draft_pending(&self) -> bool {
        self.draft != self.applied
    }
}

impl super::super::super::DesktopShell {
    /// Apply the draft controls now and save them, as "Apply game controls"
    /// does. An invalid draft is dropped and the controls in use are kept.
    pub(crate) fn commit_game_controls(&mut self) -> Result<(), String> {
        if let Err(error) = self.game_input.draft.validate() {
            self.game_input.draft = self.game_input.applied.clone();
            return Err(error.to_owned());
        }
        self.game_input.applied = self.game_input.draft.clone();
        self.game_input.cancel();
        let result = self
            .walk_preferences
            .as_ref()
            .ok_or("Control storage unavailable; applied for this run.".to_owned())
            .and_then(|preferences| {
                self.user_storage_allowed(preferences.directory())
                    .and_then(|()| store::save(preferences.directory(), &self.game_input.applied))
            });
        self.game_input.message = match &result {
            Ok(()) => "Game controls saved.".to_owned(),
            Err(error) => format!("Game controls applied for this run. Save failed: {error}"),
        };
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: ui::Key) -> ui::Event {
        ui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ui::Modifiers::NONE,
        }
    }

    fn frame(input: &mut GameplayInput, ctx: &ui::Context, events: Vec<ui::Event>) {
        let mut raw = ui::RawInput {
            focused: true,
            events,
            ..Default::default()
        };
        input.capture_binding(ctx, &mut raw);
    }

    #[test]
    fn capture_rebinds_the_awaited_cell_and_escape_cancels() {
        let ctx = ui::Context::default();
        let id = ui::Id::new("cell");
        ctx.memory_mut(|memory| memory.request_focus(id));
        let mut input = GameplayInput::new();
        input.applied = Bindings::classic();
        input.draft = input.applied.clone();

        let walk = Target::Control(Control::WalkLeft);
        input.begin_capture(walk, Column::Key, id);
        assert_eq!(input.capturing(), Some((walk, Column::Key)));
        frame(&mut input, &ctx, vec![key(ui::Key::J)]);
        assert_eq!(input.capturing(), None);
        assert_eq!(
            input.cell_binding(walk, Column::Key),
            Some(Binding::Key(ui::Key::J))
        );
        assert!(input.draft_pending());

        input.begin_capture(walk, Column::Key, id);
        frame(&mut input, &ctx, vec![key(ui::Key::Escape)]);
        assert_eq!(input.capturing(), None);
        assert_eq!(
            input.cell_binding(walk, Column::Key),
            Some(Binding::Key(ui::Key::J))
        );

        // Losing the UI focus cancels too.
        input.begin_capture(walk, Column::Key, id);
        ctx.memory_mut(|memory| memory.surrender_focus(id));
        frame(&mut input, &ctx, vec![key(ui::Key::K)]);
        assert_eq!(input.capturing(), None);
        assert_eq!(
            input.cell_binding(walk, Column::Key),
            Some(Binding::Key(ui::Key::J))
        );
    }

    #[test]
    fn shortcuts_capture_and_cells_clear() {
        let ctx = ui::Context::default();
        let id = ui::Id::new("cell");
        ctx.memory_mut(|memory| memory.request_focus(id));
        let mut input = GameplayInput::new();
        let chat = Target::Shortcut(Shortcut::Chat);
        input.begin_capture(chat, Column::Key, id);
        frame(&mut input, &ctx, vec![key(ui::Key::T)]);
        assert_eq!(
            input.cell_binding(chat, Column::Key),
            Some(Binding::Key(ui::Key::T))
        );
        input.clear_binding(chat, Column::Key).unwrap();
        assert_eq!(input.cell_binding(chat, Column::Key), None);
        let fire = Target::Control(Control::Fire);
        assert!(input.clear_binding(fire, Column::Key).is_err());
        input.clear_binding(fire, Column::Pad).unwrap();
        assert_eq!(input.cell_binding(fire, Column::Pad), None);
        input.choose_preset(true);
        assert_eq!(input.draft, Bindings::classic());
    }
}
