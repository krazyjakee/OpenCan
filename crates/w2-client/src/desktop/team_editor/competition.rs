//!Native saved identities captured from the exact normal Setup selection.
use super::*;
use crate::round_series::competition::SeriesCompetitionCredit;
use crate::team_library::{CompetitionBinding, CompetitionCommit};

impl DesktopShell {
    pub(in crate::desktop) fn capture_competition_binding(
        &self,
        serial: u64,
    ) -> Result<CompetitionBinding, String> {
        if self.frontend_attract_active() {
            return Err(
                "Automatic demonstration games do not change saved team statistics.".to_owned(),
            );
        }
        let library = self.team_panel.editor.library();
        let store = self.team_store()?;
        if store.load()?.as_ref() != Some(library) {
            return Err(
                "Save your team library before starting to retain competition statistics."
                    .to_owned(),
            );
        }
        let selected = self
            .shell
            .imported_teams()
            .ok_or("Competition statistics require a checked selected team pool.")?
            .selected(self.shell.team_selectors())?;
        if selected.len() != self.shell.app().draft().teams.len() {
            return Err("Competition setup identities disagree.".to_owned());
        }
        let mut ids = Vec::with_capacity(selected.len());
        for (selected, app) in selected.iter().zip(&self.shell.app().draft().teams) {
            let mut matches = library
                .teams()
                .iter()
                .filter(|team| team.matches_competition_record(selected.record));
            let team = matches.next().ok_or("A selected team has no saved native library identity. Add and save it before starting to retain statistics.")?;
            if matches.next().is_some() {
                return Err("The selected team matches multiple saved library identities; statistics were not assigned by name.".to_owned());
            }
            ids.push((app.team, team.id()));
        }
        CompetitionBinding::new(
            library,
            &ids,
            serial.max(CompetitionBinding::next_id(library)),
        )
    }
    ///Read-only ranking projection for the current saved native identities.
    ///The frozen/source pool and its physical selectors remain untouched.
    pub(in crate::desktop) fn competition_ranking_pool(
        &self,
    ) -> Option<crate::team_import::TeamImport> {
        let source = self.shell.imported_teams()?;
        let mut bytes = source.raw_bytes().to_vec();
        for (index, record) in source.pool().records().enumerate() {
            let mut matches = self
                .team_panel
                .editor
                .library()
                .teams()
                .iter()
                .filter(|team| team.matches_competition_record(record));
            if let Some(team) = matches.next()
                && matches.next().is_none()
            {
                for at in [0x168, 0x16c, 0x178, 0x17c, 0x190, 0x194, 0x198] {
                    bytes[index * w2_formats::team::TEAM_RECORD_BYTES + at
                        ..index * w2_formats::team::TEAM_RECORD_BYTES + at + 4]
                        .copy_from_slice(&team.record().raw_bytes()[at..at + 4]);
                }
            }
        }
        crate::team_import::TeamImport::from_bytes(&bytes).ok()
    }
    pub(in crate::desktop) fn save_competition_credit(
        &mut self,
        binding: &CompetitionBinding,
        credit: &SeriesCompetitionCredit,
    ) -> Result<(), String> {
        if self.worker.busy() {
            return Err(
                "Finish the active storage operation, then retry saving team statistics."
                    .to_owned(),
            );
        }
        //Do not replace later unsaved editor work with a terminal snapshot.
        let staged = binding.stage(self.team_panel.editor.library(), credit)?;
        let commit: CompetitionCommit = self.team_store()?.commit_competition(binding, credit)?;
        //An acknowledged receipt can be retried after later unsaved edits.
        //The store still verifies its durable receipt, but that retry must
        //not reload an older editor snapshot over those unrelated changes.
        if !staged.already_credited {
            self.team_panel.editor = TeamEditor::new(commit.library);
            self.team_panel.select(self.team_panel.selected);
        }
        self.team_panel.message = "Competition statistics saved with the team library.".to_owned();
        Ok(())
    }
}
