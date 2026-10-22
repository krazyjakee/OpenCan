//! Accessors for the modern Missions screen (`desktop::menu::missions`).
//!
//! The modern screen draws over the same mission owner as the original 2141
//! page: it reads the loaded team library and saved progress, changes the
//! same selection, prepares through the same worker job and starts through
//! the same checked factory. Nothing here grants completion.

use super::*;

/// The acknowledgement `accept_prepared_mission` leaves; the modern screen
/// shows a prepared mission as its landscape instead.
const PREPARED_ACK: &str = "Mission prepared. Start does not alter your saved ordinary setup.";

/// What asking to play the selected mission did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum MissionLaunch {
    /// The match is running.
    Started,
    /// The selected mission is being prepared and starts when ready.
    Preparing,
    /// Another job holds the worker; ask again once it is idle.
    Wait,
}

/// A finished mission, for the modern Results page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MissionResult {
    pub mission: u8,
    pub won: bool,
    /// The mission a win unlocks; none after the final mission.
    pub next: Option<u8>,
    /// The next mission's password, when the frontend resources reveal it.
    pub password: Option<String>,
    /// The final mission's code line.
    pub final_code: Option<String>,
}

impl DesktopShell {
    /// The mission owner is open (the shell's Play view shows Missions).
    pub(in crate::desktop) fn menu_missions_open(&self) -> bool {
        self.missions.open
    }

    /// Enter the shell's Play view and open the mission owner, as the
    /// original Play page's Missions button does.
    pub(in crate::desktop) fn menu_missions_enter(&mut self) -> Result<(), String> {
        if self.shell.view() == View::Home {
            self.shell.enter(Destination::Play).string_err()?;
        }
        if self.shell.view() != View::Play {
            return Err("Return to the menu before opening Missions.".to_owned());
        }
        self.open_missions();
        Ok(())
    }

    /// Ask for the saved teams and progress again when an earlier request
    /// could not start because the worker was busy.
    pub(in crate::desktop) fn menu_missions_retry_load(&mut self) {
        if self.missions.open
            && !self.missions.loaded
            && self.missions.pending.is_none()
            && !self.worker.busy()
        {
            self.open_missions();
        }
    }

    /// Close the mission owner and return the shell to Home.
    pub(in crate::desktop) fn menu_missions_leave(&mut self) {
        if self.shell.view() == View::Play {
            self.mission_back();
            if self.shell.view() == View::Play && !self.missions.open {
                let _ = self.shell.back();
            }
        } else if self.missions.open {
            if matches!(
                self.missions.pending,
                Some(Pending::Menu | Pending::Terrain { .. })
            ) {
                self.worker.cancel();
                self.missions.pending = None;
            }
            self.missions.start_when_prepared = false;
            self.missions.open = false;
        }
    }

    pub(in crate::desktop) fn menu_missions_loaded(&self) -> bool {
        self.missions.loaded
    }

    pub(in crate::desktop) fn menu_mission_progress(&self) -> &MissionProgress {
        &self.missions.progress
    }

    pub(in crate::desktop) fn menu_mission_selected(&self) -> u8 {
        self.missions.selected
    }

    /// The same selection change as the original page's mission list.
    pub(in crate::desktop) fn menu_mission_select(&mut self, value: u8) {
        if MissionId::new(value).is_err() || value == self.missions.selected {
            return;
        }
        self.missions.selected = value;
        self.missions.prepared = None;
        self.missions.start_when_prepared = false;
    }

    /// Human teams in the loaded library, by id and display name.
    pub(in crate::desktop) fn menu_mission_humans(&self) -> Vec<(u64, String)> {
        self.missions
            .teams
            .teams()
            .iter()
            .filter(|team| team.record().negated_cpu_low_byte() == 0)
            .map(|team| (team.id(), team_name(team.record())))
            .collect()
    }

    pub(in crate::desktop) fn menu_mission_human(&self) -> Option<u64> {
        self.missions.human
    }

    pub(in crate::desktop) fn menu_mission_set_human(&mut self, id: u64) {
        if self
            .missions
            .teams
            .team(id)
            .is_ok_and(|team| team.record().negated_cpu_low_byte() == 0)
        {
            self.missions.human = Some(id);
        }
    }

    /// The prepared mission's number and landscape preview, when the retained
    /// controller still belongs to the current game data.
    pub(in crate::desktop) fn menu_mission_prepared(
        &self,
    ) -> Option<(u8, Option<&crate::preview::PreviewImage>)> {
        let prepared = self.missions.prepared.as_ref()?;
        let current = self
            .source
            .as_ref()
            .is_some_and(|source| Arc::ptr_eq(source, &prepared.source));
        current.then(|| {
            (
                prepared.bundle.id().value(),
                prepared.generation.preview.image.as_ref(),
            )
        })
    }

    /// The mission whose files and terrain are being prepared.
    pub(in crate::desktop) fn menu_mission_preparing(&self) -> Option<u8> {
        match self.missions.pending {
            Some(Pending::Terrain { mission, .. }) => Some(mission.value()),
            _ => None,
        }
    }

