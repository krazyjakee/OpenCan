//! The Setup roster remembered between launches, by team-library identity:
//! pool positions change as teams are added or removed, identities do not.
use super::*;

impl DesktopShell {
    /// Setup has settled its first team choice: the saved library has loaded
    /// (or there is none) and Setup's default teams are in place.
    pub(in crate::desktop) fn setup_teams_settled(&self) -> bool {
        self.team_panel.setup_defaults_checked && self.team_panel.pending.is_none()
    }

    /// The team library has been read: its identities mean something.
    pub(in crate::desktop) fn setup_team_library_loaded(&self) -> bool {
        !self.team_panel.editor.library().teams().is_empty()
    }

    /// The selected Setup teams' library identities, in slot order. A team
    /// that is not in the library (a temporary starter team) is skipped.
    pub(in crate::desktop) fn setup_team_ids(&self) -> Vec<u64> {
        let Some(pool) = self.shell.imported_teams() else {
            return Vec::new();
        };
        let library = self.team_panel.editor.library().teams();
        self.shell
            .team_selectors()
            .into_iter()
            .filter_map(|selector| usize::try_from(selector).ok())
            .filter_map(|index| {
                let bytes = pool.pool().record(index).ok()?.raw_bytes().to_vec();
                // The pool is the library's own export, in library order.
                if let Some(team) = library.get(index)
                    && team.record().raw_bytes() == bytes.as_slice()
                {
                    return Some(team.id());
                }
                let mut matches = library
                    .iter()
                    .filter(|team| team.record().raw_bytes() == bytes.as_slice());
                let team = matches.next()?;
                matches.next().is_none().then(|| team.id())
            })
            .collect()
    }

    /// Select the library teams `ids` in Setup, in order, skipping teams that
    /// have since been deleted. Returns how many were selected; nothing
    /// changes when none remain.
    pub(in crate::desktop) fn select_setup_team_ids(
        &mut self,
        ids: &[u64],
    ) -> Result<usize, String> {
        let library = self.team_panel.editor.library();
        let mut selectors = [-1; 6];
        let mut slots = [None; 6];
        let mut count = 0;
        for id in ids {
            let Some(index) = library.teams().iter().position(|team| team.id() == *id) else {
                continue;
            };
            if count == 6 || selectors.contains(&(index as i32)) {
                continue;
            }
            selectors[count] = index as i32;
            slots[count] = Some(*id);
            count += 1;
        }
        if count == 0 {
            return Ok(0);
        }
        let import = crate::team_import::TeamImport::from_bytes(&library.pool_bytes())?;
        self.shell.import_teams(import, selectors)?;
        self.team_choices = selectors;
        self.team_panel.slots = slots;
        Ok(count)
    }
}
