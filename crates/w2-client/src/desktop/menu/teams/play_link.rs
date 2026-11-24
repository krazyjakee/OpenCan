//! Keeps Play's Setup team pool in sync with the saved team library while
//! editing a team from Play.

use super::*;

/// Setup's team pool as Teams sees it while editing for Play. Pool entries
/// are physical records; the library knows teams by ID. Records pair with
/// library teams by exact bytes (the original Setup's own reconciliation),
/// which holds because every save here rebuilds the pool from the library.
pub(super) struct PlayLink {
    records: Vec<Vec<u8>>,
    /// Each record's library team, once the library has loaded; `None` for a
    /// record the library never held.
    ids: Vec<Option<u64>>,
    /// Setup's selection: pool entries in slot order, with worm counts.
    selected: Vec<(usize, u8)>,
    /// What to open once the library is ready: a pool entry, or a new team.
    open: Option<Option<usize>>,
    /// A record the library lacked, opened as an unsaved team.
    adopted: Option<(usize, u64)>,
    /// A new team asked for by Play's picker; it joins Play once saved.
    created: Option<u64>,
}

/// Each pool record's library team by exact bytes. A library team answers
/// for one record at most, so identical records stay distinct.
pub(super) fn pool_ids(records: &[Vec<u8>], library: &[(u64, &[u8])]) -> Vec<Option<u64>> {
    let mut taken = Vec::new();
    records
        .iter()
        .map(|record| {
            let id = library
                .iter()
                .find(|(id, bytes)| *bytes == record.as_slice() && !taken.contains(id))
                .map(|(id, _)| *id);
            taken.extend(id);
            id
        })
        .collect()
}

/// Setup's pool rebuilt over the library: the library's teams in order, then
/// the records it never held (`links` of `None`). Returns those records'
/// entries and the selection's new pool indices; deleted teams drop out.
pub(super) fn rebuild_pool(
    library: &[u64],
    links: &[Option<u64>],
    selected: &[(usize, u8)],
) -> (Vec<usize>, Vec<(usize, u8)>) {
    let extras: Vec<usize> = links
        .iter()
        .enumerate()
        .filter(|(_, id)| id.is_none())
        .map(|(at, _)| at)
        .collect();
    let selection = selected
        .iter()
        .filter_map(|(entry, worms)| {
            let index = match links.get(*entry)? {
                Some(id) => library.iter().position(|team| team == id)?,
                None => library.len() + extras.iter().position(|at| at == entry)?,
            };
            Some((index, *worms))
        })
        .collect();
    (extras, selection)
}

impl DesktopShell {
    /// Open Teams over Play on pool entry `index`'s team, or on a new team
    /// (None) that joins Play's selection once saved.
    pub(in crate::desktop) fn menu_edit_setup_team(&mut self, index: Option<usize>) {
        let records = self
            .shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .map(|record| record.raw_bytes().to_vec())
                    .collect()
            })
            .unwrap_or_default();
        let selected = self
            .shell
            .team_selectors()
            .into_iter()
            .filter_map(|selector| usize::try_from(selector).ok())
            .zip(self.hotseat_options.worms_per_team)
            .collect();
        self.menu.teams.play = Some(PlayLink {
            records,
            ids: Vec::new(),
            selected,
            open: Some(index),
            adopted: None,
            created: None,
        });
        self.menu.request(Request::Go(Screen::Teams));
    }

    /// Play's request, once the library is ready: pair Setup's pool with
    /// library teams, then open the chosen one (adopting a record the library
    /// lacks) or start a new team.
    pub(super) fn teams_open_for_play(&mut self, kit: &mut Kit) {
        let Some(link) = self.menu.teams.play.as_ref() else {
            return;
        };
        let Some(target) = link.open else {
            return;
        };
        let ids = {
            let library: Vec<(u64, &[u8])> = self
                .menu_team_library()
                .teams()
                .iter()
                .map(|team| (team.id(), team.record().raw_bytes()))
                .collect();
            pool_ids(&link.records, &library)
        };
        let record = target.and_then(|entry| link.records.get(entry).cloned());
        let found = target.and_then(|entry| ids.get(entry).copied().flatten());
        if let Some(link) = self.menu.teams.play.as_mut() {
            link.ids = ids;
            link.open = None;
        }
        match (target, found, record) {
            (Some(_), Some(id), _) => self.menu_team_revert(Some(id)),
            (Some(entry), None, Some(record)) => match self.menu_team_adopt(&record) {
                Ok(id) => {
                    if let Some(link) = self.menu.teams.play.as_mut() {
                        link.adopted = Some((entry, id));
                    }
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't open this team", &error);
                }
            },
            (Some(_), None, None) => {}
            (None, _, _) => {
                self.teams_apply(kit, Intent::New);
                let created = self
                    .menu_team_selected()
                    .filter(|id| self.menu_team_controller_editable(*id));
                if let Some(link) = self.menu.teams.play.as_mut() {
                    link.created = created;
                }
            }
        }
    }

    /// After a save, rebuild Setup's pool from the library so Play shows the
    /// edits, keeps its selection and gains the team its picker asked for.
    pub(super) fn teams_refresh_play(&mut self, kit: &mut Kit) {
        if self.shell.view() != View::Setup {
            return;
        }
        let Some(link) = self
            .menu
            .teams
            .play
            .as_ref()
            .filter(|link| link.open.is_none())
        else {
            return;
        };
        let library = self.menu_team_library();
        let teams: Vec<u64> = library.teams().iter().map(|team| team.id()).collect();
        // An adopted record stands for its library team only once saved.
        let links: Vec<Option<u64>> = link
            .ids
            .iter()
            .enumerate()
            .map(|(entry, id)| match link.adopted {
                Some((adopted, team)) if adopted == entry && teams.contains(&team) => Some(team),
                _ => *id,
            })
            .collect();
        let (extras, mut selection) = rebuild_pool(&teams, &links, &link.selected);
        if let Some(index) = link
            .created
            .and_then(|id| teams.iter().position(|team| *team == id))
            && selection.len() < 6
            && !selection.iter().any(|(at, _)| *at == index)
        {
            // As adding a team in Setup: the current count, within the limit.
            let maximum = [8, 6, 4, 3, 3][(selection.len() + 1).clamp(2, 6) - 2];
            let worms = self.hotseat_options.worms_per_team[0].clamp(1, maximum);
            selection.push((index, worms));
        }
        let mut records: Vec<Vec<u8>> = library
            .teams()
            .iter()
            .map(|team| team.record().raw_bytes().to_vec())
            .collect();
        records.extend(extras.iter().map(|entry| link.records[*entry].clone()));
        let ids = teams
            .iter()
            .map(|id| Some(*id))
            .chain(extras.iter().map(|_| None))
            .collect();
        let mut selectors = [-1; 6];
        for (slot, (index, _)) in selection.iter().enumerate() {
            selectors[slot] = *index as i32;
        }
        let result = crate::team_import::TeamImport::from_bytes(&records.concat())
            .and_then(|import| self.shell.import_teams(import, selectors));
        match result {
            Ok(()) => {
                self.team_choices = selectors;
                self.hotseat_options.worms_per_team =
                    std::array::from_fn(|slot| selection.get(slot).map_or(0, |(_, worms)| *worms));
                self.menu.teams.play = Some(PlayLink {
                    records,
                    ids,
                    selected: selection,
                    open: None,
                    adopted: None,
                    created: None,
                });
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Play's teams weren't updated", &error);
            }
        }
    }
}
