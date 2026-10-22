//! A presentation-free view of the scheme editors for the modern menu's
//! Workshop. Every edit, preset, save and delete goes through the same
//! transactions as the original dialog pages; nothing here stores state.

use super::*;

/// How one scheme field is edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum FieldControl {
    /// A trackbar over the verified editor range.
    Range { minimum: i32, maximum: i32 },
    /// A two-state checkbox.
    Toggle,
    /// A dropdown of the original captions.
    Choice(Vec<(i32, &'static str)>),
    /// An imported value the original control cannot show; kept exactly.
    Raw,
    /// The checked profile has no such field.
    Missing,
}

/// One field, ready to draw.
#[derive(Clone, Debug)]
pub(in crate::desktop) struct FieldView {
    /// Option word, or weapon input control ID.
    pub key: u16,
    pub caption: String,
    pub control: FieldControl,
    pub value: i32,
    /// The original readout (units, special captions).
    pub readout: String,
}

/// A titled group of fields.
pub(in crate::desktop) struct FieldGroup {
    pub title: String,
    pub fields: Vec<FieldView>,
}

/// An entry in the scheme picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum SchemeSource {
    /// The original defaults.
    Default,
    /// A saved user copy, by name.
    Saved(String),
    /// A scheme file in the game data.
    Supplied(String),
}

#[derive(Clone, Debug)]
pub(in crate::desktop) struct SchemeChoice {
    pub label: String,
    pub source: SchemeSource,
    pub enabled: bool,
}

/// What the modern editor shows around its fields.
pub(in crate::desktop) struct SchemeStatus {
    /// The saved copy matching the draft, if any ("Custom" otherwise).
    pub current: Option<String>,
    pub has_draft: bool,
    pub dirty: bool,
    pub busy: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub message: String,
    /// A save waits for the player to confirm replacing this saved copy.
    pub overwrite: Option<String>,
}

impl DesktopShell {
    /// Per-frame upkeep the original page does before drawing.
    pub(in crate::desktop) fn modern_scheme_tick(&mut self) {
        self.finish_scheme_error();
        self.maintain_original_scheme_save();
        if !self.scheme_panel.library_loaded
            && !self.scheme_panel.frontend_library_attempted
            && self.walk_preferences.is_some()
            && !self.worker.busy()
        {
            self.scheme_panel.frontend_library_attempted = true;
            self.start_scheme_library_load();
        }
    }

    pub(in crate::desktop) fn modern_scheme_status(&self, kind: SchemeKind) -> SchemeStatus {
        let (can_undo, can_redo) = match kind {
            SchemeKind::Options => self
                .scheme_panel
                .options
                .as_ref()
                .map(|editor| (editor.can_undo(), editor.can_redo())),
            SchemeKind::Weapons => self
                .weapon_editor
                .as_ref()
                .map(|editor| (editor.can_undo(), editor.can_redo())),
        }
        .unwrap_or_default();
        let bytes = self.scheme_bytes(kind);
        let copies: Vec<&SchemeCopy> = self
            .scheme_panel
            .library
            .copies()
            .iter()
            .filter(|copy| copy.kind == kind)
            .collect();
        let current = self
            .scheme_panel
            .frontend_selected
            .as_ref()
            .filter(|(selected, name, selected_bytes)| {
                *selected == kind
                    && bytes == Some(selected_bytes.as_slice())
                    && copies
                        .iter()
                        .any(|copy| &copy.name == name && copy.bytes() == selected_bytes.as_slice())
            })
            .map(|(_, name, _)| name.clone())
            .or_else(|| {
                copies
                    .iter()
                    .find(|copy| bytes == Some(copy.bytes()))
                    .map(|copy| copy.name.clone())
            });
        SchemeStatus {
            current,
            has_draft: bytes.is_some(),
            dirty: self.scheme_dirty(kind),
            busy: self.worker.busy(),
            can_undo,
            can_redo,
            message: self.data_message.clone(),
            overwrite: self
                .scheme_panel
                .frontend_overwrite
                .as_ref()
                .map(|request| request.name().to_owned()),
        }
    }

