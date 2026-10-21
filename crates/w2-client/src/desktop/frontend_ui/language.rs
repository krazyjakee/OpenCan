//! Presentation language never enters Shell, match configuration or replay.
use super::*;
use crate::language::LanguageDocument;
use crate::source::LanguageOperation;

struct Request {
    source: Arc<NativeDirectory>,
    root: PathBuf,
    revision: u64,
    id: u64,
}

#[derive(Default)]
pub(super) struct LanguagePanel {
    pub(super) document: Option<LanguageDocument>,
    bound_source: Option<Arc<NativeDirectory>>,
    attempted: bool,
    sequence: u64,
    pending: Option<Request>,
    message: String,
}

impl MenuPanel {
    pub(in crate::desktop) fn mission_language_label(&self, control: u32) -> Option<&str> {
        self.language
            .document
            .as_ref()?
            .mission_label(control)
            .filter(|text| !text.is_empty())
    }

    /// The selected original resource language, or `None` while the
    /// client's own labels are in use (the sound-bank editor follows it).
    pub(in crate::desktop) fn original_language(&self) -> Option<u16> {
        self.language
            .document
            .as_ref()
            .filter(|document| document.uses_original())
            .map(LanguageDocument::language)
    }
}

impl DesktopShell {
    fn language_cache(&self) -> Result<crate::profile_store::ContentStore, String> {
        let directory = self
            .walk_preferences
            .as_ref()
            .ok_or("No user configuration directory is available; accepted language is retained.")?
            .directory()
            .to_path_buf();
        self.user_storage_allowed(&directory)?;
        let root = self
            .selected_root
            .clone()
            .ok_or("Select the original data folder first.")?;
        LanguageDocument::cache_store(directory, root)
    }

    pub(in crate::desktop) fn maintain_frontend_language(&mut self) {
        let same_source = match (&self.source, &self.menu_panel.language.bound_source) {
            (Some(source), Some(bound)) => Arc::ptr_eq(source, bound),
            (None, None) => true,
            _ => false,
        };
        if !same_source {
            // Never expose a previous installation's strings after replacement.
            self.menu_panel.language.document = None;
            self.menu_panel.language.bound_source = self.source.clone();
            self.menu_panel.language.attempted = false;
            self.menu_panel.language.pending = None;
        }
        if !self.menu_panel.language.attempted
            && !self.worker.busy()
            && self.source.is_some()
            && self.selected_root.is_some()
        {
            self.menu_panel.language.attempted = true;
            if self.walk_preferences.is_some() {
                self.request_frontend_language(LanguageOperation::Restore);
            }
        }
    }

    fn request_frontend_language(&mut self, operation: LanguageOperation) {
        let result = (|| {
            let source = self
                .source
                .clone()
                .ok_or("Choose the original data folder first.")?;
            let root = self
                .selected_root
                .clone()
                .ok_or("Choose the original data folder first.")?;
            let cache = self.language_cache()?;
            let id =
                self.menu_panel.language.sequence.checked_add(1).ok_or(
                    "The language request limit has been reached; restart before retrying.",
                )?;
            self.worker
                .frontend_language(source.clone(), root.clone(), operation, cache, id)?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.menu_panel.language.sequence = id;
            self.menu_panel.language.bound_source = Some(source.clone());
            self.menu_panel.language.attempted = true;
            self.menu_panel.language.pending = Some(Request {
                source,
                root,
                revision: self.discovery_revision,
                id,
            });
            self.menu_panel.language.message =
                "Loading language data… Accepted text is retained.".to_owned();
            Ok::<_, String>(())
        })();
        if let Err(error) = result {
            self.menu_panel.language.message = error;
        }
    }

