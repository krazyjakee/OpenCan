//! The speech-bank editor as a wide modal over the Workshop, driving the
//! existing bank owner (`bank_editor::modern_banks`).

use super::controls::{self, Entry, Scroll};
use super::*;
use crate::desktop::bank_editor::modern_banks::BankSource;
use theme::TextStyle;
use widgets::ButtonStyle;

/// What the bank modal keeps between frames.
#[derive(Default)]
pub(in crate::desktop) struct BankModal {
    list: Scroll,
    picker: Option<Scroll>,
    /// The Save as name, and the bank it was filled in for.
    name: String,
    name_for: Option<BankSource>,
    catalogue_attempted: bool,
    /// The WAV file dialog is open.
    picking: bool,
    /// A chosen WAV waiting for its folder to be inspected.
    replacing: Option<String>,
    /// A save of this name is running.
    saving: Option<String>,
    close_after_save: bool,
    ask: Option<Ask>,
}

enum Ask {
    Leave,
    Delete(String),
}

impl BankModal {
    pub fn reset(&mut self) {
        let catalogue_attempted = self.catalogue_attempted;
        *self = Self {
            catalogue_attempted,
            ..Self::default()
        };
    }
}

enum BankAction {
    OpenPicker,
    Play,
    Stop,
    Replace,
    Restore,
    Ask(Ask),
    Save,
    Close,
}

