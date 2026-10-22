//! The original Setup's behaviour, exposed to the modern Play screen.
//!
//! The modern menu draws View::Setup itself; every change it makes goes
//! through the same retained owners and helpers the original dialog uses
//! (team selectors, worm counts, victory target, scheme imports, match start
//! and the Missions entry), so both frontends stay interchangeable.

use super::*;
use w2_formats::option_rules::{ImportedOptions, OPTION_CONTROLS};

/// One team of the setup pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct SetupTeam {
    /// Physical record index in the setup pool.
    pub index: usize,
    pub name: String,
    /// Stored CPU word: 0 is a human team, 1..=100 a computer skill.
    pub cpu: i32,
    pub voice: String,
}

/// What Start would do right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum SetupStart {
    /// Two to six teams, ready to play.
    Battle,
    /// Exactly one human team: the original button opens Missions for it.
    Missions,
    /// Not possible yet, with the reason.
    Blocked(String),
}

/// Option words the Play screen edits directly (the original option scheme
/// layout: round minutes, turn seconds, starting energy).
pub(in crate::desktop) const ROUND_WORD: usize = 0;
pub(in crate::desktop) const TURN_WORD: usize = 1;
pub(in crate::desktop) const ENERGY_WORD: usize = 28;

/// The checked range of an option word.
pub(in crate::desktop) fn option_range(word: usize) -> (i32, i32) {
    OPTION_CONTROLS
        .get(word)
        .map_or((0, 0), |control| (control.minimum, control.maximum))
}

/// `bytes` with option `word` replaced by `value`; None when the scheme does
/// not store that word.
pub(in crate::desktop) fn with_option_word(
    bytes: &[u8],
    word: usize,
    value: i32,
) -> Option<Vec<u8>> {
    let at = 7 + word * 4;
    let mut next = bytes.to_vec();
    next.get_mut(at..at + 4)?
        .copy_from_slice(&value.to_le_bytes());
    Some(next)
}

/// The scheme after `current` in `paths` (wrapping), stepping by `step`.
pub(in crate::desktop) fn cycle_path(
    paths: &[String],
    current: Option<&str>,
    step: i32,
) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    let count = paths.len() as i32;
    let next = match current.and_then(|current| paths.iter().position(|path| path == current)) {
        Some(index) => (index as i32 + step).rem_euclid(count),
        None if step < 0 => count - 1,
        None => 0,
    };
    paths.get(next as usize).cloned()
}

impl DesktopShell {
    /// The modern Play screen can draw Setup: the original frontend data
    /// (dialog 149's art) is present, as the original Setup requires.
    pub(in crate::desktop) fn modern_setup_usable(&self) -> bool {
        self.menu_panel.original_texture(248).is_some()
    }

