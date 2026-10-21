use super::*;

/// Additional bank identities for the existing serialized SourceWorker. This
/// carries no job, storage, decoding or cancellation implementation of its own.
pub(in crate::desktop::bank_editor) struct OperationOwner {
    source: Option<Arc<NativeDirectory>>,
    root: Option<PathBuf>,
    discovery_revision: u64,
    user_source: Option<Arc<NativeDirectory>>,
    library: BankLibrary,
    saved: BankLibrary,
    selected: Option<u64>,
    phrase: usize,
    user_root: String,
    user_file: String,
    directory: Option<PathBuf>,
}

pub(super) fn same_source(
    a: &Option<Arc<NativeDirectory>>,
    b: &Option<Arc<NativeDirectory>>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

impl DesktopShell {
    pub(in crate::desktop::bank_editor) fn remember_bank_operation(&mut self) {
        self.bank_panel.frontend.operation_owner = Some(OperationOwner {
            source: self.source.clone(),
            user_source: self.bank_panel.user_source.clone(),
            root: self.selected_root.clone(),
            discovery_revision: self.discovery_revision,
            library: self.bank_panel.editor.library().clone(),
            selected: self.bank_panel.selected,
            saved: self.bank_panel.editor.saved_library().clone(),
            phrase: self.bank_panel.phrase,
            user_root: self.bank_panel.user_root.clone(),
            user_file: self.bank_panel.user_file.clone(),
            directory: self
                .walk_preferences
                .as_ref()
                .map(|store| store.directory().to_owned()),
        });
    }

    pub(in crate::desktop::bank_editor) fn bank_operation_current(&mut self) -> bool {
        let saving = matches!(self.bank_panel.pending, Some(Operation::Save(_)));
        let current = self
            .bank_panel
            .frontend
            .operation_owner
            .as_ref()
            .is_none_or(|owner| {
                same_source(&owner.source, &self.source)
                    && owner.root == self.selected_root
                    && owner.discovery_revision == self.discovery_revision
                    && same_source(&owner.user_source, &self.bank_panel.user_source)
                    && (if saving {
                        owner.saved == *self.bank_panel.editor.saved_library()
                    } else {
                        owner.library == *self.bank_panel.editor.library()
                            && owner.selected == self.bank_panel.selected
                            && owner.phrase == self.bank_panel.phrase
                    })
                    && owner.user_root == self.bank_panel.user_root
                    && owner.user_file == self.bank_panel.user_file
                    && owner.directory
                        == self
                            .walk_preferences
                            .as_ref()
                            .map(|store| store.directory().to_owned())
            });
        if !current {
            self.bank_panel.pending = None;
            self.bank_panel.frontend.operation_owner = None;
            self.bank_panel.frontend.open_after_save = false;
            self.bank_panel.back_after_save = false;
            self.bank_panel.pending_assignment = None;
            self.bank_panel.load_finished = true;
            self.bank_panel.message = "Bank operation source changed. Current banks, selected sample and assignments retained.".to_owned();
        }
        current
    }

    pub(in crate::desktop::bank_editor) fn original_bank_save_completed(&mut self, success: bool) {
        self.bank_panel.frontend.operation_owner = None;
        let open = std::mem::take(&mut self.bank_panel.frontend.open_after_save);
        if open && success && !self.bank_panel.editor.dirty() && !self.bank_panel.fields_changed {
            self.load_bank_library();
        }
    }
}