    /// Saved copies, then the original defaults, then the game's files.
    pub(in crate::desktop) fn modern_scheme_choices(
        &mut self,
        kind: SchemeKind,
    ) -> Vec<SchemeChoice> {
        let mut choices: Vec<SchemeChoice> = self
            .scheme_panel
            .library
            .copies()
            .iter()
            .filter(|copy| copy.kind == kind)
            .map(|copy| SchemeChoice {
                label: copy.name.clone(),
                source: SchemeSource::Saved(copy.name.clone()),
                enabled: true,
            })
            .collect();
        let defaults =
            kind == SchemeKind::Options || self.menu_panel.original_weapon_defaults().is_some();
        if defaults {
            choices.push(SchemeChoice {
                label: "Default".to_owned(),
                source: SchemeSource::Default,
                enabled: true,
            });
        }
        for path in self.frontend_scheme_paths(kind) {
            choices.push(SchemeChoice {
                label: path.clone(),
                source: SchemeSource::Supplied(path),
                // Not original (which loads a file only over an unmodified
                // draft): the file is an undoable preset, as Default is.
                enabled: true,
            });
        }
        choices
    }

    /// Start from a picker entry. Saved copies and defaults are undoable
    /// drafts; game files load through the ordinary worker.
    pub(in crate::desktop) fn modern_scheme_choose(
        &mut self,
        kind: SchemeKind,
        source: &SchemeSource,
    ) {
        if self.worker.busy() {
            return;
        }
        match source {
            SchemeSource::Default => {
                self.data_message = self
                    .original_scheme_defaults(kind)
                    .map(|_| "Original defaults selected.".to_owned())
                    .unwrap_or_else(|error| error);
            }
            SchemeSource::Saved(name) => {
                let Some(copy) = self
                    .scheme_panel
                    .library
                    .copies()
                    .iter()
                    .find(|copy| copy.kind == kind && &copy.name == name)
                    .cloned()
                else {
                    return;
                };
                let result = self.use_scheme_preset(kind, copy.bytes());
                if result.is_ok() {
                    self.scheme_panel.frontend_selected =
                        Some((kind, copy.name.clone(), copy.bytes().to_vec()));
                }
                self.data_message = result
                    .map(|_| format!("{} selected.", copy.name))
                    .unwrap_or_else(|error| error);
            }
            SchemeSource::Supplied(path) => {
                let Some(source) = self.source.clone() else {
                    return;
                };
                let result = match kind {
                    SchemeKind::Options => {
                        self.options_path = path.clone();
                        self.worker.options(source, path.clone())
                    }
                    SchemeKind::Weapons => {
                        self.weapon_path = path.clone();
                        self.worker.weapons(source, path.clone())
                    }
                };
                if result.is_ok() {
                    self.worker.bind_owner(self.job_owner_stamp());
                }
                self.scheme_panel.load_over_draft = result.is_ok();
                self.data_message = result
                    .map(|_| "Loading the scheme…".to_owned())
                    .unwrap_or_else(|error| error);
            }
        }
    }

    /// Begin with the original defaults when no draft exists yet.
    /// Returns true when the draft was made from the defaults.
    pub(in crate::desktop) fn modern_scheme_start(&mut self, kind: SchemeKind) -> bool {
        self.scheme_bytes(kind).is_none()
            && !self.worker.busy()
            && self.original_scheme_defaults(kind).is_ok()
    }

    /// Dialog154's groups with their fields, in the original order.
    pub(in crate::desktop) fn modern_option_groups(&self) -> Vec<FieldGroup> {
        let editor = self.scheme_panel.options.as_ref();
        options::option_group_words()
            .into_iter()
            .map(|(id, fallback, words)| FieldGroup {
                title: self
                    .menu_panel
                    .original_string(id)
                    .unwrap_or(fallback)
                    .to_owned(),
                fields: words
                    .into_iter()
                    .filter_map(|word| {
                        let descriptor = OPTION_CONTROLS.iter().find(|c| c.word == word)?;
                        Some(self.option_field(editor, descriptor))
                    })
                    .collect(),
            })
            .collect()
    }