    /// The per-frame upkeep `original_setup` does before drawing. Returns
    /// whether the speech banks are ready (a Start condition).
    pub(in crate::desktop) fn maintain_modern_setup(&mut self) -> bool {
        self.finish_original_team_request();
        if self.menu_panel.setup.pending_team && !self.worker.busy() {
            self.menu_panel.setup.pending_team = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        if self.shell.view() != View::Setup {
            return false;
        }
        if self.menu_panel.setup.pending_scheme && !self.worker.busy() {
            self.menu_panel.setup.pending_scheme = false;
            self.menu_panel.setup.message = self.data_message.clone();
        }
        self.menu_panel.setup.index_paths(self.source.as_deref());
        // "More setup options" belongs to the original dialog only.
        self.menu_panel.setup.resume_advanced = false;
        self.menu_panel.setup.advanced = false;
        self.prepare_initial_team_setup();
        self.maintain_play_setup();
        if self.quick_start.enabled {
            self.maintain_quick_start();
        }
        self.maintain_quick_terrain();
        let banks_ready = self.ensure_bank_audio_loaded();
        if self.scene.is_none()
            && !self.worker.busy()
            && self.source.is_some()
            && self.menu_panel.setup.preview_requested.as_deref()
                != Some(self.scene_landscape_path.as_str())
        {
            self.menu_panel.setup.preview_requested = Some(self.scene_landscape_path.clone());
            self.load_scene();
        }
        banks_ready
    }

    /// Every team in the setup pool, in pool order.
    pub(in crate::desktop) fn modern_setup_library(&self) -> Vec<SetupTeam> {
        self.shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .enumerate()
                    .map(|(index, record)| SetupTeam {
                        index,
                        name: crate::team_library::display_narrow(
                            record.team_name().unwrap_or(record.team_name_window()),
                        ),
                        cpu: record.cpu_raw(),
                        voice: record
                            .speech_bank()
                            .map(crate::team_library::display_narrow)
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The selected teams in slot order, with their slot's worm count.
    pub(in crate::desktop) fn modern_setup_roster(&self) -> Vec<(SetupTeam, u8)> {
        let library = self.modern_setup_library();
        self.shell
            .team_selectors()
            .into_iter()
            .filter_map(|selector| usize::try_from(selector).ok())
            .filter_map(|index| library.iter().find(|team| team.index == index).cloned())
            .enumerate()
            .map(|(slot, team)| (team, self.hotseat_options.worms_per_team[slot]))
            .collect()
    }

    /// Add or remove a pool team, as clicking it in the original lists does.
    pub(in crate::desktop) fn modern_toggle_team(&mut self, index: usize) -> Result<(), String> {
        if self.worker.busy() {
            return Err("Wait for the current loading to finish.".to_owned());
        }
        let before = self.shell.team_selectors();
        self.toggle_original_setup_team(index);
        if self.shell.team_selectors() == before {
            return Err(self.menu_panel.setup.message.clone());
        }
        Ok(())
    }

    /// Open the original team details for a pool team, or a new team.
    pub(in crate::desktop) fn modern_edit_team(
        &mut self,
        index: Option<usize>,
    ) -> Result<(), String> {
        self.edit_original_setup_team(index);
        if self.shell.view() == View::Setup && !self.menu_panel.setup.pending_team {
            return Err(self.menu_panel.setup.message.clone());
        }
        Ok(())
    }

    /// Worms per team: the original slider's uniform value and its limit for
    /// the current number of teams.
    pub(in crate::desktop) fn modern_worms(&self) -> (u8, u8, bool) {
        let teams = self.shell.app().draft().teams.len();
        let maximum = [8, 6, 4, 3, 3][teams.clamp(2, 6) - 2];
        let counts = &self.hotseat_options.worms_per_team[..teams.min(6)];
        let mixed = counts
            .iter()
            .any(|count| *count != self.hotseat_options.worms_per_team[0]);
        (self.hotseat_options.worms_per_team[0], maximum, mixed)
    }

    pub(in crate::desktop) fn modern_set_worms(&mut self, worms: u8) {
        let selected = self.shell.app().draft().teams.len().clamp(2, 6);
        self.hotseat_options.worms_per_team =
            core::array::from_fn(|team| if team < selected { worms } else { 0 });
    }

    pub(in crate::desktop) fn modern_victories(&self) -> u8 {
        self.hotseat.victory_target.get()
    }

    pub(in crate::desktop) fn modern_set_victories(&mut self, victories: u8) {
        if let Some(target) = w2_app::round_series::OriginalVictoryTarget::new(victories) {
            self.hotseat.victory_target = target;
        }
    }

    /// "Default", "Custom" or "Choose a scheme", as the original combo shows.
    pub(in crate::desktop) fn modern_scheme_label(&self, kind: SchemeKind) -> String {
        match kind {
            SchemeKind::Options => scheme_label(
                &self.menu_panel.setup.options,
                self.shell.app().draft().options,
            ),
            SchemeKind::Weapons => scheme_label(
                &self.menu_panel.setup.weapons,
                self.shell.app().draft().weapons,
            ),
        }
    }

    /// Load the next/previous supplied scheme file, as picking it in the
    /// original combo does. The previous scheme stays until it validates.
    pub(in crate::desktop) fn modern_cycle_scheme(
        &mut self,
        kind: SchemeKind,
        step: i32,
    ) -> Result<String, String> {
        if self.worker.busy() {
            return Err("Wait for the current loading to finish.".to_owned());
        }
        let (selection, current) = match kind {
            SchemeKind::Options => (
                &self.menu_panel.setup.options,
                self.shell.app().draft().options,
            ),
            SchemeKind::Weapons => (
                &self.menu_panel.setup.weapons,
                self.shell.app().draft().weapons,
            ),
        };
        let current_path = selection
            .as_ref()
            .filter(|(id, _)| Some(*id) == current)
            .map(|(_, path)| path.clone());
        let paths = self.frontend_scheme_paths(kind);
        let path = cycle_path(&paths, current_path.as_deref(), step).ok_or_else(|| {
            if self.source.is_none() {
                "Choose original data in Settings first.".to_owned()
            } else {
                "No supplied schemes in this data folder.".to_owned()
            }
        })?;
        let source = self
            .source
            .clone()
            .ok_or("Choose original data in Settings first.")?;
        match kind {
            SchemeKind::Options => self.worker.options(source, path.clone())?,
            SchemeKind::Weapons => self.worker.weapons(source, path.clone())?,
        }
        match kind {
            SchemeKind::Options => self.options_path = path.clone(),
            SchemeKind::Weapons => self.weapon_path = path.clone(),
        }
        // The owner stamp covers the path: bind after changing it, or the
        // load is cancelled as stale on its first poll.
        self.worker.bind_owner(self.job_owner_stamp());
        let title = if kind == SchemeKind::Options {
            "Option scheme"
        } else {
            "Weapon scheme"
        };
        self.menu_panel.setup.message =
            format!("Loading {title}… Previous selection retained until validation succeeds.");
        self.menu_panel.setup.pending_scheme = true;
        Ok(Path::new(&path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned())
    }

    /// A word of the selected option scheme.
    pub(in crate::desktop) fn modern_option_word(&self, word: usize) -> Option<i32> {
        self.shell.imported_options()?.validated().ok()?.value(word)
    }

    /// Change one word of the selected option scheme. The edited scheme is
    /// imported as a new selection, so the Options row reads "Custom".
    pub(in crate::desktop) fn modern_set_option_word(
        &mut self,
        word: usize,
        value: i32,
    ) -> Result<(), String> {
        if self.worker.busy() {
            return Err("Wait for the current loading to finish.".to_owned());
        }
        let options = self
            .shell
            .imported_options()
            .ok_or("Choose an option scheme first.")?;
        let bytes = with_option_word(options.raw_bytes(), word, value)
            .ok_or("This option scheme does not store that setting.")?;
        let imported = ImportedOptions::parse(&bytes).map_err(|error| error.to_string())?;
        imported.validated().map_err(|error| error.to_string())?;
        self.shell.import_options(imported)
    }

    /// The 1..9 victories, worms and the Start/Missions decision, as the
    /// original Go button's enable state.
    pub(in crate::desktop) fn modern_start_state(&self, banks_ready: bool) -> SetupStart {
        let mission_team = self.original_setup_mission_team_index();
        let idle = self.hotseat.preparation.is_none() && !self.worker.busy();
        if mission_team.is_some() {
            return if idle && !self.has_active_hotseat() {
                SetupStart::Missions
            } else {
                SetupStart::Blocked("Finish loading before opening Missions.".to_owned())
            };
        }
        let teams = self.shell.app().draft().teams.len();
        if !(2..=6).contains(&teams) {
            return SetupStart::Blocked(
                "Add one human team for Missions, or at least two teams for a battle.".to_owned(),
            );
        }
        if self.hotseat.factory.is_none() {
            return SetupStart::Blocked(ENGINE_UNAVAILABLE.to_owned());
        }
        if !idle || !banks_ready {
            return SetupStart::Blocked("Finish preparing data before starting.".to_owned());
        }
        SetupStart::Battle
    }

    /// Start the match, or open Missions for the one human team, exactly as
    /// the original Go button does.
    pub(in crate::desktop) fn modern_start(&mut self) -> Result<(), String> {
        self.remember_play_setup();
        let result = if let Some(index) = self.original_setup_mission_team_index() {
            let record = self
                .shell
                .imported_teams()
                .and_then(|pool| pool.pool().record(index).ok())
                .map(|record| record.raw_bytes().to_vec());
            match record {
                Some(record) => self.open_missions_from_setup_for_team(&record),
                None => {
                    Err("Selected human team is no longer available. Choose it again.".to_owned())
                }
            }
        } else {
            self.start_hotseat()
        };
        self.hotseat.message = result.clone().err().unwrap_or_default();
        result
    }

    /// A terrain request started from the modern screen: report its result
    /// the way the original Setup does.
    pub(in crate::desktop) fn modern_setup_terrain_started(&mut self) {
        self.menu_panel.setup.pending_terrain = true;
    }

    /// What the original footer would report: work in progress, then the
    /// latest match or setup message.
    pub(in crate::desktop) fn modern_setup_status(&self) -> Option<(String, bool)> {
        if self.menu_panel.setup.pending_terrain || self.worker.busy() {
            return Some((self.data_message.clone(), true));
        }
        [&self.hotseat.message, &self.menu_panel.setup.message]
            .into_iter()
            .find(|message| !message.is_empty())
            .map(|message| (message.clone(), false))
    }

    /// Back from Play: the original Setup's Back (cancels a terrain request
    /// first), returning to the hub.
    pub(in crate::desktop) fn modern_setup_back(&mut self) {
        if self.original_setup_back() {
            return;
        }
        self.back();
        if self.shell.view() == View::Play {
            self.back();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_words_round_trip() {
        let defaults = ImportedOptions::frontend_defaults().unwrap();
        let bytes = with_option_word(defaults.raw_bytes(), TURN_WORD, 45).unwrap();
        let edited = ImportedOptions::parse(&bytes).unwrap();
        let rules = edited.validated().unwrap();
        assert_eq!(rules.turn_time(), 45);
        assert_eq!(rules.round_time(), 10);
        let bytes = with_option_word(&bytes, ENERGY_WORD, 200).unwrap();
        let rules = ImportedOptions::parse(&bytes).unwrap();
        assert_eq!(rules.validated().unwrap().value(ENERGY_WORD), Some(200));
        assert_eq!(option_range(TURN_WORD), (15, 90));
        assert_eq!(option_range(ROUND_WORD), (0, 30));
        assert_eq!(option_range(ENERGY_WORD), (1, 200));
        assert!(with_option_word(b"OPTFILE", TURN_WORD, 1).is_none());
    }

    #[test]
    fn scheme_cycling_wraps() {
        let paths = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(cycle_path(&paths, Some("c"), 1).as_deref(), Some("a"));
        assert_eq!(cycle_path(&paths, Some("a"), -1).as_deref(), Some("c"));
        assert_eq!(cycle_path(&paths, None, 1).as_deref(), Some("a"));
        assert_eq!(cycle_path(&paths, None, -1).as_deref(), Some("c"));
        assert_eq!(cycle_path(&[], None, 1), None);
    }
}
