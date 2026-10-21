use super::NormalEnvironmentHost;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    environment_rules::{
        EnvelopeOutput, EnvelopeState, EnvironmentProgressHost, EnvironmentRules, WaterBounds,
    },
    worm_movement::MovementMatchServices,
};

pub(in crate::hotseat_match::engine) struct NormalEnvironmentProgress<'a, 'session, 'host> {
    pub state: &'a mut EnvironmentRules,
    pub envelope: &'a mut EnvelopeState,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub common: &'a mut NormalEnvironmentHost<'host>,
}
impl NormalEnvironmentProgress<'_, '_, '_> {
    /// Root calls at core3ea after ordinary children/4279f0 and before existing
    /// message presentation428410. No elapsed-duration/render callback input.
    /// The same complete match transaction rolls back ALL borrowed resources.
    pub fn advance_after_children(&mut self) -> Result<EnvelopeOutput, String> {
        let mut state = *self.state;
        let mut envelope = *self.envelope;
        state.advance_water(self)?;
        let output = state.advance_envelope(&mut envelope, self)?;
        *self.state = state;
        *self.envelope = envelope;
        Ok(output)
    }
}
impl EnvironmentProgressHost for NormalEnvironmentProgress<'_, '_, '_> {
    type Error = String;
    fn invalid_progress_divisor(&mut self, value: u32) -> String {
        format!("Environmental request {value:#x} has a zero wrapped50-word divisor.")
    }
    fn waterline(&self) -> i32 {
        self.services.environment().waterline
    }
    fn world_bounds(&self) -> WaterBounds {
        self.common.environment_world_bounds()
    }
    fn lower_waterline_one(&mut self, waterline: i32) -> Result<(), String> {
        let mut environment = self.services.environment();
        environment.waterline = waterline;
        self.services.set_environment(environment);
        self.common
            .lower_terrain_water_row(self.services, waterline)
    }
    fn publish_waterline(&mut self) -> Result<(), String> {
        //Every actor/body/terrain contact borrows the same environment.waterline.
        Ok(())
    }
    fn publish_lower_bound(&mut self, lower: i32, removal: i32) -> Result<(), String> {
        self.common.publish_environment_lower_bound(lower, removal)
    }
    fn refresh_action_pending(&mut self) -> Result<(), String> {
        self.common.set_shared_action_pending(12)
    }
    fn publish_envelope(&mut self, output: EnvelopeOutput) -> Result<(), String> {
        self.common.retain_environment_envelope(output)
    }
}