    pub(in crate::desktop) fn note_frontend_language_completion(&mut self, result: &WorkerPoll) {
        if self.menu_panel.language.pending.is_none() {
            return;
        }
        match result {
            WorkerPoll::Finished(Err(error)) => {
                self.menu_panel.language.pending = None;
                self.menu_panel.language.message = format!("Language not changed: {error}");
            }
            WorkerPoll::Cancelled => {
                self.menu_panel.language.pending = None;
                self.menu_panel.language.message =
                    "Language loading cancelled; accepted text is retained.".to_owned();
            }
            _ => {}
        }
    }

    pub(in crate::desktop) fn accept_frontend_language(
        &mut self,
        document: Option<LanguageDocument>,
        request: u64,
    ) {
        if self
            .menu_panel
            .language
            .pending
            .as_ref()
            .is_none_or(|pending| pending.id != request)
        {
            return;
        }
        let pending = self
            .menu_panel
            .language
            .pending
            .take()
            .expect("matching language request");
        if self.selected_root.as_ref() != Some(&pending.root)
            || self.discovery_revision != pending.revision
            || self
                .source
                .as_ref()
                .is_none_or(|source| !Arc::ptr_eq(source, &pending.source))
        {
            self.menu_panel.language.message =
                "Language result belongs to a previous folder; accepted text is retained."
                    .to_owned();
            return;
        }
        self.menu_panel.language.bound_source = Some(pending.source);
        self.menu_panel.language.attempted = true;
        self.menu_panel.language.document = document;
        self.menu_panel.language.message = if self.menu_panel.language.document.is_some() {
            "Language selection saved. Only available supplied labels change; missing labels use client text. Gameplay and resource identities are unchanged."
        } else { "No saved language selection. Import the selected frontend's language resources." }.to_owned();
    }

    pub(in crate::desktop) fn frontend_language_settings(&mut self, ui: &mut ui::Ui) {
        ui.separator();
        ui.heading("Language resources");
        ui.label("Import strings from the selected frontend.exe as data. LANGID identifies the resource tag, not a guarantee of translated content. Names and bank folders use the explicit Windows-1252 profile.");
        let busy = self.worker.busy();
        if ui
            .add_enabled(
                !busy && self.source.is_some(),
                ui::Button::new("Import language resources"),
            )
            .clicked()
        {
            self.request_frontend_language(LanguageOperation::Import(None));
        }
        let mut operation = None;
        if let Some(document) = &self.menu_panel.language.document {
            let current = if document.uses_original() {
                Some(document.language())
            } else {
                None
            };
            let mut selected = current;
            let response = ui
                .add_enabled_ui(!busy, |ui| {
                    ui::ComboBox::from_id_salt("frontend-language")
                        .selected_text(current.map_or_else(
                            || "Client labels".to_owned(),
                            |id| format!("Supplied LANGID {id}"),
                        ))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected, None, "Client labels");
                            for id in document.available_languages() {
                                ui.selectable_value(
                                    &mut selected,
                                    Some(*id),
                                    format!("Supplied LANGID {id}"),
                                );
                            }
                        })
                })
                .inner
                .response;
            if response.gained_focus()
                || (response.has_focus() && !response.interact_rect.contains_rect(response.rect))
            {
                response.scroll_to_me(Some(ui::Align::Center));
            }
            response.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::ComboBox, !busy, "Presentation language")
            });
            if selected != current && !busy {
                operation = Some(selected.map_or(LanguageOperation::ClientLabels, |id| {
                    LanguageOperation::Import(Some(id))
                }));
            }
        }
        if let Some(operation) = operation {
            self.request_frontend_language(operation);
        }
        if self
            .menu_panel
            .language
            .document
            .as_ref()
            .is_some_and(|document| {
                document.uses_original() && document.mission_label(0x835).is_none_or(str::is_empty)
            })
        {
            ui.label(
                "This LANGID has no supplied mission password label; the client label is used.",
            );
        }
        ui.label(&self.menu_panel.language.message);
        ui.label("Original Help/chat and release-specific code pages are not substituted. IME input is validated at each legacy field's encoded-byte boundary.");
    }
}