    fn option_field(
        &self,
        editor: Option<&OptionEditor>,
        descriptor: &w2_formats::option_rules::OptionControl,
    ) -> FieldView {
        let word = descriptor.word;
        let caption_id = options::caption_id(word, descriptor.control_id);
        let caption = if word == 31 && self.menu_panel.original_string(caption_id).is_none() {
            "Oil drums".to_owned()
        } else {
            self.menu_panel
                .original_string(caption_id)
                .unwrap_or(OPTION_LABELS[word])
                .to_owned()
        };
        let Some(value) = editor.and_then(|editor| editor.value(word)) else {
            return FieldView {
                key: word as u16,
                caption,
                control: FieldControl::Missing,
                value: 0,
                readout: String::new(),
            };
        };
        let in_range = (descriptor.minimum..=descriptor.maximum).contains(&value);
        let (control, readout) = if matches!(word, 8 | 19) {
            let choices = (descriptor.minimum..=descriptor.maximum)
                .filter_map(|candidate| {
                    options::option_choice(word, candidate).map(|label| (candidate, label))
                })
                .collect();
            let readout = options::option_choice(word, value)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{value} (custom)"));
            (FieldControl::Choice(choices), readout)
        } else if descriptor.minimum == 0 && descriptor.maximum == 1 {
            if matches!(value, 0 | 1) {
                (FieldControl::Toggle, String::new())
            } else {
                (FieldControl::Raw, value.to_string())
            }
        } else {
            let readout = if in_range {
                options::option_readout(&self.menu_panel, descriptor.control_id, value)
            } else {
                value.to_string()
            };
            (
                FieldControl::Range {
                    minimum: descriptor.minimum,
                    maximum: descriptor.maximum,
                },
                readout,
            )
        };
        FieldView {
            key: word as u16,
            caption,
            control,
            value,
            readout,
        }
    }

    pub(in crate::desktop) fn modern_option_set(&mut self, word: usize, value: i32) {
        if self.worker.busy() {
            return;
        }
        if let Some(editor) = &mut self.scheme_panel.options
            && let Err(error) = editor.edit(&[(word, value)])
        {
            self.data_message = error;
        }
    }

    /// The 38 weapon rows' original names.
    pub(in crate::desktop) fn modern_weapon_names(&self) -> Vec<String> {
        WeaponRowId::iter()
            .map(|row| {
                self.menu_panel
                    .original_string(4900 + row.index() as u16)
                    .map(str::to_owned)
                    .unwrap_or_else(|| weapons::weapon_name(row))
            })
            .collect()
    }

    /// One weapon's page: its controls in the original display order.
    pub(in crate::desktop) fn modern_weapon_fields(&self, row: usize) -> Vec<FieldView> {
        let (Ok(row), Some(editor)) = (WeaponRowId::new(row), self.weapon_editor.as_ref()) else {
            return Vec::new();
        };
        let template = self.menu_panel.original_template(4900 + row.index() as u16);
        weapons::page_words(row, template)
            .into_iter()
            .filter_map(|word| {
                let word = WeaponWordId::new(usize::from(word)).ok()?;
                let control = weapon_controls().find(|control| control.word == word)?;
                let caption = self
                    .menu_panel
                    .original_string(control.base_id)
                    .map(str::to_owned)
                    .unwrap_or_else(|| weapon_setting_label(control.field).to_owned());
                let raw = editor.working().word(row, word);
                let field = if let Some(range) = control.editor_range {
                    let value = raw as i32;
                    FieldView {
                        key: control.input_id,
                        caption,
                        control: FieldControl::Range {
                            minimum: range.minimum,
                            maximum: range.maximum,
                        },
                        value,
                        readout: weapons::readout(&self.menu_panel, control.input_id, value),
                    }
                } else {
                    let states = template.map_or(Some(2), |template| {
                        template
                            .automatic_check_states
                            .get(&u32::from(control.input_id))
                            .copied()
                    });
                    let toggle = states == Some(2) && raw < 2;
                    FieldView {
                        key: control.input_id,
                        caption,
                        control: if toggle {
                            FieldControl::Toggle
                        } else {
                            FieldControl::Raw
                        },
                        value: raw as i32,
                        readout: if toggle {
                            String::new()
                        } else {
                            format!("{raw:#010x}")
                        },
                    }
                };
                Some(field)
            })
            .collect()
    }

