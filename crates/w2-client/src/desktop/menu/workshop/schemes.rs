//! The Options and Weapons scheme editors as wide modals over the Workshop.
//! Fields, presets, saves and Apply all go through the original editor's
//! transactions (`scheme_editor::modern_schemes`).

use super::controls::{self, Entry, Scroll};
use super::*;
use crate::desktop::scheme_editor::modern_schemes::{FieldControl, FieldView, SchemeSource};
use crate::scheme_library::SchemeKind;
use theme::TextStyle;
use widgets::ButtonStyle;

/// What the scheme modal keeps between frames.
#[derive(Default)]
pub(in crate::desktop) struct SchemeModal {
    weapon_row: usize,
    list: Scroll,
    fields: Scroll,
    picker: Option<Scroll>,
    save_open: bool,
    /// A save of this name is running; toast when it lands.
    saving: Option<String>,
    ask: Option<Ask>,
    /// The last non-saved source picked (Default or a game file).
    shown: Option<String>,
}

enum Ask {
    Leave,
    Delete(String),
}

impl SchemeModal {
    /// A fresh editor; `defaults` when its draft was just made from them.
    pub fn reset(&mut self, defaults: bool) {
        *self = Self {
            shown: defaults.then(|| "Default".to_owned()),
            ..Self::default()
        };
    }
}

/// Draw one field with the control its kind calls for.
fn field_control(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    field: &FieldView,
    enabled: bool,
) -> (focus::ItemState, Option<i32>) {
    match &field.control {
        FieldControl::Range { minimum, maximum } => controls::range_row(
            kit,
            id,
            rect,
            &field.caption,
            field.value,
            (*minimum, *maximum),
            &field.readout,
            enabled,
        ),
        FieldControl::Toggle => {
            let (state, next) =
                controls::toggle_row(kit, id, rect, &field.caption, field.value != 0, enabled);
            (state, next.map(i32::from))
        }
        FieldControl::Choice(choices) => controls::choice_row(
            kit,
            id,
            rect,
            &field.caption,
            (field.value, &field.readout),
            choices,
            enabled,
        ),
        FieldControl::Raw => (
            controls::value_row(kit, id, rect, &field.caption, &field.readout),
            None,
        ),
        FieldControl::Missing => (
            controls::value_row(kit, id, rect, &field.caption, "Not in this scheme"),
            None,
        ),
    }
}

