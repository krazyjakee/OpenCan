//! Mission reads and terrain construction share the cancellable source worker.
use super::*;
use crate::missions::{MissionBundle, MissionId, MissionProgress, MissionProgressStore};
use crate::team_library::{TeamLibrary, TeamStore};

pub struct MissionMenuData {
    pub teams: TeamLibrary,
    pub progress: MissionProgress,
}

pub struct PreparedMissionData {
    pub source: Arc<NativeDirectory>,
    pub bundle: MissionBundle,
    pub generation: crate::terrain_generation::PreparedGeneration,
}

impl SourceWorker {
    pub fn load_mission_menu(
        &mut self,
        teams: TeamStore,
        progress: MissionProgressStore,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            context.checkpoint()?;
            let teams = teams.load()?.unwrap_or_else(TeamLibrary::starter_teams);
            context.checkpoint()?;
            let progress = progress.load()?;
            context.checkpoint()?;
            Ok(Inspection::MissionMenu(Box::new(MissionMenuData {
                teams,
                progress,
            })))
        })
    }

    pub fn prepare_mission(
        &mut self,
        source: Arc<NativeDirectory>,
        mission: MissionId,
        owner_revision: u64,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let bundle = MissionBundle::load_checked(source.as_ref(), mission, &mut || {
                context.checkpoint()
            })?;
            bundle.overrides()?;
            // 447209's kind2 Grafitti path selects the border. The accepted
            // mission reader exposes that exact wire kind independently of
            // the landscape's embedded/generated representation.
            let border = u32::from(bundle.landscape().record().modes[1] == 2);
            let request = crate::terrain_generation::mission_generation_request(
                source.as_ref(),
                bundle.landscape(),
                owner_revision,
                border,
                &mut || context.checkpoint(),
            )?;
            let generation =
                crate::terrain_generation::prepare_generation(source.as_ref(), request, || {
                    context.checkpoint()
                })?;
            context.checkpoint()?;
            Ok(Inspection::MissionPrepared(Box::new(PreparedMissionData {
                source,
                bundle,
                generation,
            })))
        })
    }

    pub fn save_mission_progress(
        &mut self,
        store: MissionProgressStore,
        credit: crate::missions::MissionCredit,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            context.checkpoint()?;
            store.commit_checked(&credit, || context.checkpoint())?;
            // Cancellation after the rename discards this response; loading
            // the durable receipt on the next attempt remains idempotent.
            context.checkpoint()?;
            Ok(Inspection::MissionProgressSaved(credit.progress().clone()))
        })
    }
}
