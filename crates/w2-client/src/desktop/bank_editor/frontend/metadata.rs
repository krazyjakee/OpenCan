use super::*;

/// A modal draft, never the accepted library. The source snapshot prevents an
/// old sample form from applying to a newly loaded or otherwise changed bank.
pub(super) struct Metadata {
    library: BankLibrary,
    bank: u64,
    phrase: usize,
    name: String,
    sample: String,
    description: String,
    source: Option<Arc<NativeDirectory>>,
    root: Option<PathBuf>,
    discovery_revision: u64,
}

impl DesktopShell {
    pub(super) fn begin_original_bank_metadata(&mut self) {
        if self.worker.busy() {
            return;
        }
        let Some(bank) = self.bank_panel.selected else {
            return;
        };
        self.bank_panel.frontend.metadata = Some(Metadata {
            library: self.bank_panel.editor.library().clone(),
            bank,
            phrase: self.bank_panel.phrase,
            name: self.bank_panel.name.clone(),
            sample: self.bank_panel.phrase_name.clone(),
            description: self.bank_panel.description.clone(),
            source: self.source.clone(),
            root: self.selected_root.clone(),
            discovery_revision: self.discovery_revision,
        });
        self.bank_panel.frontend.more = false;
    }

    fn apply_original_bank_metadata(&mut self) -> Result<(), String> {
        if self.worker.busy() {
            return Err("Wait for the current bank operation.".to_owned());
        }
        let form = self
            .bank_panel
            .frontend
            .metadata
            .as_ref()
            .ok_or("Open bank metadata first.")?;
        if !ownership::same_source(&form.source, &self.source)
            || form.root != self.selected_root
            || form.discovery_revision != self.discovery_revision
            || self.bank_panel.editor.library() != &form.library
            || self.bank_panel.selected != Some(form.bank)
            || self.bank_panel.phrase != form.phrase
        {
            return Err(
                "The selected bank or sample changed. Cancel and reopen metadata.".to_owned(),
            );
        }
        // The retained transaction checks byte lengths, names and duplicates
        // before installing anything. Raw catalogue/WAV mappings remain intact.
        self.bank_panel.editor.edit_metadata(
            form.bank,
            &form.name,
            form.phrase,
            &form.sample,
            &form.description,
        )?;
        let (bank, phrase) = (form.bank, form.phrase);
        self.bank_panel.select(Some(bank), phrase);
        self.bank_panel.frontend.metadata = None;
        self.bank_panel.frontend.restore_more = true;
        self.bank_panel.message =
            "Metadata applied to the working bank. Save the library to retain it.".to_owned();
        Ok(())
    }

    pub(super) fn original_bank_metadata(&mut self, ctx: &ui::Context) {
        let Some(form) = self.bank_panel.frontend.metadata.as_mut() else {
            return;
        };
        let busy = self.worker.busy();
        let response = ui::Modal::new(ui::Id::new("original-bank-metadata")).show(ctx, |ui| {
            controls::classic_style(ui);
            controls::modern_text_style(ui);
            ui.set_width(390.0);
            ui.label("Bank and selected sample");
            controls::text_field(
                ui,
                "Bank display name",
                "bank-metadata-name",
                &mut form.name,
                32,
                380.0,
                !busy,
            );
            controls::text_field(
                ui,
                "Sample display name",
                "bank-metadata-sample",
                &mut form.sample,
                255,
                380.0,
                !busy,
            );
            controls::text_field(
                ui,
                "Sample description",
                "bank-metadata-description",
                &mut form.description,
                4096,
                380.0,
                !busy,
            );
            if let Ok(bank) = form.library.bank(form.bank) {
                ui.label(format!("Assignment: {}", bank.assignment_name()));
                if let Some(sample) = bank.phrases().get(form.phrase) {
                    ui.label(format!("WAV: {}", sample.filename));
                }
            }
            controls::status(ui, &self.bank_panel.message);
            ui.horizontal_wrapped(|ui| {
                let apply = bank_enabled(ui, !busy, "Apply metadata");
                let cancel = bank_button(ui, "Cancel metadata");
                controls::default_focus(ui, &cancel);
                (apply.clicked(), cancel.clicked())
            })
            .inner
        });
        if response.inner.0 {
            if let Err(error) = self.apply_original_bank_metadata() {
                self.bank_panel.message = error;
            }
        } else if response.inner.1 || response.should_close() {
            self.bank_panel.frontend.metadata = None;
            self.bank_panel.frontend.restore_more = true;
        }
    }
}
