use super::{EnvironmentOptions, NormalEnvironmentHost};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    environment_rules::{
        EnvironmentRules, RoundEligibility, SettledEnvironmentStep, SuddenDeathHost,
        SuddenDeathRules,
    },
    random::GameRandomStream,
    worm_movement::MovementMatchServices,
};

/// Borrow at the actual common controller points. The common owner stages both
/// cells, common host, services and journal; this adapter owns no second tick.
pub(in crate::hotseat_match::engine) struct NormalRoundEnvironment<'a, 'session, 'host> {
    pub round: &'a mut SuddenDeathRules,
    pub environment: &'a mut EnvironmentRules,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub common: &'a mut NormalEnvironmentHost<'host>,
}
impl NormalRoundEnvironment<'_, '_, '_> {
    /// After existing turn-counter decrement, at the SAME43aa40 eligible visit.
    pub fn advance_round(&mut self, eligibility: RoundEligibility) -> Result<(), String> {
        let mut round = *self.round;
        round.advance_round(eligibility, self)?;
        *self.round = round;
        Ok(())
    }
    /// Existing settled branch, after pause/previous-owner clear, before crates.
    pub fn settled_transition(
        &mut self,
        options: EnvironmentOptions,
    ) -> Result<SettledEnvironmentStep, String> {
        let mut round = *self.round;
        let result = round.settled_transition(
            options.water_rise_pixels,
            options.reduce_energy,
            options.turn_off_user_select,
            self,
        )?;
        *self.round = round;
        Ok(result)
    }
}
impl SuddenDeathHost for NormalRoundEnvironment<'_, '_, '_> {
    type Error = String;
    fn draw_round_delay(&mut self) -> Result<u32, String> {
        self.services
            .with_random(|random| Ok::<_, String>(random.next_u32(GameRandomStream::State1138)))
    }
    fn registered_team_count(&mut self) -> Result<u32, String> {
        Ok(self.common.registered_team_count())
    }
    fn invalid_team_count(&mut self) -> String {
        "Round expiry requires a registered team before division.".into()
    }
    fn request_water(&mut self, pixels: u32, coefficient: u32) -> Result<(), String> {
        self.environment
            .request_water(self.services.environment().waterline, pixels, coefficient);
        self.common.set_shared_action_pending(12)
    }
    fn announce_sudden_death(&mut self) -> Result<(), String> {
        self.common.announce_sudden_death(self.services)
    }
    fn forward_energy_reduction_419(&mut self) -> Result<(), String> {
        self.common.forward_energy_reduction_419(self.services)
    }
    fn selection_mode(&self) -> u8 {
        self.common.selection_mode()
    }
    fn set_selection_mode(&mut self, value: u8) -> Result<(), String> {
        self.common.set_selection_mode(value)
    }
    fn refresh_roster(&mut self) -> Result<(), String> {
        self.common.refresh_environment_roster(self.services)
    }
    fn set_action_pending(&mut self, value: u32) -> Result<(), String> {
        self.common.set_shared_action_pending(value)
    }
}