impl DesktopShell {
    pub(in crate::desktop::menu) fn workshop_scheme_modal(
        &mut self,
        kit: &mut Kit,
        screen: Rect,
        kind: SchemeKind,
    ) {
        self.modern_scheme_tick();
        let rem = kit.rem;
        let status = self.modern_scheme_status(kind);
        let options = kind == SchemeKind::Options;
        let id = Id::new(("workshop-scheme", options));
        self.menu.prompts = Some(vec![(Action::Confirm, "Select"), (Action::Back, "Close")]);

        // A finished save: celebrate, or drop the wait when it failed.
        if let Some(name) = self.menu.workshop.schemes.saving.clone()
            && !status.busy
            && status.overwrite.is_none()
        {
            self.menu.workshop.schemes.saving = None;
            if self.modern_scheme_saved(kind, &name) {
                self.menu.workshop.schemes.save_open = false;
                kit.toast("Scheme saved", &name);
                kit.cue(Cue::Pop);
            }
        }

        // Back belongs to the topmost layer; only the editor's own is read here.
        let modal = &self.menu.workshop.schemes;
        let layered = modal.picker.is_some() || modal.ask.is_some() || status.overwrite.is_some();
        let back = !layered && std::mem::take(&mut kit.nav.actions.back);

        let opened = self.menu.workshop.opened;
        let inner = kit.modal_box(
            screen,
            vec2(56.0 * rem, screen.height()),
            if options { "Options" } else { "Weapons" },
            None,
            opened,
        );
        let busy = status.busy;
        let editable = status.has_draft && !busy;

        // Footer, status and the Save as row from the bottom up.
        let footer = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.8 * rem), inner.max);
        let status_rect = Rect::from_min_max(
            pos2(inner.left(), footer.top() - 2.3 * rem),
            pos2(inner.right(), footer.top() - 0.5 * rem),
        );
        let save_open = self.menu.workshop.schemes.save_open;
        let save_rect = Rect::from_min_max(
            pos2(
                inner.left(),
                status_rect.top() - if save_open { 3.6 * rem } else { 0.0 },
            ),
            pos2(inner.right(), status_rect.top() - 0.4 * rem),
        );
        let toolbar = Rect::from_min_size(inner.min, vec2(inner.width(), 3.8 * rem));
        let body = Rect::from_min_max(
            pos2(inner.left(), toolbar.bottom() + 0.8 * rem),
            pos2(inner.right() - 0.9 * rem, save_rect.top() - 0.6 * rem),
        );

        let mut picker_anchor = None;
        let mut action = None;
        chrome::scoped(kit, |kit| {
            // Toolbar: scheme picker, Undo / Redo, Delete.
            let current = status.current.clone().unwrap_or_else(|| {
                match (
                    &self.menu.workshop.schemes.shown,
                    status.has_draft,
                    status.dirty,
                ) {
                    (_, false, _) => "Choose a scheme".to_owned(),
                    (Some(shown), true, false) => shown.clone(),
                    _ => "Custom".to_owned(),
                }
            });
            controls::caption(kit, toolbar.min, "Scheme");
            let tools = 15.6 * rem;
            let select = Rect::from_min_max(
                pos2(toolbar.left(), toolbar.top() + 1.2 * rem),
                pos2(toolbar.right() - tools - 0.8 * rem, toolbar.bottom()),
            );
            let picker =
                controls::select_box(kit, id.with("picker"), select, "Scheme", &current, !busy);
            if picker.activated {
                kit.cue(Cue::Open);
                action = Some(SchemeAction::OpenPicker);
            }
            picker_anchor = Some(select);
            let mut x = select.right() + 0.8 * rem;
            let small = |x: f32, width: f32| {
                Rect::from_min_size(
                    pos2(x, select.top() + 0.1 * rem),
                    vec2(width, select.height() - 0.2 * rem),
                )
            };
            if kit
                .button(
                    id.with("undo"),
                    small(x, 4.6 * rem),
                    "Undo",
                    ButtonStyle::Small,
                    status.can_undo && !busy,
                )
                .activated
            {
                action = Some(SchemeAction::Undo);
            }
            x += 5.0 * rem;
            if kit
                .button(
                    id.with("redo"),
                    small(x, 4.6 * rem),
                    "Redo",
                    ButtonStyle::Small,
                    status.can_redo && !busy,
                )
                .activated
            {
                action = Some(SchemeAction::Redo);
            }
            x += 5.0 * rem;
            if let Some(name) = &status.current
                && kit
                    .button(
                        id.with("delete"),
                        small(x, 5.6 * rem),
                        "Delete",
                        ButtonStyle::Danger,
                        !busy,
                    )
                    .activated
            {
                action = Some(SchemeAction::Ask(Ask::Delete(name.clone())));
            }

            // The fields.
            if !status.has_draft {
                theme::text_in(
                    &kit.painter(),
                    body,
                    vec2(0.5, 0.4),
                    if busy {
                        "Loading…"
                    } else {
                        "Choose a scheme to begin."
                    },
                    1.1 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
            } else if options {
                self.workshop_option_fields(kit, id, body, editable);
            } else {
                self.workshop_weapon_page(kit, id, body, editable);
            }

            // Save as…
            if save_open {
                let name_caption = pos2(save_rect.left(), save_rect.top());
                controls::caption(kit, name_caption, "Name");
                let field = Rect::from_min_size(
                    pos2(save_rect.left(), save_rect.top() + 1.1 * rem),
                    vec2((save_rect.width() - 11.0 * rem).min(22.0 * rem), 2.4 * rem),
                );
                kit.text_field(
                    id.with("name"),
                    field,
                    self.modern_scheme_name(),
                    "Scheme name",
                    20,
                    false,
                );
                let save = Rect::from_min_size(
                    pos2(field.right() + 0.8 * rem, field.top() - 0.1 * rem),
                    vec2(10.0 * rem, 2.6 * rem),
                );
                let enabled = editable && self.menu.workshop.schemes.saving.is_none();
                if kit
                    .button(
                        id.with("save"),
                        save,
                        "Save scheme",
                        ButtonStyle::Primary,
                        enabled,
                    )
                    .activated
                {
                    action = Some(SchemeAction::Save);
                }
            }

            // Status line.
            let message = if busy && status.message.is_empty() {
                "Working…".to_owned()
            } else {
                status.message.clone()
            };
            let painter = kit.painter();
            let galley = painter.layout(
                message,
                theme::body(0.75 * rem),
                theme::INK_SOFT,
                status_rect.width(),
            );
            painter
                .with_clip_rect(status_rect)
                .galley(status_rect.min, galley, theme::INK_SOFT);

            // Footer.
            let button = |x: f32, width: f32| {
                Rect::from_min_size(pos2(x, footer.top()), vec2(width, footer.height()))
            };
            if kit
                .button(
                    id.with("save-as"),
                    button(footer.left(), 9.0 * rem),
                    "Save as…",
                    ButtonStyle::Ghost,
                    status.has_draft,
                )
                .activated
            {
                action = Some(SchemeAction::ToggleSave);
            }
            let apply = button(footer.right() - 8.5 * rem, 8.5 * rem);
            let cancel = button(apply.left() - 9.3 * rem, 8.5 * rem);
            if kit
                .button(
                    id.with("cancel"),
                    cancel,
                    "Cancel",
                    ButtonStyle::Ghost,
                    true,
                )
                .activated
            {
                action = Some(SchemeAction::Cancel);
            }
            if kit
                .button(
                    id.with("apply"),
                    apply,
                    "Apply",
                    ButtonStyle::Primary,
                    status.has_draft && !busy,
                )
                .activated
            {
                action = Some(SchemeAction::Apply);
            }
        });

        // Layers above the editor: the picker, then questions.
        if self.menu.workshop.schemes.picker.is_some()
            && let Some(anchor) = picker_anchor
        {
            let choices = self.modern_scheme_choices(kind);
            let current = status
                .current
                .clone()
                .or_else(|| self.menu.workshop.schemes.shown.clone());
            let entries: Vec<Entry> = choices
                .iter()
                .map(|choice| Entry {
                    label: choice.label.clone(),
                    enabled: choice.enabled,
                    selected: current.as_deref() == Some(choice.label.as_str()),
                })
                .collect();
            let mut scroll = self.menu.workshop.schemes.picker.unwrap_or_default();
            let result = chrome::scoped(kit, |kit| {
                controls::dropdown(
                    kit,
                    id.with("picker-list"),
                    anchor,
                    &entries,
                    &mut scroll,
                    "Apply or cancel your changes before loading a game file",
                )
            });
            self.menu.workshop.schemes.picker = Some(scroll);
            match result {
                Some(Some(index)) => {
                    let choice = &choices[index];
                    self.menu.workshop.schemes.shown = match &choice.source {
                        SchemeSource::Saved(_) => None,
                        _ => Some(choice.label.clone()),
                    };
                    self.modern_scheme_choose(kind, &choice.source);
                    self.menu.workshop.schemes.picker = None;
                    self.menu.workshop.schemes.fields.offset = 0.0;
                }
                Some(None) => {
                    kit.cue(Cue::Back);
                    self.menu.workshop.schemes.picker = None;
                }
                None => {}
            }
        } else if let Some(name) = status.overwrite.clone() {
            let answer = chrome::scoped(kit, |kit| {
                controls::confirm(
                    kit,
                    id.with("overwrite"),
                    "Replace scheme?",
                    &format!("A saved scheme is already called {name}."),
                    &[
                        ("Replace", ButtonStyle::Primary),
                        ("Keep it", ButtonStyle::Ghost),
                    ],
                    1,
                )
            });
            if let Some(answer) = answer {
                self.modern_scheme_overwrite(answer == 0);
                if answer != 0 {
                    self.menu.workshop.schemes.saving = None;
                }
            }
        } else if let Some(ask) = &self.menu.workshop.schemes.ask {
            let (title, message, buttons, cancel): (&str, String, &[(&str, ButtonStyle)], usize) =
                match ask {
                    Ask::Leave => (
                        "Unapplied changes",
                        "Apply them for your next battles, discard them, or keep editing."
                            .to_owned(),
                        &[
                            ("Apply", ButtonStyle::Primary),
                            ("Discard", ButtonStyle::Ghost),
                            ("Keep editing", ButtonStyle::Ghost),
                        ],
                        2,
                    ),
                    Ask::Delete(name) => (
                        "Delete scheme?",
                        format!(
                            "Delete the saved scheme {name}? The game's own schemes are not affected."
                        ),
                        &[
                            ("Delete", ButtonStyle::Primary),
                            ("Keep it", ButtonStyle::Ghost),
                        ],
                        1,
                    ),
                };
            let answer = chrome::scoped(kit, |kit| {
                controls::confirm(kit, id.with("ask"), title, &message, buttons, cancel)
            });
            if let Some(answer) = answer {
                let ask = self.menu.workshop.schemes.ask.take();
                match (ask, answer) {
                    (Some(Ask::Leave), 0) => action = Some(SchemeAction::Apply),
                    (Some(Ask::Leave), 1) => action = Some(SchemeAction::Cancel),
                    (Some(Ask::Delete(name)), 0) => self.modern_scheme_delete(kind, &name),
                    _ => {}
                }
            }
        }

        if back && action.is_none() {
            action = Some(if status.dirty {
                SchemeAction::Ask(Ask::Leave)
            } else {
                SchemeAction::Cancel
            });
        }
        match action {
            Some(SchemeAction::OpenPicker) => {
                self.menu.workshop.schemes.picker = Some(Scroll::default())
            }
            Some(SchemeAction::Undo) => self.modern_scheme_undo(kind, false),
            Some(SchemeAction::Redo) => self.modern_scheme_undo(kind, true),
            Some(SchemeAction::Ask(ask)) => {
                kit.cue(Cue::Open);
                self.menu.workshop.schemes.ask = Some(ask);
            }
            Some(SchemeAction::ToggleSave) => {
                let modal = &mut self.menu.workshop.schemes;
                modal.save_open = !modal.save_open;
                if modal.save_open {
                    if let Some(name) = &status.current {
                        *self.modern_scheme_name() = name.clone();
                    }
                    kit.nav.set_focus(id.with("name"));
                }
            }
            Some(SchemeAction::Save) => match self.modern_scheme_save(kind) {
                Ok(()) => {
                    let name = self.modern_scheme_name().clone();
                    self.menu.workshop.schemes.saving = Some(name);
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't save", &error);
                }
            },
            Some(SchemeAction::Apply) => {
                self.modern_scheme_apply(kind);
                self.workshop_return_home();
            }
            Some(SchemeAction::Cancel) => {
                // Play's Setup editor discards on Back; the Workshop's
                // returns through the Library.
                if play::play_scheme_editor(self.shell.view()).is_some() {
                    self.back();
                } else {
                    self.workshop_close_editor();
                }
            }
            None => {}
        }
    }

    /// Show the open scheme editor as a fresh modal (the Workshop's cards or
    /// Play's Options and Weapons rows).
    pub(in crate::desktop::menu) fn workshop_scheme_open(&mut self, kind: SchemeKind, now: f64) {
        self.data_message.clear();
        let defaults = self.modern_scheme_start(kind);
        self.menu.workshop.schemes.reset(defaults);
        self.menu.workshop.opened = now;
    }

    fn workshop_option_fields(&mut self, kit: &mut Kit, id: Id, body: Rect, enabled: bool) {
        let rem = kit.rem;
        let groups = self.modern_option_groups();
        let gap = 1.2 * rem;
        let column = (body.width() - gap) / 2.0;
        let row = 2.3 * rem;
        let mut scroll = self.menu.workshop.schemes.fields;
        let offset = scroll.begin(kit, body);
        let mut edits = Vec::new();
        let mut content: f32 = 0.0;
        controls::clipped(kit, body, |kit| {
            // Left: Weapons menu, Timing, Land mines. Right: the rest.
            for (side, range) in [(0usize, 0..3), (1, 3..groups.len())] {
                let x = body.left() + side as f32 * (column + gap);
                let mut y = body.top() - offset;
                for group in &groups[range] {
                    kit.kicker(
                        pos2(x + 0.2 * rem, y + 0.2 * rem),
                        &group.title,
                        theme::CRIMSON_DEEP,
                    );
                    y += 1.5 * rem;
                    for field in &group.fields {
                        let rect = Rect::from_min_size(pos2(x, y), vec2(column, row - 0.3 * rem));
                        let (state, next) = field_control(
                            kit,
                            id.with(("option", field.key)),
                            rect,
                            field,
                            enabled,
                        );
                        if state.gained && kit.nav.moved {
                            scroll.reveal(kit, body, rect);
                        }
                        if let Some(value) = next {
                            edits.push((usize::from(field.key), value));
                        }
                        y += row;
                    }
                    y += 0.7 * rem;
                }
                content = content.max(y + offset - body.top());
            }
        });
        scroll.end(kit, body, content);
        self.menu.workshop.schemes.fields = scroll;
        for (word, value) in edits {
            self.modern_option_set(word, value);
        }
    }

    fn workshop_weapon_page(&mut self, kit: &mut Kit, id: Id, body: Rect, enabled: bool) {
        let rem = kit.rem;
        let names = self.modern_weapon_names();
        let selected = self
            .menu
            .workshop
            .schemes
            .weapon_row
            .min(names.len().saturating_sub(1));
        // The weapon list.
        let list = Rect::from_min_size(body.min, vec2(12.0 * rem, body.height()));
        let row = 2.0 * rem;
        let mut scroll = self.menu.workshop.schemes.list;
        let offset = scroll.begin(kit, list);
        let mut chosen = None;
        controls::clipped(kit, list, |kit| {
            for (index, name) in names.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2(list.left(), list.top() + index as f32 * row - offset),
                    vec2(list.width(), row - 0.15 * rem),
                );
                let state = controls::list_row(
                    kit,
                    id.with(("weapon", index)),
                    rect,
                    name,
                    false,
                    index == selected,
                );
                if state.gained && kit.nav.moved {
                    scroll.reveal(kit, list, rect);
                }
                if state.activated {
                    chosen = Some(index);
                }
            }
        });
        scroll.end(kit, list, names.len() as f32 * row);
        self.menu.workshop.schemes.list = scroll;
        if let Some(index) = chosen {
            self.menu.workshop.schemes.weapon_row = index;
            self.menu.workshop.schemes.fields.offset = 0.0;
        }

        // The selected weapon's page.
        let page = Rect::from_min_max(pos2(list.right() + 1.6 * rem, body.top()), body.max);
        let painter = kit.painter();
        if let Some(name) = names.get(selected) {
            let size = theme::fit_size(
                painter.ctx(),
                name,
                1.5 * rem,
                page.width(),
                TextStyle::DisplayPlain(theme::CRIMSON),
            );
            theme::text(
                &painter,
                page.min,
                name,
                size,
                TextStyle::DisplayPlain(theme::CRIMSON),
            );
        }
        let view = Rect::from_min_max(pos2(page.left(), page.top() + 2.4 * rem), page.max);
        let fields = self.modern_weapon_fields(selected);
        let row = 2.4 * rem;
        let mut scroll = self.menu.workshop.schemes.fields;
        let offset = scroll.begin(kit, view);
        let mut edits = Vec::new();
        controls::clipped(kit, view, |kit| {
            for (index, field) in fields.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2(view.left(), view.top() + index as f32 * row - offset),
                    vec2(view.width(), row - 0.3 * rem),
                );
                let (state, next) = field_control(
                    kit,
                    id.with(("weapon-field", selected, field.key)),
                    rect,
                    field,
                    enabled,
                );
                if state.gained && kit.nav.moved {
                    scroll.reveal(kit, view, rect);
                }
                if let Some(value) = next {
                    edits.push((field.key, value));
                }
            }
        });
        scroll.end(kit, view, fields.len() as f32 * row);
        self.menu.workshop.schemes.fields = scroll;
        for (input, value) in edits {
            self.modern_weapon_set(selected, input, value);
        }
    }
}

enum SchemeAction {
    OpenPicker,
    Undo,
    Redo,
    Ask(Ask),
    ToggleSave,
    Save,
    Apply,
    Cancel,
}
