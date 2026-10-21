//! Quick-player menu entries select ordinary saved teams, never a second engine.
use super::*;
use crate::StringErr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum QuickTeams {
    Humans,
    HumanComputer,
    Computers,
}

impl QuickTeams {
    fn controllers(self) -> [bool; 2] {
        match self {
            Self::Humans => [false, false],
            Self::HumanComputer => [false, true],
            Self::Computers => [true, true],
        }
    }
}

fn select_teams(editor: &mut TeamEditor, kind: QuickTeams) -> Result<[i32; 6], String> {
    let mut selectors = [-1; 6];
    for (slot, computer) in kind.controllers().into_iter().enumerate() {
        let import = crate::team_import::TeamImport::from_bytes(&editor.library().pool_bytes())?;
        let existing = editor
            .library()
            .teams()
            .iter()
            .enumerate()
            .find(|(index, team)| {
                let cpu = team.record().cpu_raw();
                if selectors.contains(&(*index as i32))
                    || if computer {
                        !(1..=100).contains(&cpu)
                    } else {
                        cpu != 0
                    }
                {
                    return false;
                }
                let mut next = selectors;
                next[slot] = *index as i32;
                import.selected(next).is_ok()
            });
        let index = if let Some((index, _)) = existing {
            index
        } else {
            // 41dd68 supplies Easy/Good/Hard at 1/50/100. New names use the
            // ordinary editor and never change an existing controller kind.
            let (base, level) = match (computer, slot) {
                (false, 0) => ("Player 1", 0),
                (false, _) => ("Player 2", 0),
                (true, 0) => ("Computer Good", 50),
                (true, _) if kind == QuickTeams::HumanComputer => ("Computer Easy", 1),
                (true, _) => ("Computer Hard", 100),
            };
            let mut name = base.to_owned();
            for suffix in 1..=100 {
                if !editor.library().teams().iter().any(|team| {
                    team.record()
                        .team_name()
                        .is_ok_and(|bytes| bytes == name.as_bytes())
                }) {
                    break;
                }
                name = format!("{} {suffix}", &base[..base.len().min(12)]);
            }
            let id = editor.create()?;
            let mut fields = TeamFields::from_record(editor.library().team(id)?.record());
            fields.name = name;
            fields.cpu = level;
            fields.worms = std::array::from_fn(|worm| {
                format!("{} {}", if computer { "CPU" } else { "Worm" }, worm + 1)
            });
            editor.edit(id, &fields)?;
            editor.library().teams().len() - 1
        };
        selectors[slot] = index as i32;
    }
    crate::team_import::TeamImport::from_bytes(&editor.library().pool_bytes())?
        .selected(selectors)?;
    Ok(selectors)
}

impl DesktopShell {
    pub(in crate::desktop) fn open_quick_game(&mut self, teams: QuickTeams) {
        let result = (|| {
            if self.shell.view() == View::Home {
                self.shell.enter(Destination::Play).string_err()?;
            }
            self.shell.hotseat().string_err()
        })();
        match result {
            Ok(()) => {
                self.quick_start.requested_teams = Some(teams);
                self.request_quick_terrain();
                self.focus_hotseat = false;
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(in crate::desktop) fn maintain_quick_team_setup(&mut self) {
        let Some(kind) = self.quick_start.requested_teams else {
            return;
        };
        if self.shell.view() != View::Setup {
            self.quick_start.requested_teams = None;
            return;
        }
        if self.worker.busy() || self.team_panel.pending.is_some() {
            return;
        }
        // A shortcut must not replace an unseen saved library. Errors keep
        // both the previous selection and the prior on-disk library intact.
        if self.walk_preferences.is_some() && !self.team_panel.frontend_library_ready {
            if !self.team_panel.initialized {
                self.team_panel.initialized = true;
                self.load_team_library();
                return;
            }
            self.quick_start.requested_teams = None;
            self.data_message = format!(
                "Quick game could not load your teams. {}",
                self.team_panel.message
            );
            return;
        }
        let result = (|| {
            let mut editor = self.team_panel.editor.clone();
            if let (Some(id), Some(fields)) = (self.team_panel.selected, &self.team_panel.fields) {
                editor.edit(id, fields)?;
            }
            if let Some(pool) = self.shell.imported_teams() {
                let missing = pool
                    .pool()
                    .records()
                    .filter(|record| {
                        !editor
                            .library()
                            .teams()
                            .iter()
                            .any(|team| team.record().raw_bytes() == record.raw_bytes())
                    })
                    .flat_map(|record| record.raw_bytes().to_vec())
                    .collect::<Vec<_>>();
                if !missing.is_empty() {
                    editor.import(&missing)?;
                }
            }
            let selectors = select_teams(&mut editor, kind)?;
            let import =
                crate::team_import::TeamImport::from_bytes(&editor.library().pool_bytes())?;
            self.shell.import_teams(import, selectors)?;
            self.team_panel.editor = editor;
            self.team_panel.select(None);
            self.team_panel.initialized = true;
            self.team_panel.setup_defaults_checked = true;
            self.team_panel.slots = std::array::from_fn(|slot| {
                usize::try_from(selectors[slot])
                    .ok()
                    .map(|index| self.team_panel.editor.library().teams()[index].id())
            });
            self.team_choices = selectors;
            for count in &mut self.hotseat_options.worms_per_team[..2] {
                if *count == 0 {
                    *count = 4;
                }
            }
            self.hotseat_options.worms_per_team[2..].fill(0);
            if self.hotseat_options.first_team > 2 {
                self.hotseat_options.first_team = 0;
            }
            self.teams_summary = match kind {
                QuickTeams::Humans => "Two human teams selected.",
                QuickTeams::HumanComputer => {
                    "Human versus computer selected. Edit the CPU team to choose its difficulty."
                }
                QuickTeams::Computers => {
                    "Two computer teams selected. Both take their turns automatically."
                }
            }
            .to_owned();
            self.data_message = self.teams_summary.clone();
            Ok::<(), String>(())
        })();
        self.quick_start.requested_teams = None;
        if let Err(error) = result {
            self.data_message = error;
        }
    }
}
