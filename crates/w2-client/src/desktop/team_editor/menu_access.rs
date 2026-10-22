//! The modern Teams screen's door into the same team-library transaction the
//! original panel uses: lazy load, one draft at a time, Save writes the whole
//! library through the existing background store.
use super::*;

/// Where the saved team library stands for the modern Teams screen.
pub(in crate::desktop) enum MenuTeamLibrary {
    Loading,
    Ready,
    Failed(String),
}

impl DesktopShell {
    /// Load the saved library once, exactly as the original panel does on
    /// first open. Without user storage the starter teams serve this run.
    pub(in crate::desktop) fn menu_team_library_status(&mut self) -> MenuTeamLibrary {
        self.finish_team_storage_error();
        if matches!(self.team_panel.pending, Some(ContentOperation::Load)) {
            return MenuTeamLibrary::Loading;
        }
        if self.team_panel.frontend_library_ready {
            return MenuTeamLibrary::Ready;
        }
        if self.worker.busy() {
            return MenuTeamLibrary::Loading;
        }
        if !self.team_panel.initialized {
            self.team_panel.initialized = true;
            if self.walk_preferences.is_some() {
                self.load_team_library();
                return if self.team_panel.pending.is_some() {
                    MenuTeamLibrary::Loading
                } else {
                    MenuTeamLibrary::Failed(self.team_panel.message.clone())
                };
            }
        }
        if self.walk_preferences.is_none() {
            self.team_panel.install_starter_teams();
            return MenuTeamLibrary::Ready;
        }
        MenuTeamLibrary::Failed(self.team_panel.message.clone())
    }

    /// Try the saved library again after a failed load.
    pub(in crate::desktop) fn menu_team_library_retry(&mut self) {
        if !self.worker.busy() && self.team_panel.pending.is_none() {
            self.team_panel.initialized = true;
            self.load_team_library();
        }
    }

    pub(in crate::desktop) fn menu_team_library(&self) -> &TeamLibrary {
        self.team_panel.editor.library()
    }

    pub(in crate::desktop) fn menu_team_selected(&self) -> Option<u64> {
        self.team_panel.selected
    }

    /// The draft being edited for the selected team.
    pub(in crate::desktop) fn menu_team_fields(&self) -> Option<TeamFields> {
        self.team_panel.fields.clone()
    }

    pub(in crate::desktop) fn menu_team_set_fields(&mut self, fields: TeamFields) {
        if self.team_panel.selected.is_some() {
            self.team_panel.fields = Some(fields);
        }
    }

    /// A background save of the library is in flight.
    pub(in crate::desktop) fn menu_team_saving(&self) -> bool {
        matches!(self.team_panel.pending, Some(ContentOperation::Save(_)))
    }

    /// The working library differs from the saved one.
    pub(in crate::desktop) fn menu_team_dirty(&self) -> bool {
        self.team_panel.editor.dirty()
    }

    pub(in crate::desktop) fn menu_team_message(&self) -> &str {
        &self.team_panel.message
    }

    /// New, never-committed teams may still choose Human or Computer.
    pub(in crate::desktop) fn menu_team_controller_editable(&self, id: u64) -> bool {
        self.team_panel.editor.controller_kind_editable(id)
    }

    /// The difficulty a team gets when switched to Computer (original 480fd0
    /// keeps it apart from the Human/Computer choice; initially 50).
    pub(in crate::desktop) fn menu_team_cpu_memory(&self) -> i32 {
        self.team_panel.frontend_cpu_difficulty
    }

    pub(in crate::desktop) fn menu_team_remember_cpu(&mut self, cpu: i32) {
        if cpu != 0 {
            self.team_panel.frontend_cpu_difficulty = cpu;
        }
    }

    /// Drop unsaved edits and select `id` (or the first team). The screen
    /// keeps one draft at a time, so the working library returns to the
    /// saved one; without user storage only the draft and an uncommitted new
    /// team are dropped, since committed edits cannot be saved anywhere else.
    pub(in crate::desktop) fn menu_team_revert(&mut self, id: Option<u64>) {
        if self.menu_team_saving() {
            return;
        }
        if self.walk_preferences.is_some() {
            if self.team_panel.editor.dirty() {
                self.team_panel.editor.cancel();
            }
        } else if let Some(current) = self.team_panel.selected
            && self.team_panel.editor.controller_kind_editable(current)
        {
            let _ = self.team_panel.editor.delete(current);
        }
        let library = self.team_panel.editor.library();
        let id = id
            .filter(|id| library.team(*id).is_ok())
            .or_else(|| library.teams().first().map(|team| team.id()));
        self.team_panel.select(id);
    }

    /// Start a new team with the original defaults, dropping the current draft.
    pub(in crate::desktop) fn menu_team_create(&mut self) -> Result<u64, String> {
        self.menu_team_revert(self.team_panel.selected);
        let id = self.team_panel.editor.create()?;
        self.team_panel.select(Some(id));
        Ok(id)
    }

    /// Add a Setup pool record the library lacks as an unsaved team and select
    /// it, as the original team details reconcile their caller's pool. Save
    /// keeps it; leaving drops it like any other unsaved edit.
    pub(in crate::desktop) fn menu_team_adopt(&mut self, record: &[u8]) -> Result<u64, String> {
        self.menu_team_revert(self.team_panel.selected);
        let id = *self
            .team_panel
            .editor
            .import(record)?
            .first()
            .ok_or("This team could not be opened.")?;
        self.team_panel.select(Some(id));
        Ok(id)
    }

    /// Commit the draft through the library's own validation and save the
    /// library. True when a background save started; false when user storage
    /// is unavailable and the team is kept for this run only.
    pub(in crate::desktop) fn menu_team_save(&mut self) -> Result<bool, String> {
        let (Some(id), Some(fields)) = (self.team_panel.selected, self.team_panel.fields.clone())
        else {
            return Err("Choose a team first.".to_owned());
        };
        if fields.name.trim().is_empty() {
            return Err("Give the team a name.".to_owned());
        }
        let taken = self.team_panel.editor.library().teams().iter().any(|team| {
            let record = team.record();
            team.id() != id
                && display_narrow(record.team_name().unwrap_or(record.team_name_window()))
                    .to_lowercase()
                    == fields.name.to_lowercase()
        });
        if taken {
            return Err("Another team already has this name.".to_owned());
        }
        if self.walk_preferences.is_none() {
            self.team_panel.commit_fields()?;
            self.team_panel.select(Some(id));
            return Ok(false);
        }
        self.save_team_library();
        if self.team_panel.pending.is_none() {
            return Err(self.team_panel.message.clone());
        }
        self.team_panel.select(Some(id));
        Ok(true)
    }

    /// Delete a team and save the library. A new, never-saved team is just
    /// discarded. True when a background save started.
    pub(in crate::desktop) fn menu_team_delete(&mut self, id: u64) -> Result<bool, String> {
        if self.team_panel.editor.controller_kind_editable(id) {
            self.team_panel.selected = Some(id);
            self.menu_team_revert(None);
            return Ok(false);
        }
        self.menu_team_revert(Some(id));
        self.team_panel.editor.delete(id)?;
        self.team_panel.select(None);
        if self.walk_preferences.is_none() {
            self.menu_team_revert(None);
            return Ok(false);
        }
        self.save_team_library();
        let started = self.team_panel.pending.is_some();
        let first = self
            .team_panel
            .editor
            .library()
            .teams()
            .first()
            .map(|team| team.id());
        self.team_panel.select(first);
        if started {
            Ok(true)
        } else {
            Err(self.team_panel.message.clone())
        }
    }
}
