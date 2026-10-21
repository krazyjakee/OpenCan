//! Assemble the mission's immutable normal Setup before any runtime replaces
//! the outgoing match. 476347 reads the first0x19c ST1 record for the CPU team.
use super::{MissionBundle, MissionOverrides};
use crate::StringErr;
use crate::hotseat_match::SupportedMatchOptions;
use crate::shell::{Destination, Shell, View};
use crate::team_import::TeamImport;
use w2_app::TeamId;
use w2_formats::team::TeamRecord;

#[derive(Clone)]
pub struct MissionSetup {
    id: super::MissionId,
    pub shell: Shell,
    pub choices: SupportedMatchOptions,
    pub overrides: MissionOverrides,
    pub human: TeamId,
}

impl MissionBundle {
    pub fn prepare_setup_from(
        &self,
        previous: &Shell,
        human: TeamRecord<'_>,
    ) -> Result<MissionSetup, String> {
        if human.negated_cpu_low_byte() != 0 {
            return Err("Choose a human team before starting a mission.".to_owned());
        }
        let cpu = self.teams().pool().record(0).string_err()?;
        if cpu.negated_cpu_low_byte() as i8 >= 0 {
            return Err("This mission computer-team profile is not supported. Your previous selection is retained.".to_owned());
        }
        let overrides = self.overrides()?;
        let options = overrides.projected_options(self.options())?;
        let mut teams = human.raw_bytes().to_vec();
        teams.extend_from_slice(cpu.raw_bytes());
        let mut shell = previous.clone();
        match shell.view() {
            View::Home => {
                shell.enter(Destination::Play).string_err()?;
                shell.hotseat().string_err()?;
            }
            View::Play => shell.hotseat().string_err()?,
            View::Results => shell.back().string_err()?,
            View::Setup => {}
            _ => {
                return Err(
                    "Return to the mission menu or Results before starting a mission.".to_owned(),
                );
            }
        }
        shell.import_teams(TeamImport::from_bytes(&teams)?, [0, 1, -1, -1, -1, -1])?;
        shell.import_options(options)?;
        shell.import_weapons(self.weapons().raw_bytes())?;
        shell.edit_seed(&self.id().seed().to_string())?;
        let counts = overrides.counts();
        let choices = SupportedMatchOptions {
            worms_per_team: [counts[0], counts[1], 0, 0, 0, 0],
            first_team: overrides.first_team(),
            gravity_percent: 100,
            fuse_seconds: 3,
        };
        let human = shell.app().draft().teams[0].team;
        Ok(MissionSetup {
            id: self.id(),
            shell,
            choices,
            overrides,
            human,
        })
    }
}

impl MissionSetup {
    pub fn id(&self) -> super::MissionId {
        self.id
    }
}
