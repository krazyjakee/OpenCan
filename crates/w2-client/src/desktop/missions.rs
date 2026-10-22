//! Mission navigation composes the ordinary Shell, factory and Results owner.
use super::*;
use crate::StringErr;
use crate::missions::{
    MissionAttempt, MissionCredit, MissionId, MissionPasswords, MissionProgress,
    MissionProgressStore, MissionResolution, MissionTrack,
};
use crate::source::{MissionMenuData, PreparedMissionData};
use crate::team_library::{TeamLibrary, display_narrow};

mod menu_bridge;
mod original_page;
pub(super) use menu_bridge::{MissionLaunch, MissionResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MissionDialog {
    Password,
    Completed,
    Final,
}

#[derive(Clone, Copy)]
enum Pending {
    Menu,
    Terrain { mission: MissionId, revision: u64 },
    Save,
}

pub(super) struct MissionUi {
    pub(super) open: bool,
    loaded: bool,
    selected: u8,
    password: String,
    human: Option<u64>,
    requested_human: Option<[u8; w2_formats::team::TEAM_RECORD_BYTES]>,
    teams: TeamLibrary,
    progress: MissionProgress,
    store: Option<MissionProgressStore>,
    prepared: Option<Box<PreparedMissionData>>,
    revision: u64,
    pending: Option<Pending>,
    setup_origin: Option<Shell>,
    return_inputs: Option<Shell>,
    return_choices: Option<crate::hotseat_match::SupportedMatchOptions>,
    attempt: Option<MissionAttempt>,
    resolution: Option<MissionResolution>,
    credit: Option<MissionCredit>,
    message: String,
    ///Session-only original run counter and the final dialog's code choice.
    unbroken: u8,
    final_unbroken: Option<bool>,
    dialog: Option<MissionDialog>,
    dialog_focus: bool,
    password_before_dialog: Option<String>,
    start_when_prepared: bool,
}

impl Default for MissionUi {
    fn default() -> Self {
        Self {
            open: false,
            loaded: false,
            selected: 1,
            password: String::new(),
            human: None,
            requested_human: None,
            teams: TeamLibrary::default(),
            progress: MissionProgress::default(),
            store: None,
            prepared: None,
            revision: 0,
            pending: None,
            setup_origin: None,
            return_inputs: None,
            return_choices: None,
            attempt: None,
            resolution: None,
            credit: None,
            message: String::new(),
            unbroken: 0,
            final_unbroken: None,
            dialog: None,
            dialog_focus: false,
            password_before_dialog: None,
            start_when_prepared: false,
        }
    }
}

impl DesktopShell {
    pub(super) fn open_missions_from_setup(&mut self) -> Result<(), String> {
        self.open_missions_from_setup_request(None)
    }

    ///The sole selected human from original Setup is an exact record, not a
    ///saved-library ordinal. Keep it across the asynchronous menu adoption.
    pub(super) fn open_missions_from_setup_for_team(
        &mut self,
        record: &[u8],
    ) -> Result<(), String> {
        let record = w2_formats::team::TeamRecord::parse(record).string_err()?;
        if record.negated_cpu_low_byte() != 0 {
            return Err("Missions require the selected human team.".to_owned());
        }
        let bytes = record
            .raw_bytes()
            .try_into()
            .map_err(|_| "Invalid selected mission team size.")?;
        self.open_missions_from_setup_request(Some(bytes))
    }

    fn open_missions_from_setup_request(
        &mut self,
        requested: Option<[u8; w2_formats::team::TEAM_RECORD_BYTES]>,
    ) -> Result<(), String> {
        if self.shell.view() != View::Setup || self.worker.busy() || self.has_active_hotseat() {
            return Err("Return to idle Setup before opening Missions.".to_owned());
        }
        //Check an already-loaded library before changing navigation. A missing
        //record is adopted only in memory; it must not save or select a peer.
        let loaded = if self.missions.loaded {
            requested
                .as_ref()
                .map(|record| {
                    let mut teams = self.missions.teams.clone();
                    let human = mission_human_record(&mut teams, record)?;
                    Ok::<_, String>((teams, human))
                })
                .transpose()?
        } else {
            None
        };
        let setup_origin = requested.is_some().then(|| self.shell.clone());
        self.shell.back().string_err()?;
        self.missions.setup_origin = setup_origin;
        self.missions.requested_human = if self.missions.loaded {
            None
        } else {
            requested
        };
        if let Some((teams, human)) = loaded {
            self.missions.teams = teams;
            self.missions.human = Some(human);
        } else if requested.is_some() {
            self.missions.human = None;
        }
        self.open_missions();
        Ok(())
    }

    pub(super) fn open_missions(&mut self) {
        if !self.missions.open && !self.worker.busy() {
            // Installed47580d initializes the cursor and uninterrupted run.
            // Saved progress is retained; its explicit Resume action is separate.
            self.missions.selected = 1;
            self.missions.unbroken = 0;
            self.missions.prepared = None;
            self.missions.dialog = None;
            self.missions.start_when_prepared = false;
        }
        self.missions.open = true;
        if self.missions.loaded || self.worker.busy() {
            return;
        }
        let result = self.team_store().and_then(|teams| {
            let directory = teams.content().directory().to_owned();
            self.user_storage_allowed(&directory)?;
            let roots = self.selected_root.iter().cloned().collect();
            let progress = MissionProgressStore::new(directory, roots)?;
            self.worker.load_mission_menu(teams, progress.clone())?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.missions.store = Some(progress);
            self.missions.pending = Some(Pending::Menu);
            Ok(())
        });
        if let Err(error) = result {
            self.missions.message = error;
        }
    }

    pub(super) fn mission_menu(&mut self, ui: &mut ui::Ui) {
        ui::ScrollArea::both()
            .id_salt("mission-menu-content")
            .show(ui, |ui| {
                ui.add_enabled_ui(self.missions.dialog.is_none(), |ui| {
                    self.mission_menu_contents(ui);
                });
                // Localized notices can move a field while it retains focus.
                // Reveal it again after layout without changing its text size.
                if let Some(focused) = ui.ctx().memory(|memory| memory.focused())
                    && let Some(response) = ui.ctx().read_response(focused)
                    && response.has_focus()
                    && !response.interact_rect.contains_rect(response.rect)
                {
                    response.scroll_to_me(None);
                }
            });
        self.show_mission_dialog(ui.ctx());
    }

    fn mission_menu_contents(&mut self, ui: &mut ui::Ui) {
        ui.heading("Missions");
        ui.label(format!(
            "{} of 45 missions completed",
            self.missions.progress.completed_count()
        ));
        if !self.missions.message.is_empty() {
            ui.label(&self.missions.message);
        }
        if self.worker.busy() {
            ui.label("Preparing mission data…");
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        if self.missions.credit.is_some() && ui.button("Retry saving mission progress").clicked() {
            self.retry_mission_save();
        }
        if !self.missions.loaded {
            if ui.button("Load saved teams and progress").clicked() {
                self.open_missions();
            }
            return;
        }
        let label = ui.label("Human team");
        ui::ComboBox::from_id_salt("mission-human-team")
            .selected_text(
                self.missions
                    .human
                    .and_then(|id| self.missions.teams.team(id).ok())
                    .map_or_else(
                        || "Choose a human team".to_owned(),
                        |team| team_name(team.record()),
                    ),
            )
            .show_ui(ui, |ui| {
                for team in self.missions.teams.teams() {
                    if team.record().negated_cpu_low_byte() == 0 {
                        ui.selectable_value(
                            &mut self.missions.human,
                            Some(team.id()),
                            team_name(team.record()),
                        );
                    }
                }
            })
            .response
            .labelled_by(label.id);
        let mut track = MissionTrack::containing(
            MissionId::new(self.missions.selected).expect("checked mission selection"),
        );
        let previous_track = track;
        let label = ui.label("Difficulty track");
        ui::ComboBox::from_id_salt("mission-track")
            .selected_text(format!(
                "{} · missions{}–{}",
                track.name(),
                track.first().value(),
                track.last().value()
            ))
            .show_ui(ui, |ui| {
                for value in MissionTrack::ALL {
                    ui.selectable_value(
                        &mut track,
                        value,
                        format!(
                            "{} · missions{}–{} · {}/15 completed",
                            value.name(),
                            value.first().value(),
                            value.last().value(),
                            value.completed_count(&self.missions.progress)
                        ),
                    );
                }
            })
            .response
            .labelled_by(label.id);
        if track != previous_track
            && let Err(error) = self.select_mission_track(track)
        {
            self.missions.message = error;
        }
        self.original_mission_page(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Resume saved mission").clicked() {
                self.missions.selected = self.missions.progress.resume().value();
                self.missions.prepared = None;
            }
            if ui.button("Prepare selected mission").clicked() {
                let result = self.prepare_selected_mission();
                self.missions.message = result
                    .err()
                    .unwrap_or_else(|| "Preparing the selected mission…".to_owned());
            }
        });
        if let Some(prepared) = &self.missions.prepared {
            ui.label(format!(
                "Mission {} terrain and all five source files are ready.",
                prepared.bundle.id().value()
            ));
            let words = prepared.bundle.descriptor_values();
            ui.label(format!(
                "Human: {} worms, {} health · Computer: {} worms, {} health · Turn: {} seconds",
                words[6], words[8], words[7], words[9], words[1]
            ));
            if ui
                .add_enabled(
                    self.missions.human.is_some() && self.missions.credit.is_none(),
                    ui::Button::new("Start prepared mission"),
                )
                .clicked()
            {
                let result = self.start_prepared_mission();
                self.missions.message = result.err().unwrap_or_default();
            }
        }
        ui.label("Loading or selecting a mission never marks it complete.");
        ui.label("Passwords ignore letter case. Saved progress can also resume by mission number.");
    }

    fn select_mission_track(&mut self, track: MissionTrack) -> Result<(), String> {
        if !self.missions.open
            || !self.missions.loaded
            || self.worker.busy()
            || self.missions.pending.is_some()
            || self.missions.credit.is_some()
            || !matches!(self.shell.view(), View::Play | View::Results)
        {
            return Err(
                "Return to the idle mission menu before choosing a difficulty track.".to_owned(),
            );
        }
        let revision = self
            .missions
            .revision
            .checked_add(1)
            .ok_or("Mission request identity is exhausted; previous selection retained.")?;
        self.missions.selected = track.first().value();
        self.missions.prepared = None;
        self.missions.revision = revision;
        self.missions.message = format!(
            "{} missions{}–{} selected. Mission files retain their own opponents and rules.",
            track.name(),
            track.first().value(),
            track.last().value()
        );
        Ok(())
    }

    fn resume_mission_password(&mut self) -> Result<MissionId, String> {
        if !self.missions.open
            || !self.missions.loaded
            || self.worker.busy()
            || self.missions.pending.is_some()
            || self.missions.credit.is_some()
            || !matches!(self.shell.view(), View::Play | View::Results)
        {
            return Err("Return to the idle mission menu before entering a password.".to_owned());
        }
        //474f86 clears the original run counter once the dialog is accepted.
        self.missions.unbroken = 0;
        let bytes = self
            .menu_panel
            .startup_label_bytes()
            .ok_or("Import the original frontend resources before entering a mission password.")?;
        let passwords = MissionPasswords::from_startup_labels(bytes)?;
        let mission = passwords
            .lookup(&self.missions.password)?
            .ok_or("That password was not found in the imported original mission table.")?;
        let revision = self
            .missions
            .revision
            .checked_add(1)
            .ok_or("Mission request identity is exhausted; previous selection retained.")?;
        self.missions.selected = mission.value();
        self.missions.prepared = None;
        self.missions.revision = revision;
        Ok(mission)
    }

    fn prepare_selected_mission(&mut self) -> Result<(), String> {
        if self.worker.busy() || !matches!(self.shell.view(), View::Play | View::Results) {
            return Err(
                "Finish the current operation before preparing another mission.".to_owned(),
            );
        }
        let source = Arc::clone(
            self.source
                .as_ref()
                .ok_or("Choose your game-data folder in Settings first.")?,
        );
        let mission = MissionId::new(self.missions.selected)?;
        let revision = self
            .missions
            .revision
            .checked_add(1)
            .ok_or("Mission request identity is exhausted.")?;
        self.worker.prepare_mission(source, mission, revision)?;
        self.worker.bind_owner(self.job_owner_stamp());
        self.missions.revision = revision;
        self.missions.pending = Some(Pending::Terrain { mission, revision });
        Ok(())
    }

    fn start_prepared_mission(&mut self) -> Result<(), String> {
        if self.worker.busy() || self.missions.credit.is_some() {
            return Err("Finish saving progress before starting another mission.".to_owned());
        }
        let prepared = self
            .missions
            .prepared
            .as_ref()
            .ok_or("Prepare the mission first.")?;
        if prepared.bundle.id().value() != self.missions.selected {
            return Err(
                "The mission choice changed. Prepare the selected mission first.".to_owned(),
            );
        }
        if self
            .source
            .as_ref()
            .is_none_or(|source| !Arc::ptr_eq(source, &prepared.source))
        {
            return Err(
                "The selected game-data folder changed. Prepare the mission again.".to_owned(),
            );
        }
        let human = self
            .missions
            .teams
            .team(self.missions.human.ok_or("Choose a human team first.")?)?
            .record();
        let setup = prepared.bundle.prepare_setup_from(&self.shell, human)?;
        let landscape = prepared
            .generation
            .landscape
            .as_ref()
            .ok_or("The mission terrain has no complete landscape.")?;
        let resources = crate::hotseat_match::MatchResourceSelection {
            landscape_path: format!("MissionTerrain/{}.lnd", prepared.bundle.id().value()),
            sprite_archive_path: self.scene_sprite_archive_path.clone(),
        };
        let runtime = crate::hotseat_match::NormalHotseatFactory::prepare_runtime_for_mission(
            hotseat::HotseatLaunch {
                setup: &setup.shell,
                draft: setup.shell.app().draft(),
                data: self.source.as_ref(),
                scene: None,
                resources,
                choices: setup.choices,
                start_order: None,
                new_seed: prepared.bundle.id().seed(),
            },
            landscape,
            &setup,
        )?;
        let attempt_data = (
            prepared.bundle.id(),
            prepared.bundle.identity(),
            setup.human,
        );
        let original = self
            .missions
            .return_inputs
            .is_none()
            .then(|| self.shell.clone());
        let old_choices = self.hotseat_options;
        let session = self.activate_prepared_mission(setup.shell, runtime)?;
        if let Some(original) = original {
            self.missions.return_inputs = Some(original);
            self.missions.return_choices = Some(old_choices);
        }
        self.hotseat_options = setup.choices;
        self.missions.attempt = Some(MissionAttempt::started(
            attempt_data.0,
            attempt_data.1,
            attempt_data.2,
            session,
        ));
        self.missions.resolution = None;
        self.missions.dialog = None;
        self.missions.final_unbroken = None;
        self.missions.message.clear();
        Ok(())
    }

    pub(super) fn observe_mission_terminal(&mut self) {
        let Some(attempt) = &mut self.missions.attempt else {
            return;
        };
        let result = self
            .shell
            .app()
            .round_series()
            .and_then(|series| series.rounds().last())
            .ok_or_else(|| "The accepted mission result is unavailable.".to_owned())
            .and_then(|round| attempt.observe(round, &self.missions.progress));
        match result {
            Ok(Some(resolution)) => {
                if let MissionResolution::Won {
                    credit,
                    mission,
                    next,
                } = &resolution
                {
                    self.missions.credit = Some(credit.clone());
                    self.missions.unbroken =
                        crate::missions::unbroken_wins(self.missions.unbroken, *mission);
                    if next.is_none() {
                        //47545f..4754ad: the final win shows its code, then clears.
                        self.missions.final_unbroken = Some(self.missions.unbroken == 45);
                        self.missions.unbroken = 0;
                    }
                }
                self.missions.dialog = Some(match &resolution {
                    MissionResolution::Won { next: None, .. } => MissionDialog::Final,
                    _ => MissionDialog::Completed,
                });
                self.missions.dialog_focus = true;
                self.missions.resolution = Some(resolution);
                self.retry_mission_save();
            }
            Ok(None) => {}
            Err(error) => self.missions.message = error,
        }
    }

    ///Missions never reach the 47e700 Results tracks. The result dialog
    ///475b20 plays track13 once for a win and track12 otherwise; the final
    ///dialog475539 also plays track13 once.
    pub(super) fn mission_result_music(&self) -> Option<(u8, bool)> {
        self.missions.resolution.as_ref().map(|resolution| {
            let won = matches!(resolution, MissionResolution::Won { .. });
            (if won { 13 } else { 12 }, false)
        })
    }

    fn retry_mission_save(&mut self) {
        let Some(credit) = self.missions.credit.clone() else {
            return;
        };
        let result = self
            .missions
            .store
            .clone()
            .ok_or_else(|| "Mission progress storage is unavailable.".to_owned())
            .and_then(|store| self.worker.save_mission_progress(store, credit));
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.missions.pending = Some(Pending::Save);
                self.missions.message = "Saving completed mission progress…".to_owned();
            }
            Err(error) => {
                self.missions.message = format!("Mission won. Progress was not saved: {error}")
            }
        }
    }

    pub(super) fn mission_results_status(&mut self, ui: &mut ui::Ui) {
        ui.add_enabled_ui(self.missions.dialog.is_none(), |ui| {
            self.mission_results_contents(ui);
        });
        self.show_mission_dialog(ui.ctx());
    }

    fn mission_results_contents(&mut self, ui: &mut ui::Ui) {
        if self.missions.attempt.is_none() {
            return;
        }
        let mut next = None;
        match &self.missions.resolution {
            Some(MissionResolution::Retry(mission)) => {
                ui.label(format!(
                    "Mission {} was not completed. Progress is unchanged.",
                    mission.value()
                ));
                if ui
                    .add_enabled(!self.worker.busy(), ui::Button::new("Retry mission"))
                    .clicked()
                {
                    next = Some(mission.value());
                }
            }
            Some(
                resolution @ MissionResolution::Won {
                    mission,
                    next: following,
                    ..
                },
            ) => {
                ui.label(format!("Mission {} completed.", mission.value()));
                let track = MissionTrack::containing(*mission);
                if *mission == track.last() {
                    ui.label(format!("Final {} mission completed.", track.name()));
                }

                if let Some(following) = following {
                    if let Some(bytes) = self.menu_panel.startup_label_bytes()
                        && let Ok(passwords) = MissionPasswords::from_startup_labels(bytes)
                        && let Ok(Some(password)) = resolution.unlocked_password(&passwords)
                    {
                        ui.label(format!("Next mission password: {password}"));
                    }
                    if ui
                        .add_enabled(
                            !self.worker.busy() && self.missions.credit.is_none(),
                            ui::Button::new("Prepare next mission"),
                        )
                        .clicked()
                    {
                        next = Some(following.value());
                    }
                } else {
                    ui.heading(
                        self.menu_panel
                            .original_string(3019)
                            .unwrap_or("Final mission completed."),
                    );
                    if let Some(bytes) = self.menu_panel.startup_label_bytes()
                        && let Ok(code) = MissionPasswords::final_code(
                            bytes,
                            self.missions.final_unbroken == Some(true),
                        )
                    {
                        ui.label(match self.menu_panel.original_string(3020) {
                            Some(format) if format.matches("%s").count() == 1 => {
                                format.replacen("%s", &code, 1)
                            }
                            _ => format!("Final code: {code}"),
                        });
                    }
                }
            }
            None => {
                ui.label("Mission progress awaits its accepted terminal result.");
            }
        }
        ui.label(&self.missions.message);
        if self.missions.credit.is_some()
            && ui
                .add_enabled(
                    !self.worker.busy(),
                    ui::Button::new("Retry saving mission progress"),
                )
                .clicked()
        {
            self.retry_mission_save();
        }
        if let Some(value) = next {
            self.missions.selected = value;
            if let Err(error) = self.prepare_selected_mission() {
                self.missions.message = error;
            }
        }
        if self
            .missions
            .prepared
            .as_ref()
            .is_some_and(|prepared| prepared.bundle.id().value() == self.missions.selected)
            && !self.worker.busy()
            && self.missions.credit.is_none()
            && ui.button("Start prepared mission").clicked()
            && let Err(error) = self.start_prepared_mission()
        {
            self.missions.message = error;
        }
    }

    /// Consume only our pending result. The sole worker still owns cancellation
    /// and stale owner rejection; a discarded result cannot change selections.
    pub(super) fn finish_mission_poll(&mut self, result: &WorkerPoll) -> bool {
        if self.missions.pending.is_none() {
            return false;
        }
        match result {
            WorkerPoll::Finished(Err(error)) => {
                self.missions.pending = None;
                self.missions.start_when_prepared = false;
                self.missions.message = error.clone();
                true
            }
            WorkerPoll::Cancelled => {
                let saving = matches!(self.missions.pending, Some(Pending::Save));
                self.missions.pending = None;
                self.missions.start_when_prepared = false;
                self.missions.message = if saving {
                    // Cancellation can arrive after the atomic rename. Keep
                    // the credit so retry confirms the durable receipt once.
                    "Progress save stopped. Retry saving or reload to confirm saved progress."
                } else {
                    "Mission preparation cancelled. Previous selections and progress retained."
                }
                .to_owned();
                true
            }
            _ => false,
        }
    }

    pub(super) fn accept_mission_menu(&mut self, data: MissionMenuData) {
        if !matches!(self.missions.pending, Some(Pending::Menu)) {
            return;
        }
        self.missions.pending = None;
        self.missions.teams = data.teams;
        self.missions.progress = data.progress;
        self.missions.selected = 1;
        let selection = if let Some(record) = self.missions.requested_human {
            mission_human_record(&mut self.missions.teams, &record).map(Some)
        } else {
            Ok(self
                .missions
                .teams
                .teams()
                .iter()
                .find(|team| team.record().negated_cpu_low_byte() == 0)
                .map(|team| team.id()))
        };
        if selection.is_ok() {
            self.missions.requested_human = None;
        }
        let selection_error = selection.as_ref().err().cloned();
        self.missions.human = selection.ok().flatten();
        self.missions.loaded = true;
        if self
            .missions
            .credit
            .as_ref()
            .is_some_and(|credit| credit.progress() == &self.missions.progress)
        {
            self.missions.credit = None;
        }
        self.missions.message = selection_error.unwrap_or_default();
    }

    pub(super) fn accept_prepared_mission(&mut self, prepared: Box<PreparedMissionData>) {
        let Some(Pending::Terrain { mission, revision }) = self.missions.pending else {
            return;
        };
        self.missions.pending = None;
        let start_when_prepared = std::mem::take(&mut self.missions.start_when_prepared);
        if prepared.bundle.id() != mission
            || prepared.generation.owner_revision != revision
            || !self.missions.open
            || !matches!(self.shell.view(), View::Play | View::Results)
        {
            return;
        }
        self.missions.prepared = Some(prepared);
        self.missions.message =
            "Mission prepared. Start does not alter your saved ordinary setup.".to_owned();
        if start_when_prepared && let Err(error) = self.start_prepared_mission() {
            self.missions.message = error;
        }
    }

    pub(super) fn accept_mission_progress(&mut self, progress: MissionProgress) {
        if !matches!(self.missions.pending, Some(Pending::Save)) {
            return;
        }
        self.missions.pending = None;
        if self
            .missions
            .credit
            .as_ref()
            .is_some_and(|credit| credit.progress() == &progress)
        {
            self.missions.credit = None;
            self.missions.progress = progress;
            self.missions.message = "Mission progress saved.".to_owned();
        }
    }

    pub(super) fn mission_dialog_owns_shortcuts(&self) -> bool {
        self.missions.open && self.shell.view() == View::Play && self.missions.dialog.is_some()
    }

    pub(super) fn mission_back(&mut self) -> bool {
        if self.missions.attempt.is_some()
            && matches!(self.shell.view(), View::Match | View::Results)
        {
            let restored = (|| {
                let mut shell = self.shell.clone();
                shell.back().string_err()?;
                if let Some(previous) = &self.missions.return_inputs {
                    shell.restore_setup_inputs(previous)?;
                }
                shell.back().string_err()?;
                Ok::<_, String>(shell)
            })();
            let shell = match restored {
                Ok(shell) => shell,
                Err(error) => {
                    self.missions.message = error;
                    return true;
                }
            };
            self.stop_hotseat();
            self.shell = shell;
            if let Some(choices) = self.missions.return_choices.take() {
                self.hotseat_options = choices;
            }
            self.missions.return_inputs = None;
            self.missions.attempt = None;
            self.missions.dialog = None;
            self.missions.start_when_prepared = false;
            return true;
        }
        if self.missions.open && self.shell.view() == View::Play {
            //Re-enter through the ordinary Setup transition, then restore its
            //inputs without rewinding application or imported-content IDs.
            if let Some(origin) = &self.missions.setup_origin {
                let restored = (|| {
                    let mut shell = self.shell.clone();
                    shell.hotseat().string_err()?;
                    shell.restore_setup_inputs(origin)?;
                    Ok::<_, String>(shell)
                })();
                match restored {
                    Ok(shell) => self.shell = shell,
                    Err(error) => {
                        self.missions.message = error;
                        return true;
                    }
                }
            }
            self.worker.cancel();
            if matches!(
                self.missions.pending,
                Some(Pending::Menu | Pending::Terrain { .. })
            ) {
                self.missions.pending = None;
            }
            self.missions.requested_human = None;
            self.missions.setup_origin = None;
            self.missions.start_when_prepared = false;
            self.missions.dialog = None;
            self.missions.open = false;
            return true;
        }
        false
    }

    pub(super) fn mission_active(&self) -> bool {
        self.missions.attempt.is_some()
    }
}

