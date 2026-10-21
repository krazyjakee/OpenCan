//! Confirmation state for the existing atomic scheme save service.
use super::*;
use crate::StringErr;

pub(in crate::desktop::scheme_editor) struct SaveConfirmation {
    kind: SchemeKind,
    name: String,
    bytes: Vec<u8>,
    legacy: bool,
    source: Option<Arc<NativeDirectory>>,
    root: Option<PathBuf>,
    discovery_revision: u64,
    directory: Option<PathBuf>,
}

impl SaveConfirmation {
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

impl DesktopShell {
    pub(super) fn cancel_original_scheme_save(&mut self) {
        if self.scheme_panel.frontend_save_wait.take().is_some()
            && matches!(self.scheme_panel.pending, Some(Operation::Load))
        {
            self.worker.cancel();
            self.scheme_panel.pending = None;
        }
        self.scheme_panel.frontend_overwrite = None;
    }

    pub(super) fn request_original_scheme_save(
        &mut self,
        kind: SchemeKind,
        legacy: bool,
    ) -> Result<(), String> {
        if self.worker.busy() {
            return Err("Wait for the current scheme operation.".to_owned());
        }
        let bytes = self
            .scheme_bytes(kind)
            .ok_or("Load a scheme before saving.")?
            .to_vec();
        SchemeCopy::new(&self.scheme_panel.name, kind, &bytes)?;
        let request = SaveConfirmation {
            kind,
            name: self.scheme_panel.name.clone(),
            bytes,
            legacy,
            source: self.source.clone(),
            root: self.selected_root.clone(),
            discovery_revision: self.discovery_revision,
            directory: self
                .walk_preferences
                .as_ref()
                .map(|store| store.directory().to_owned()),
        };
        if !legacy && !self.scheme_panel.library_loaded {
            self.start_scheme_library_load();
            if !self.worker.busy() {
                return Err(self.data_message.clone());
            }
            self.scheme_panel.frontend_save_wait = Some(request);
            self.data_message = "Checking saved scheme names before saving…".to_owned();
            return Ok(());
        }
        self.prepare_original_scheme_save(request)
    }

    fn original_scheme_save_current(&self, request: &SaveConfirmation) -> bool {
        let same_source = match (&request.source, &self.source) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        same_source
            && request.root == self.selected_root
            && request.discovery_revision == self.discovery_revision
            && active_kind(self.shell.view()) == Some(request.kind)
            && self.scheme_bytes(request.kind) == Some(request.bytes.as_slice())
            && self.scheme_panel.name == request.name
            && request.directory
                == self
                    .walk_preferences
                    .as_ref()
                    .map(|store| store.directory().to_owned())
    }

    fn prepare_original_scheme_save(&mut self, request: SaveConfirmation) -> Result<(), String> {
        if !self.original_scheme_save_current(&request) {
            return Err(
                "Scheme, name or source changed. Save again to confirm the current draft."
                    .to_owned(),
            );
        }
        let exists = if request.legacy {
            let copy = SchemeCopy::new(&request.name, request.kind, &request.bytes)?;
            self.scheme_store(Some(&copy))?
                .path()
                .try_exists()
                .string_err()?
        } else {
            self.scheme_panel.library.copies().iter().any(|copy| {
                copy.kind == request.kind && copy.name.to_lowercase() == request.name.to_lowercase()
            })
        };
        if exists {
            self.scheme_panel.frontend_save_as = false;
            self.scheme_panel.frontend_overwrite = Some(request);
            self.data_message =
                "An existing user scheme has that name. Confirm Replace or keep it.".to_owned();
            Ok(())
        } else {
            self.submit_original_scheme_save(request)
        }
    }

    pub(super) fn submit_original_scheme_save(
        &mut self,
        request: SaveConfirmation,
    ) -> Result<(), String> {
        if !self.original_scheme_save_current(&request) {
            return Err(
                "Scheme, name or source changed. Previous user scheme retained.".to_owned(),
            );
        }
        self.start_scheme_save(request.kind, request.legacy);
        if !self.worker.busy() {
            return Err(self.data_message.clone());
        }
        self.scheme_panel.frontend_save_as = false;
        self.scheme_panel.frontend_restore_save_as = !self.scheme_panel.frontend_more;
        Ok(())
    }

    pub(super) fn maintain_original_scheme_save(&mut self) {
        if self.worker.busy() {
            return;
        }
        if let Some(request) = self.scheme_panel.frontend_save_wait.take() {
            if !self.scheme_panel.library_loaded {
                return;
            }
            if let Err(error) = self.prepare_original_scheme_save(request) {
                self.data_message = error;
            }
        }
    }

    pub(super) fn original_scheme_overwrite(&mut self, ctx: &ui::Context) {
        let Some(request) = self.scheme_panel.frontend_overwrite.as_ref() else {
            return;
        };
        let response = ui::Modal::new(ui::Id::new("original-scheme-overwrite")).show(ctx, |ui| {
            controls::classic_style(ui);
            ui.label(format!("Replace saved user scheme {}?", request.name));
            controls::status(ui, &self.data_message);
            ui.horizontal(|ui| {
                let replace = ui.add_enabled(
                    !self.worker.busy(),
                    ui::Button::new("Replace saved user scheme"),
                );
                let keep = ui.button("Keep existing user scheme");
                controls::default_focus(ui, &keep);
                (replace.clicked(), keep.clicked())
            })
            .inner
        });
        if response.inner.0 {
            let request = self
                .scheme_panel
                .frontend_overwrite
                .take()
                .expect("current confirmation");
            if let Err(error) = self.submit_original_scheme_save(request) {
                self.data_message = error;
            }
            self.scheme_panel.frontend_restore_save_as = !self.scheme_panel.frontend_more;
        } else if response.inner.1 || response.should_close() {
            self.scheme_panel.frontend_overwrite = None;
            self.scheme_panel.frontend_restore_save_as = !self.scheme_panel.frontend_more;
        }
    }
}