    /// Whether a won mission's progress is still being saved.
    pub(in crate::desktop) fn menu_mission_saving(&self) -> bool {
        self.missions.credit.is_some()
    }

    /// Prepare the selected mission ahead of Play (its landscape preview),
    /// when the worker is free.
    pub(in crate::desktop) fn menu_mission_prepare(&mut self) -> Result<bool, String> {
        if self.worker.busy()
            || self.missions.pending.is_some()
            || !self.missions.loaded
            || self.shell.view() != View::Play
            || self.menu_mission_prepared().map(|(id, _)| id) == Some(self.missions.selected)
        {
            return Ok(false);
        }
        self.prepare_selected_mission()?;
        Ok(true)
    }

    /// Start the selected mission as the original page's 0x84e button does:
    /// at once when prepared, otherwise after preparing it.
    pub(in crate::desktop) fn menu_mission_launch(&mut self) -> Result<MissionLaunch, String> {
        if self.missions.credit.is_some() {
            return Err("Mission progress is still being saved.".to_owned());
        }
        if self.missions.human.is_none() {
            return Err("Create a human team in Teams first.".to_owned());
        }
        if self.menu_mission_preparing() == Some(self.missions.selected) {
            self.missions.start_when_prepared = true;
            return Ok(MissionLaunch::Preparing);
        }
        if self.worker.busy() || self.missions.pending.is_some() {
            return Ok(MissionLaunch::Wait);
        }
        self.start_selected_mission()?;
        Ok(if self.shell.view() == View::Play {
            MissionLaunch::Preparing
        } else {
            MissionLaunch::Started
        })
    }

    /// Look up an original mission password (letter case ignored) and select
    /// its mission, clearing the original unbroken-run counter as 474f86
    /// does on an accepted password. No completion credit is added.
    /// `Ok(None)`: no mission has that password.
    pub(in crate::desktop) fn menu_mission_password(
        &mut self,
        text: &str,
    ) -> Result<Option<MissionId>, String> {
        if self.missions.credit.is_some() {
            return Err("Mission progress is still being saved.".to_owned());
        }
        let bytes = self
            .menu_panel
            .startup_label_bytes()
            .ok_or("Import the original frontend resources before entering a mission password.")?;
        let Some(mission) = MissionPasswords::from_startup_labels(bytes)?.lookup(text)? else {
            return Ok(None);
        };
        self.missions.password = text.to_owned();
        self.missions.unbroken = 0;
        self.menu_mission_select(mission.value());
        Ok(Some(mission))
    }

    /// The finished mission the shell's Results view shows, once its terminal
    /// result was accepted. The texts are the original result dialogs'.
    pub(in crate::desktop) fn menu_mission_result(&self) -> Option<MissionResult> {
        if self.missions.attempt.is_none() {
            return None;
        }
        let passwords = || {
            self.menu_panel
                .startup_label_bytes()
                .and_then(|bytes| MissionPasswords::from_startup_labels(bytes).ok())
        };
        Some(match self.missions.resolution.as_ref()? {
            MissionResolution::Retry(mission) => MissionResult {
                mission: mission.value(),
                won: false,
                next: None,
                password: None,
                final_code: None,
            },
            resolution @ MissionResolution::Won { mission, next, .. } => MissionResult {
                mission: mission.value(),
                won: true,
                next: next.as_ref().map(|next| next.value()),
                password: passwords().and_then(|passwords| {
                    resolution
                        .unlocked_password(&passwords)
                        .ok()
                        .flatten()
                        .map(str::to_owned)
                }),
                final_code: next
                    .is_none()
                    .then(|| self.menu_panel.startup_label_bytes())
                    .flatten()
                    .and_then(|bytes| {
                        MissionPasswords::final_code(
                            bytes,
                            self.missions.final_unbroken == Some(true),
                        )
                        .ok()
                    })
                    .map(|code| match self.menu_panel.original_string(3020) {
                        Some(format) if format.matches("%s").count() == 1 => {
                            format.replacen("%s", &code, 1)
                        }
                        _ => format!("Final code: {code}"),
                    }),
            },
        })
    }

    /// The mission owner's latest status (saving progress, errors), left in
    /// place for the Missions screen.
    pub(in crate::desktop) fn menu_mission_status(&self) -> &str {
        &self.missions.message
    }

    /// Save a won mission's progress again after a failed save.
    pub(in crate::desktop) fn menu_mission_retry_save(&mut self) {
        if self.missions.credit.is_some() && !self.worker.busy() {
            self.retry_mission_save();
        }
    }

    /// Leave Results for the Missions screen, selecting the mission a win
    /// unlocked so Play mission starts it.
    pub(in crate::desktop) fn menu_mission_continue(&mut self) {
        if let Some(MissionResolution::Won {
            next: Some(next), ..
        }) = &self.missions.resolution
        {
            self.menu_mission_select(next.value());
        }
        self.mission_back();
    }

    /// A notice the mission owner left for the player, if any.
    pub(in crate::desktop) fn menu_mission_notice(&mut self) -> Option<String> {
        let message = std::mem::take(&mut self.missions.message);
        (!message.is_empty() && message != PREPARED_ACK).then_some(message)
    }
}