fn mission_background(ui: &ui::Ui, rect: ui::Rect, texture: Option<&ui::TextureHandle>) {
    if let Some(texture) = texture {
        ui.painter().image(
            texture.id(),
            rect,
            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            ui::Color32::WHITE,
        );
    }
}

fn team_name(record: w2_formats::team::TeamRecord<'_>) -> String {
    display_narrow(record.team_name().unwrap_or(record.team_name_window()))
}

///475cb4/476061 keeps3003's prefix before'#', appends the one-based number,
///then the current external password in the literal parenthesized suffix.
fn mission_start_caption(pattern: &str, mission: u8, password: &str) -> Option<String> {
    let (prefix, _) = pattern.split_once('#')?;
    Some(format!("{prefix}{mission}  ( {password} )"))
}

///Resolve an exact checked human record. Never substitute another saved team.
fn mission_human_record(teams: &mut TeamLibrary, record: &[u8]) -> Result<u64, String> {
    let parsed = w2_formats::team::TeamRecord::parse(record).string_err()?;
    if parsed.negated_cpu_low_byte() != 0 {
        return Err("Missions require the selected human team.".to_owned());
    }
    if let Some(team) = teams
        .teams()
        .iter()
        .find(|team| team.record().raw_bytes() == record)
    {
        return Ok(team.id());
    }
    teams
        .import(record)?
        .first()
        .copied()
        .ok_or_else(|| "The selected mission team could not be adopted.".to_owned())
}