    /// Edit one weapon control through the editor's checked transactions.
    pub(in crate::desktop) fn modern_weapon_set(&mut self, row: usize, input_id: u16, value: i32) {
        if self.worker.busy() {
            return;
        }
        let (Ok(row), Some(editor)) = (WeaponRowId::new(row), self.weapon_editor.as_mut()) else {
            return;
        };
        let Some(control) = weapon_controls().find(|control| control.input_id == input_id) else {
            return;
        };
        let result = if control.editor_range.is_some() {
            editor.edit_control(row, input_id, value)
        } else {
            editor.edit_words(&[(row, control.word, value as u32)])
        };
        if let Err(error) = result {
            self.data_message = error;
        }
    }

    pub(in crate::desktop) fn modern_scheme_undo(&mut self, kind: SchemeKind, redo: bool) {
        if self.worker.busy() {
            return;
        }
        match (kind, redo) {
            (SchemeKind::Options, false) => {
                self.scheme_panel.options.as_mut().map(OptionEditor::undo);
            }
            (SchemeKind::Options, true) => {
                self.scheme_panel.options.as_mut().map(OptionEditor::redo);
            }
            (SchemeKind::Weapons, false) => {
                self.weapon_editor.as_mut().map(|editor| editor.undo());
            }
            (SchemeKind::Weapons, true) => {
                self.weapon_editor.as_mut().map(|editor| editor.redo());
            }
        }
    }

    /// The user-copy name the next save uses.
    pub(in crate::desktop) fn modern_scheme_name(&mut self) -> &mut String {
        &mut self.scheme_panel.name
    }

    /// Save the draft as a named user copy (the original Save as). A name in
    /// use asks for confirmation through `modern_scheme_status().overwrite`.
    pub(in crate::desktop) fn modern_scheme_save(
        &mut self,
        kind: SchemeKind,
    ) -> Result<(), String> {
        let name = self.scheme_panel.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 20 {
            return Err("Enter a scheme name of one to twenty characters.".to_owned());
        }
        self.scheme_panel.name = name;
        if self.reject_original_reserved_scheme_name(kind) {
            self.scheme_panel.frontend_reserved_name = None;
            let message = self
                .menu_panel
                .original_string(157)
                .unwrap_or("Choose a different name for the saved user scheme.")
                .to_owned();
            return Err(message);
        }
        self.request_original_scheme_save(kind, false)
    }

    /// Answer the replace-saved-copy question.
    pub(in crate::desktop) fn modern_scheme_overwrite(&mut self, replace: bool) {
        let Some(request) = self.scheme_panel.frontend_overwrite.take() else {
            return;
        };
        if replace && let Err(error) = self.submit_original_scheme_save(request) {
            self.data_message = error;
        }
    }

    /// Whether `name` is saved with exactly the current draft and no save is
    /// still running.
    pub(in crate::desktop) fn modern_scheme_saved(&self, kind: SchemeKind, name: &str) -> bool {
        self.scheme_panel.pending.is_none()
            && self.scheme_panel.frontend_save_wait.is_none()
            && self.scheme_panel.frontend_overwrite.is_none()
            && self.scheme_panel.library.copies().iter().any(|copy| {
                copy.kind == kind
                    && copy.name.eq_ignore_ascii_case(name)
                    && self.scheme_bytes(kind) == Some(copy.bytes())
            })
    }

    pub(in crate::desktop) fn modern_scheme_delete(&mut self, kind: SchemeKind, name: &str) {
        self.data_message = self
            .delete_original_user_scheme(kind, name)
            .map(|_| "Deleting the saved scheme…".to_owned())
            .unwrap_or_else(|error| error);
    }

