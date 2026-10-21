use super::*;

impl TeamPanel {
    pub(super) fn add_starter_teams(&mut self) -> Result<(), String> {
        let library = TeamLibrary::starter_teams();
        let import = crate::team_import::TeamImport::from_bytes(&library.pool_bytes())?;
        let ids = self.import(&import)?;
        self.slots = [Some(ids[0]), Some(ids[1]), None, None, None, None];
        self.select(None);
        self.message = "Player 1 and Player 2 are ready. Save the library to keep them.".to_owned();
        Ok(())
    }

    pub(super) fn install_starter_teams(&mut self) -> bool {
        // Missing storage must not replace edits made before a load completed.
        if !self.editor.library().teams().is_empty() || self.editor.dirty() {
            return false;
        }
        self.editor = TeamEditor::new(TeamLibrary::starter_teams());
        let teams = self.editor.library().teams();
        self.slots = [
            Some(teams[0].id()),
            Some(teams[1].id()),
            None,
            None,
            None,
            None,
        ];
        self.select(None);
        self.message =
            "Player 1 and Player 2 are ready to play. Choose a team to rename it.".to_owned();
        true
    }
}

impl DesktopShell {
    /// Load a user's existing teams before choosing defaults. Do this once for
    /// a fresh Setup; returning to Setup must retain explicit later choices.
    pub(in crate::desktop) fn prepare_initial_team_setup(&mut self) {
        self.finish_team_storage_error();
        if !self.team_panel.setup_defaults_checked {
            if self
                .shell
                .imported_teams()
                .is_some_and(|teams| !teams.pool().is_empty())
            {
                self.team_panel.setup_defaults_checked = true;
            } else if !self.worker.busy() && self.team_panel.pending.is_none() {
                if !self.team_panel.initialized {
                    self.team_panel.initialized = true;
                    if self.walk_preferences.is_some() {
                        self.load_team_library();
                    } else {
                        self.team_panel.install_starter_teams();
                        self.team_panel.setup_defaults_checked = true;
                        self.select_initial_library_teams();
                    }
                } else {
                    self.team_panel.setup_defaults_checked = true;
                    self.select_initial_library_teams();
                }
            }
        }
        self.maintain_quick_team_setup();
    }

    pub(in crate::desktop) fn initial_team_setup(&mut self, ui: &mut ui::Ui) {
        self.prepare_initial_team_setup();
        if let Some(import) = self.shell.imported_teams()
            && let Ok(selected) = import.selected(self.shell.team_selectors())
            && !selected.is_empty()
        {
            let names = selected
                .iter()
                .map(|team| display_narrow(team.record.team_name().expect("validated selection")))
                .collect::<Vec<_>>();
            ui.label(format!("Teams: {}", names.join(" vs ")));
        } else if self.team_panel.initialized {
            ui.label(&self.team_panel.message);
        }
    }

    fn select_initial_library_teams(&mut self) {
        let library = self.team_panel.editor.library();
        let Ok(import) = crate::team_import::TeamImport::from_bytes(&library.pool_bytes()) else {
            return;
        };
        let mut selectors = [-1; 6];
        let mut ids = [None; 6];
        let mut count = 0;
        for (index, team) in library.teams().iter().enumerate() {
            if team.record().cpu_raw() != 0 {
                continue;
            }
            let mut candidate = selectors;
            candidate[count] = index as i32;
            if import.selected(candidate).is_err() {
                continue;
            }
            selectors = candidate;
            ids[count] = Some(team.id());
            count += 1;
            if count == 2 {
                break;
            }
        }
        if count == 2 {
            match self.shell.import_teams(import, selectors) {
                Ok(()) => {
                    self.team_choices = selectors;
                    self.team_panel.slots = ids;
                    self.teams_summary =
                        "Two human teams selected. Open Teams to change them.".to_owned();
                }
                Err(error) => self.team_panel.message = error,
            }
        }
    }
}
