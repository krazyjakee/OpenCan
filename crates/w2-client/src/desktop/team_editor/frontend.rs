//! Original setup's Create/right-click actions use the existing team transaction.
use super::*;
use crate::StringErr;

pub(super) struct PendingTeam {
    index: Option<usize>,
    pool: Vec<u8>,
    source: Option<Arc<NativeDirectory>>,
    root: Option<PathBuf>,
    discovery_revision: u64,
}

impl DesktopShell {
    pub(super) fn random_original_team_names(
        &mut self,
        fields: &mut TeamFields,
        worm: Option<usize>,
    ) -> Result<(), String> {
        if self.worker.busy()
            || !matches!(
                self.shell.view(),
                View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
            )
            || self.team_panel.selected.is_none()
        {
            return Err(
                "Finish the current operation and select a team before choosing random names."
                    .to_owned(),
            );
        }
        self.roll_original_team_names(fields, worm)?;
        self.team_panel.message =
            "Random names chosen. Keep or save the team edits to accept them.".to_owned();
        Ok(())
    }

    /// Draw names from the original random list into `fields` (the team name
    /// and all eight worms, or one worm). Shared by the original form and the
    /// modern Teams screen.
    pub(in crate::desktop) fn roll_original_team_names(
        &mut self,
        fields: &mut TeamFields,
        worm: Option<usize>,
    ) -> Result<(), String> {
        if worm.is_some_and(|index| index >= 8) {
            return Err("Choose one of the eight stored worm names.".to_owned());
        }
        let previous = self.frontend_random_snapshot();
        let mut random = previous;
        let names = self.menu_panel.random_names().ok_or("Original random names are missing. Reimport frontend resources in Settings; your names are retained.")?;
        let mut next = fields.clone();
        if let Some(index) = worm {
            next.worms[index] = display_narrow(names.choose(&mut random));
        } else {
            // 482e1c calls 482fae for Team first, then Worm1 through Worm8.
            next.name = display_narrow(names.choose(&mut random));
            for name in &mut next.worms {
                *name = display_narrow(names.choose(&mut random));
            }
        }
        if !self.commit_frontend_random(previous, random) {
            return Err("Another frontend action changed the random stream. Retry; your names are retained.".to_owned());
        }
        *fields = next;
        Ok(())
    }

    pub(in crate::desktop) fn original_team_return_index(&self) -> Option<usize> {
        let team = self
            .team_panel
            .editor
            .library()
            .team(self.team_panel.selected?)
            .ok()?;
        self.shell
            .imported_teams()?
            .pool()
            .records()
            .position(|record| record.raw_bytes() == team.record().raw_bytes())
    }

    pub(in crate::desktop) fn original_team_escape(&mut self) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
        ) {
            return false;
        }
        if self.team_panel.frontend_delete.take().is_some() {
            return true;
        }
        if std::mem::take(&mut self.team_panel.frontend_reload) {
            return true;
        }
        if self.team_panel.frontend_more {
            self.team_panel.frontend_more = false;
            self.team_panel.frontend_restore_file = None;
            self.team_panel.frontend_restore_bank = self.team_panel.frontend_more_from_bank;
            self.team_panel.frontend_restore_more = !self.team_panel.frontend_more_from_bank;
            return true;
        }
        false
    }
    pub(in crate::desktop) fn cancel_original_team_request(&mut self) {
        self.team_panel.frontend_request = None;
    }
    pub(in crate::desktop) fn finish_original_team_request(&mut self) {
        if self.team_panel.frontend_request.is_none() || self.worker.busy() {
            return;
        }
        let failed = self.team_panel.pending.is_some() || !self.team_panel.frontend_library_ready;
        self.finish_team_storage_error();
        let request = self
            .team_panel
            .frontend_request
            .take()
            .expect("pending original team request");
        let same_source = match (&request.source, &self.source) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if failed {
            self.data_message = self.team_panel.message.clone();
            return;
        }
        if self.shell.view() != View::Setup
            || !same_source
            || self.selected_root != request.root
            || self.discovery_revision != request.discovery_revision
            || self
                .shell
                .imported_teams()
                .map(|pool| pool.raw_bytes())
                .unwrap_or(&[])
                != request.pool.as_slice()
        {
            return;
        }
        if let Err(error) = self.open_original_team_details(request.index) {
            self.data_message = error;
        }
    }

    pub(in crate::desktop) fn open_original_team_details(
        &mut self,
        index: Option<usize>,
    ) -> Result<(), String> {
        if self.shell.view() != View::Setup || self.worker.busy() {
            return Err("Finish loading before editing a team from Setup.".to_owned());
        }
        let records = self
            .shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .map(|record| record.raw_bytes().to_vec())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if index.is_some_and(|index| index >= records.len()) {
            return Err("This team is no longer in the setup pool.".to_owned());
        }
        // Load the actual saved library before merging a caller's pool. A new
        // form must never replace unseen saved teams when the user later saves.
        if !self.team_panel.frontend_library_ready && self.walk_preferences.is_some() {
            self.team_panel.initialized = true;
            self.load_team_library();
            if self.team_panel.pending.is_some() {
                self.data_message = self.team_panel.message.clone();
                self.team_panel.frontend_request = Some(PendingTeam {
                    index,
                    pool: records.concat(),
                    source: self.source.clone(),
                    root: self.selected_root.clone(),
                    discovery_revision: self.discovery_revision,
                });
                return Ok(());
            }
            return Err(self.team_panel.message.clone());
        }
        let mut editor = self.team_panel.editor.clone();
        let missing = records
            .iter()
            .filter(|record| {
                !editor
                    .library()
                    .teams()
                    .iter()
                    .any(|team| team.record().raw_bytes() == record.as_slice())
            })
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            editor.import(&missing)?;
        }
        let selected = match index {
            Some(index) => editor
                .library()
                .teams()
                .iter()
                .find(|team| team.record().raw_bytes() == records[index].as_slice())
                .map(|team| team.id())
                .ok_or("Team details could not be reconciled.")?,
            None => editor.create()?,
        };
        let mut shell = self.shell.clone();
        shell.open_editor(EditorKind::Teams).string_err()?;
        self.shell = shell;
        self.team_panel.editor = editor;
        self.team_panel.initialized = true;
        self.team_panel.frontend_more = false;
        self.team_panel.frontend_delete = None;
        self.team_panel.frontend_reload = false;
        self.team_panel.frontend_restore_file = None;
        self.restore_team_slots();
        self.team_panel.select(Some(selected));
        self.install_team_bank_picker(crate::desktop::bank_editor::draw_picker);
        Ok(())
    }
}

mod files;
mod form;