    /// Keep the edits (the original Apply), then leave. Applied in the
    /// Workshop, the scheme also becomes the next battle's ("Custom" on the
    /// Play screen) and is remembered between launches.
    pub(in crate::desktop) fn modern_scheme_apply(&mut self, kind: SchemeKind) {
        let view = View::LibraryFeature(match kind {
            SchemeKind::Options => EditorKind::Options,
            SchemeKind::Weapons => EditorKind::Weapons,
        });
        let workshop = self.shell.view() == view;
        let bytes = self.scheme_bytes(kind).map(<[u8]>::to_vec);
        match kind {
            SchemeKind::Options => self.apply_option_changes(),
            SchemeKind::Weapons => self.apply_weapon_changes(),
        }
        // Applying closes the editor; a refusal leaves it open.
        if workshop
            && self.shell.view() != view
            && let Some(bytes) = bytes
        {
            self.data_message = "Applied. Your next battles use this scheme.".to_owned();
            self.choose_workshop_scheme(kind, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_word_is_in_exactly_one_group() {
        let groups = options::option_group_words();
        assert_eq!(groups.len(), 7);
        for control in OPTION_CONTROLS {
            let count = groups
                .iter()
                .filter(|(_, _, words)| words.contains(&control.word))
                .count();
            assert_eq!(count, 1, "word {}", control.word);
        }
    }

    fn settle(desktop: &mut DesktopShell, ctx: &ui::Context) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while desktop.worker.busy() {
            desktop.poll_worker(ctx);
            assert!(
                std::time::Instant::now() < deadline,
                "{}",
                desktop.data_message
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        desktop.poll_worker(ctx);
    }

    #[test]
    fn a_game_file_loads_over_unapplied_edits_as_an_undoable_preset() {
        let data = crate::test_support::TestDirectory::with_files(
            "w2-modern-scheme-file",
            &crate::hotseat_match::synthetic_hotseat_files(),
        );
        let ctx = ui::Context::default();
        let mut desktop = DesktopShell::with_preferences(None, Ok(None));
        desktop.source = Some(std::sync::Arc::new(
            w2_assets::NativeDirectory::open(&*data).unwrap(),
        ));
        desktop
            .shell
            .enter(crate::shell::Destination::Library)
            .unwrap();
        desktop.shell.open_editor(EditorKind::Weapons).unwrap();
        let file = SchemeSource::Supplied("Weapons/Worms.wep".to_owned());
        desktop.modern_scheme_choose(SchemeKind::Weapons, &file);
        settle(&mut desktop, &ctx);
        let loaded = desktop.weapon_editor.as_ref().unwrap().bytes().to_vec();
        let row = w2_formats::weapon_scheme::WeaponRowId::new(0).unwrap();
        let (word, value) = w2_formats::weapon_scheme::weapon_controls()
            .find_map(|control| {
                let range = control.editor_range?;
                let current = desktop
                    .weapon_editor
                    .as_ref()?
                    .working()
                    .row(row)
                    .word(control.word);
                (current != range.maximum as u32).then_some((control.word, range.maximum as u32))
            })
            .unwrap();
        desktop
            .weapon_editor
            .as_mut()
            .unwrap()
            .edit_words(&[(row, word, value)])
            .unwrap();
        assert!(desktop.scheme_dirty(SchemeKind::Weapons));
        let choices = desktop.modern_scheme_choices(SchemeKind::Weapons);
        assert!(
            choices
                .iter()
                .any(|choice| choice.source == file && choice.enabled),
            "the game file stays selectable over unapplied edits"
        );
        let edited = desktop.scheme_bytes(SchemeKind::Weapons).unwrap().to_vec();
        desktop.modern_scheme_choose(SchemeKind::Weapons, &file);
        settle(&mut desktop, &ctx);
        let editor = desktop.weapon_editor.as_ref().unwrap();
        assert_eq!(
            editor.working().raw_bytes(),
            &loaded[..],
            "{}",
            desktop.data_message
        );
        assert!(editor.can_undo());
        desktop.weapon_editor.as_mut().unwrap().undo();
        assert_eq!(
            desktop.scheme_bytes(SchemeKind::Weapons).unwrap(),
            &edited[..]
        );
        assert!(!desktop.scheme_panel.load_over_draft);
    }
}