impl DesktopShell {
    pub(super) fn workshop_bank_modal(&mut self, kit: &mut Kit, screen: Rect) {
        let mut attempted = self.menu.workshop.banks.catalogue_attempted;
        self.modern_bank_tick(&mut attempted);
        self.menu.workshop.banks.catalogue_attempted = attempted;
        self.workshop_bank_wav(kit);
        let rem = kit.rem;
        let status = self.modern_bank_status();
        let current = self.modern_bank_current();
        let choices = self.modern_bank_choices();
        let id = Id::new("workshop-banks");
        self.menu.prompts = Some(vec![(Action::Confirm, "Select"), (Action::Back, "Close")]);

        // Fill the name in when the shown bank changes.
        if self.menu.workshop.banks.name_for.as_ref() != Some(&current) {
            self.menu.workshop.banks.name = status
                .user_name
                .clone()
                .unwrap_or_else(|| "My voices".to_owned());
            self.menu.workshop.banks.name_for = Some(current.clone());
        }
        // A finished save.
        if let Some(name) = self.menu.workshop.banks.saving.clone()
            && !status.busy
            && !self.modern_bank_saving()
            && status.overwrite.is_none()
        {
            self.menu.workshop.banks.saving = None;
            if !status.dirty {
                kit.toast("Speech bank saved", &name);
                kit.cue(Cue::Pop);
                if std::mem::take(&mut self.menu.workshop.banks.close_after_save) {
                    self.workshop_close_editor();
                    return;
                }
            }
            self.menu.workshop.banks.close_after_save = false;
        }

        let modal = &self.menu.workshop.banks;
        let layered = modal.picker.is_some() || modal.ask.is_some() || status.overwrite.is_some();
        let back = !layered && std::mem::take(&mut kit.nav.actions.back);
        let inner = kit.modal_box(
            screen,
            vec2(56.0 * rem, screen.height()),
            "Speech banks",
            None,
            self.menu.workshop.opened,
        );
        let busy = status.busy;
        let user = matches!(current, BankSource::User(_));
        let footer = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.8 * rem), inner.max);
        let status_rect = Rect::from_min_max(
            pos2(inner.left(), footer.top() - 2.3 * rem),
            pos2(inner.right(), footer.top() - 0.5 * rem),
        );
        let toolbar = Rect::from_min_size(inner.min, vec2(inner.width(), 3.8 * rem));
        let body = Rect::from_min_max(
            pos2(inner.left(), toolbar.bottom() + 0.8 * rem),
            pos2(inner.right(), status_rect.top() - 0.6 * rem),
        );
        let label = choices
            .iter()
            .find(|choice| choice.source == current)
            .map(|choice| choice.label.clone())
            .unwrap_or_else(|| "Default".to_owned());
        let phrase = self.modern_bank_phrase();
        let selected_cue = status.cues.iter().find(|cue| cue.index == phrase).cloned();

        let mut action = None;
        let mut choose = None;
        let mut anchor = None;
        chrome::scoped(kit, |kit| {
            controls::caption(kit, toolbar.min, "Bank");
            let select =
                Rect::from_min_max(pos2(toolbar.left(), toolbar.top() + 1.2 * rem), toolbar.max);
            if controls::select_box(kit, id.with("picker"), select, "Bank", &label, !busy).activated
            {
                kit.cue(Cue::Open);
                action = Some(BankAction::OpenPicker);
            }
            anchor = Some(select);

            // Cue list.
            let list = Rect::from_min_size(body.min, vec2(14.0 * rem, body.height()));
            let row = 2.0 * rem;
            let mut scroll = self.menu.workshop.banks.list;
            let offset = scroll.begin(kit, list);
            controls::clipped(kit, list, |kit| {
                for (position, cue) in status.cues.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        pos2(list.left(), list.top() + position as f32 * row - offset),
                        vec2(list.width() - 0.9 * rem, row - 0.15 * rem),
                    );
                    let item = id.with(("cue", cue.index));
                    let state = controls::list_row(
                        kit,
                        item,
                        rect,
                        &cue.name,
                        cue.changed,
                        cue.index == phrase,
                    );
                    if state.gained && kit.nav.moved {
                        scroll.reveal(kit, list, rect);
                    }
                    if state.activated {
                        choose = Some(cue.index);
                    }
                }
            });
            scroll.end(kit, list, status.cues.len() as f32 * row);
            self.menu.workshop.banks.list = scroll;
            if status.cues.is_empty() {
                theme::text_in(
                    &kit.painter(),
                    list,
                    vec2(0.5, 0.3),
                    if status.catalogue || user {
                        "No speech cues"
                    } else {
                        "Loading speech cues…"
                    },
                    0.85 * rem,
                    TextStyle::Plain(theme::INK_SOFT),
                );
            }

            // The selected cue.
            let detail = Rect::from_min_max(pos2(list.right() + 0.6 * rem, body.top()), body.max);
            let painter = kit.painter();
            let mut y = detail.top();
            if let Some(cue) = &selected_cue {
                let size = theme::fit_size(
                    painter.ctx(),
                    &cue.name,
                    1.5 * rem,
                    detail.width(),
                    TextStyle::DisplayPlain(theme::CRIMSON),
                );
                theme::text(
                    &painter,
                    pos2(detail.left(), y),
                    &cue.name,
                    size,
                    TextStyle::DisplayPlain(theme::CRIMSON),
                );
                y += 2.2 * rem;
                if !cue.description.is_empty() {
                    y += theme::paragraph(
                        &painter,
                        pos2(detail.left(), y),
                        detail.width(),
                        &cue.description,
                        0.9 * rem,
                        theme::INK_SOFT,
                    );
                }
                y += 1.0 * rem;
            }
            let has_cue = selected_cue.is_some();
            let mut x = detail.left();
            let button =
                |x: f32, width: f32| Rect::from_min_size(pos2(x, y), vec2(width, 2.6 * rem));
            let play_label = if status.playing { "Stop" } else { "Play" };
            if kit
                .button(
                    id.with("play"),
                    button(x, 7.0 * rem),
                    play_label,
                    ButtonStyle::Primary,
                    has_cue,
                )
                .activated
            {
                // The cue itself is the feedback; the click would play over it.
                kit.silence_confirm();
                action = Some(if status.playing {
                    BankAction::Stop
                } else {
                    BankAction::Play
                });
            }
            x += 7.8 * rem;
            let replace = kit.button(
                id.with("replace"),
                button(x, 11.0 * rem),
                "Replace with WAV…",
                ButtonStyle::Ghost,
                has_cue && user && !busy,
            );
            if replace.activated {
                action = Some(BankAction::Replace);
            } else if replace.focused && kit.nav.actions.activate && !user {
                kit.toast("Save a copy first", "The game's own banks stay unchanged");
            }
            x += 11.8 * rem;
            if user
                && selected_cue.as_ref().is_some_and(|cue| cue.changed)
                && kit
                    .button(
                        id.with("restore"),
                        button(x, 9.0 * rem),
                        "Restore original",
                        ButtonStyle::Link,
                        !busy,
                    )
                    .activated
            {
                action = Some(BankAction::Restore);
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

            // Footer: Delete bank · Save as [name] · Save bank · Close.
            let button = |x: f32, width: f32| {
                Rect::from_min_size(pos2(x, footer.top()), vec2(width, footer.height()))
            };
            if let BankSource::User(_) = current
                && kit
                    .button(
                        id.with("delete"),
                        button(footer.left(), 8.0 * rem),
                        "Delete bank",
                        ButtonStyle::Danger,
                        !busy,
                    )
                    .activated
            {
                action = Some(BankAction::Ask(Ask::Delete(label.clone())));
            }
            let close = button(footer.right() - 7.5 * rem, 7.5 * rem);
            let save = button(close.left() - 9.8 * rem, 9.0 * rem);
            let field = Rect::from_min_max(
                pos2(
                    (save.left() - 15.0 * rem).max(footer.left() + 9.0 * rem),
                    footer.top() + 0.2 * rem,
                ),
                pos2(save.left() - 0.8 * rem, footer.bottom() - 0.2 * rem),
            );
            let painter = kit.painter();
            theme::text_in(
                &painter,
                Rect::from_min_max(
                    pos2(field.left() - 5.0 * rem, field.top()),
                    pos2(field.left() - 0.5 * rem, field.bottom()),
                ),
                vec2(1.0, 0.5),
                "Save as",
                0.85 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            kit.text_field(
                id.with("name"),
                field,
                &mut self.menu.workshop.banks.name,
                "Bank name",
                32,
                false,
            );
            let can_save = !busy && (user || status.catalogue);
            if kit
                .button(
                    id.with("save"),
                    save,
                    "Save bank",
                    ButtonStyle::Primary,
                    can_save,
                )
                .activated
            {
                action = Some(BankAction::Save);
            }
            if kit
                .button(id.with("close"), close, "Close", ButtonStyle::Ghost, true)
                .activated
            {
                action = Some(BankAction::Close);
            }
        });

        // Layers above the editor.
        if self.menu.workshop.banks.picker.is_some()
            && let Some(anchor) = anchor
        {
            let entries: Vec<Entry> = choices
                .iter()
                .map(|choice| Entry {
                    label: choice.label.clone(),
                    enabled: true,
                    selected: choice.source == current,
                })
                .collect();
            let mut scroll = self.menu.workshop.banks.picker.unwrap_or_default();
            let result = chrome::scoped(kit, |kit| {
                controls::dropdown(
                    kit,
                    id.with("picker-list"),
                    anchor,
                    &entries,
                    &mut scroll,
                    "",
                )
            });
            self.menu.workshop.banks.picker = Some(scroll);
            match result {
                Some(Some(index)) => {
                    self.menu.workshop.banks.picker = None;
                    self.menu.workshop.banks.list.offset = 0.0;
                    self.modern_bank_select(&choices[index].source);
                }
                Some(None) => {
                    kit.cue(Cue::Back);
                    self.menu.workshop.banks.picker = None;
                }
                None => {}
            }
        } else if let Some(name) = status.overwrite.clone() {
            let answer = chrome::scoped(kit, |kit| {
                controls::confirm(
                    kit,
                    id.with("overwrite"),
                    "Replace bank?",
                    &format!(
                        "A saved bank is already called {name}. Replace its sounds with these?"
                    ),
                    &[
                        ("Replace", ButtonStyle::Primary),
                        ("Keep it", ButtonStyle::Ghost),
                    ],
                    1,
                )
            });
            if let Some(answer) = answer {
                self.modern_bank_overwrite(answer == 0);
                if answer != 0 {
                    self.menu.workshop.banks.saving = None;
                    self.menu.workshop.banks.close_after_save = false;
                }
            }
        } else if let Some(ask) = &self.menu.workshop.banks.ask {
            let (title, message, buttons, cancel): (&str, String, &[(&str, ButtonStyle)], usize) =
                match ask {
                    Ask::Leave => (
                        "Unsaved changes",
                        "Save this bank before closing, discard the changes, or keep editing."
                            .to_owned(),
                        &[
                            ("Save", ButtonStyle::Primary),
                            ("Discard", ButtonStyle::Ghost),
                            ("Keep editing", ButtonStyle::Ghost),
                        ],
                        2,
                    ),
                    Ask::Delete(name) => (
                        "Delete bank?",
                        format!(
                            "Delete the saved bank {name}? The game's own banks are not affected."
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
                match (self.menu.workshop.banks.ask.take(), answer) {
                    (Some(Ask::Leave), 0) => {
                        self.menu.workshop.banks.close_after_save = true;
                        action = Some(BankAction::Save);
                    }
                    (Some(Ask::Leave), 1) => {
                        self.modern_bank_discard();
                        self.workshop_close_editor();
                        return;
                    }
                    (Some(Ask::Delete(_)), 0) => self.modern_bank_delete(),
                    _ => {}
                }
            }
        }

        if let Some(index) = choose {
            if index == phrase {
                // Choosing the selected cue again plays it.
                action.get_or_insert(if status.playing {
                    BankAction::Stop
                } else {
                    BankAction::Play
                });
            } else {
                self.modern_bank_choose_phrase(index);
            }
        }
        if back && action.is_none() {
            action = Some(BankAction::Close);
        }
        match action {
            Some(BankAction::OpenPicker) => {
                self.menu.workshop.banks.picker = Some(Scroll::default())
            }
            Some(BankAction::Play) => self.modern_bank_play(),
            Some(BankAction::Stop) => self.modern_bank_stop(),
            Some(BankAction::Restore) => self.modern_bank_restore(),
            Some(BankAction::Replace) => {
                kit.ui
                    .ctx()
                    .send_viewport_cmd(ui::ViewportCommand::PickFile(ui::FilePickRequest {
                        title: "Replace with WAV".to_owned(),
                        filter_name: "WAV sound".to_owned(),
                        extensions: vec!["wav".to_owned(), "WAV".to_owned()],
                        directory: self.modern_bank_wav_folder(),
                    }));
                self.menu.workshop.banks.picking = true;
            }
            Some(BankAction::Ask(ask)) => {
                kit.cue(Cue::Open);
                self.menu.workshop.banks.ask = Some(ask);
            }
            Some(BankAction::Save) => {
                let name = self.menu.workshop.banks.name.trim().to_owned();
                match self.modern_bank_save(&name) {
                    Ok(()) => {
                        self.menu.workshop.banks.saving = Some(name.clone());
                        self.menu.workshop.banks.name_for = None;
                    }
                    Err(error) => {
                        self.menu.workshop.banks.close_after_save = false;
                        kit.cue(Cue::Denied);
                        kit.toast("Can't save", &error);
                    }
                }
            }
            Some(BankAction::Close) => {
                if status.dirty {
                    kit.cue(Cue::Open);
                    self.menu.workshop.banks.ask = Some(Ask::Leave);
                } else {
                    self.modern_bank_stop();
                    self.workshop_close_editor();
                }
            }
            None => {}
        }
    }

    /// The WAV file dialog's answer, then the replacement once its folder
    /// has been inspected.
    fn workshop_bank_wav(&mut self, kit: &mut Kit) {
        let modal = &mut self.menu.workshop.banks;
        if modal.picking {
            match kit.ui.input(|input| input.file_dialog.clone()) {
                None => kit
                    .ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100)),
                Some(ui::FileDialogResult::Chosen(path)) => {
                    modal.picking = false;
                    match self.modern_bank_wav_chosen(&path) {
                        Ok(file) => self.menu.workshop.banks.replacing = Some(file),
                        Err(error) => kit.toast("Can't use that file", &error),
                    }
                }
                Some(_) => modal.picking = false,
            }
        }
        if let Some(file) = self.menu.workshop.banks.replacing.clone()
            && self.modern_bank_replace(&file)
        {
            self.menu.workshop.banks.replacing = None;
        }
    }
}
