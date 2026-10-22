use super::*;
use crate::team_library::{FILE_NAME, TeamStore};

impl DesktopShell {
    pub(in crate::desktop) fn team_store(&self) -> Result<TeamStore, String> {
        let (directory, roots) =
            self.editor_storage("User storage is unavailable. Teams can be used for this run.")?;
        TeamStore::new(directory, roots)
    }
    pub(super) fn load_team_library(&mut self) {
        let result = self.team_store().and_then(|store| {
            self.worker.load_content(store.content().clone(), |bytes| {
                TeamLibrary::decode(bytes).map(|_| ())
            })
        });
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.team_panel.pending = Some(ContentOperation::Load);
                self.team_panel.message = "Loading saved team library…".to_owned();
            }
            Err(error) => self.team_panel.message = error,
        }
    }
    pub(super) fn save_team_library(&mut self) {
        let mut snapshot = None;
        let result = self
            .team_panel
            .commit_fields()
            .and_then(|()| self.team_store())
            .and_then(|store| {
                let library = self.team_panel.editor.library().clone();
                let bytes = library.encode();
                snapshot = Some(library);
                self.worker
                    .save_content(store.content().clone(), bytes, |bytes| {
                        TeamLibrary::decode(bytes).map(|_| ())
                    })
            });
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.team_panel.pending = Some(ContentOperation::Save(
                    snapshot.expect("captured save owner"),
                ));
                self.team_panel.message = "Saving team library…".to_owned();
            }
            Err(error) => self.team_panel.message = error,
        }
    }
    /// Named success-arm adoption; the parent's existing error and cancellation
    /// reporting remains the single generic worker error path.
    pub(in crate::desktop) fn accept_team_library_content(
        &mut self,
        inspection: &Inspection,
    ) -> bool {
        let in_teams = matches!(
            self.shell.view(),
            View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
        );
        if self.team_panel.pending.is_none() && !in_teams {
            return false;
        }
        match inspection {
            Inspection::ContentLoaded { name, bytes }
                if name == FILE_NAME
                    && matches!(self.team_panel.pending, Some(ContentOperation::Load)) =>
            {
                self.team_panel.pending = None;
                match bytes.as_deref().map(TeamLibrary::decode).transpose() {
                    Ok(Some(library)) => {
                        self.team_panel.frontend_library_ready = true;
                        self.team_panel.editor = TeamEditor::new(library);
                        self.team_panel.slots = [None; 6];
                        let first = self
                            .team_panel
                            .editor
                            .library()
                            .teams()
                            .first()
                            .map(|team| team.id());
                        self.team_panel.select(first);
                        self.restore_team_slots();
                        self.team_panel.message = "Saved team library restored.".to_owned();
                    }
                    Ok(None) => {
                        self.team_panel.frontend_library_ready = true;
                        if self.team_panel.install_starter_teams() {
                            // Open the first team, as a restored library does,
                            // so the editor never depends on which of the load
                            // and an earlier selection finished first.
                            if in_teams {
                                let first = self
                                    .team_panel
                                    .editor
                                    .library()
                                    .teams()
                                    .first()
                                    .map(|team| team.id());
                                self.team_panel.select(first);
                            }
                        } else {
                            self.team_panel.message =
                                "No saved team library yet. Existing teams retained.".to_owned();
                        }
                    }
                    Err(error) => self.team_panel.message = error,
                }
                true
            }
            Inspection::ContentSaved { name }
                if name == FILE_NAME
                    && matches!(self.team_panel.pending, Some(ContentOperation::Save(_))) =>
            {
                let Some(ContentOperation::Save(snapshot)) = self.team_panel.pending.take() else {
                    unreachable!("checked pending save");
                };
                self.team_panel.editor.saved_snapshot(snapshot);
                self.team_panel.message =
                    "Team library saved. These teams will be available after restarting."
                        .to_owned();
                if std::mem::take(&mut self.team_panel.back_after_save) {
                    self.back();
                }
                true
            }
            _ => false,
        }
    }
    /// A saved-library load superseded by navigation (opening Teams while
    /// Setup's load is still unpolled) is started again when teams are next
    /// needed; otherwise the run would continue without the saved teams.
    pub(in crate::desktop) fn retry_cancelled_team_load(&mut self) {
        if matches!(self.team_panel.pending, Some(ContentOperation::Load)) {
            self.team_panel.pending = None;
            self.team_panel.initialized = false;
        }
    }
    pub(super) fn finish_team_storage_error(&mut self) {
        // The root already polled the shared worker before drawing this route.
        // A successful named completion cleared pending in its dispatch arm.
        if self.team_panel.pending.is_some() && !self.worker.busy() {
            self.team_panel.pending = None;
            self.team_panel.back_after_save = false;
            self.team_panel.message = format!("{} Existing teams retained.", self.data_message);
        }
    }
    pub(in crate::desktop) fn team_editor_back(&mut self) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
        ) {
            return true;
        }
        self.finish_team_storage_error();
        if matches!(self.team_panel.pending, Some(ContentOperation::Save(_))) {
            self.team_panel.back_after_save = true;
            self.team_panel.message = "Finishing the requested team save…".to_owned();
            return false;
        }
        self.team_panel.pending = None;
        self.team_panel.cancel();
        true
    }
}
