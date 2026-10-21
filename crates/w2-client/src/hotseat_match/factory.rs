//! Normal Start and rematch both construct fresh checked data-backed state.

use super::{NormalHotseatRuntime, PreparedHotseatStart};
use crate::cue_audio::{
    ActorAudioIdentity,
    producer::{ActorBankBinding, MovementAudioProjection},
};
use crate::desktop::hotseat::{HotseatFactory, HotseatLaunch, PreparedHotseat};
use std::sync::Arc;

#[derive(Default)]
pub struct NormalHotseatFactory;

struct LandscapeHotseatFactory {
    landscape: Arc<[u8]>,
    selected_path: String,
}

impl HotseatFactory for LandscapeHotseatFactory {
    fn prepare_background(
        &mut self,
        launch: HotseatLaunch<'_>,
        cache: &super::MatchPreparationCache,
    ) -> Option<Result<super::PreparationJob, String>> {
        let landscape = (self.selected_path == launch.resources.landscape_path)
            .then(|| Arc::clone(&self.landscape));
        Some(cache.spawn(launch, landscape))
    }
    fn uses_retained_landscape(&self) -> bool {
        true
    }
    fn prepare(&mut self, launch: HotseatLaunch<'_>) -> Result<PreparedHotseat, String> {
        let runtime = if self.selected_path == launch.resources.landscape_path {
            NormalHotseatFactory::prepare_runtime_with_landscape(launch, &self.landscape)?
        } else {
            //Choosing a different original path must not silently reuse the
            //previous generated selection retained for rematches.
            NormalHotseatFactory::prepare_runtime(launch)?
        };
        Ok(PreparedHotseat {
            acceptance: runtime.core.acceptance,
            runtime: Box::new(crate::action_replay::ActionReplayRuntime::new(runtime)),
        })
    }
}

impl HotseatFactory for NormalHotseatFactory {
    fn prepare_background(
        &mut self,
        launch: HotseatLaunch<'_>,
        cache: &super::MatchPreparationCache,
    ) -> Option<Result<super::PreparationJob, String>> {
        Some(cache.spawn(launch, None))
    }
    fn prepare(&mut self, launch: HotseatLaunch<'_>) -> Result<PreparedHotseat, String> {
        let runtime = Self::prepare_runtime(launch)?;
        Ok(PreparedHotseat {
            acceptance: runtime.core.acceptance,
            runtime: Box::new(crate::action_replay::ActionReplayRuntime::new(runtime)),
        })
    }
}

impl NormalHotseatFactory {
    /// Bind the in-memory selection to the normal Setup path identity. A later
    /// original-path selection returns to ordinary indexed resource loading.
    pub fn with_selected_landscape(path: String, landscape: Arc<[u8]>) -> impl HotseatFactory {
        LandscapeHotseatFactory {
            landscape,
            selected_path: path,
        }
    }

    /// Typed preparation is also the deterministic acceptance consumer. The
    /// desktop trait adapter boxes this exact runtime after it succeeds.
    pub fn prepare_runtime(launch: HotseatLaunch<'_>) -> Result<NormalHotseatRuntime, String> {
        Self::prepare_runtime_inner(launch, None, None)
    }

    pub fn prepare_runtime_with_landscape(
        launch: HotseatLaunch<'_>,
        landscape: &[u8],
    ) -> Result<NormalHotseatRuntime, String> {
        Self::prepare_runtime_inner(launch, Some(landscape), None)
    }

    pub fn prepare_runtime_for_mission(
        launch: HotseatLaunch<'_>,
        landscape: &[u8],
        mission: &crate::missions::MissionSetup,
    ) -> Result<NormalHotseatRuntime, String> {
        let same_options = launch
            .setup
            .imported_options()
            .map(|value| value.raw_bytes())
            == mission
                .shell
                .imported_options()
                .map(|value| value.raw_bytes());
        let same_weapons = launch
            .setup
            .imported_weapons()
            .map(|value| value.raw_bytes())
            == mission
                .shell
                .imported_weapons()
                .map(|value| value.raw_bytes());
        let same_teams = launch.setup.imported_teams().map(|value| value.raw_bytes())
            == mission
                .shell
                .imported_teams()
                .map(|value| value.raw_bytes());
        if !same_options
            || !same_weapons
            || !same_teams
            || launch.draft != mission.shell.app().draft()
            || launch.draft.seed != Some(mission.id().seed())
            || launch.setup.team_selectors() != mission.shell.team_selectors()
            || launch.choices != mission.choices
        {
            return Err(
                "Mission inputs changed after preparation; previous selections retained."
                    .to_owned(),
            );
        }
        Self::prepare_runtime_inner(launch, Some(landscape), Some(&mission.overrides))
    }

    fn prepare_runtime_inner(
        launch: HotseatLaunch<'_>,
        landscape: Option<&[u8]>,
        mission: Option<&crate::missions::MissionOverrides>,
    ) -> Result<NormalHotseatRuntime, String> {
        launch
            .data
            .ok_or("Choose your original game-data folder before starting.")?;
        let start = match mission {
            Some(mission) => PreparedHotseatStart::prepare_for_mission(
                &launch,
                landscape.ok_or("Mission terrain is unavailable.")?,
                mission,
            )?,
            None => PreparedHotseatStart::prepare_for_launch(&launch, landscape)?,
        };
        Self::finish_runtime(launch, start, None)
    }

    pub(super) fn finish_runtime(
        launch: HotseatLaunch<'_>,
        start: PreparedHotseatStart,
        sprites: Option<&super::runtime::PreparedSprites>,
    ) -> Result<NormalHotseatRuntime, String> {
        let source = launch
            .data
            .ok_or("Choose the original game-data folder before starting.")?;
        let replay_origin = crate::action_replay::capture_origin(&start);
        let mut runtime = NormalHotseatRuntime::new_reusing(start, sprites)?;
        runtime.action_replay_origin = Some(replay_origin);
        runtime
            .action_history
            .configure(crate::action_replay::ReplaySettings::from_projection(
                launch
                    .setup
                    .option_projection()
                    .ok_or("The selected replay option scheme is unavailable.")?
                    .projection(),
            ));
        let selected = launch
            .setup
            .imported_teams()
            .ok_or("The selected team pool is unavailable.")?
            .selected(launch.setup.team_selectors())?;
        let mut bindings = Vec::new();
        for team in &runtime.core.configuration.teams {
            let imported = selected
                .iter()
                .find(|selected| selected.slot == team.selected_slot)
                .ok_or("The shuffled runtime team has no retained selected-slot identity.")?;
            for worm in 0..runtime.core.configuration.roster.counts[usize::from(team.raw_team - 1)]
            {
                bindings.push(ActorBankBinding::from_team(
                    ActorAudioIdentity {
                        team: u32::from(team.raw_team),
                        worm: u32::from(worm) + 1,
                    },
                    imported.record,
                )?);
            }
        }
        runtime.audio_projection = Some(MovementAudioProjection::new(
            w2_app::SessionId(0),
            runtime.core.movement(),
            Arc::clone(source),
            bindings,
        )?);
        Ok(runtime)
    }
}
