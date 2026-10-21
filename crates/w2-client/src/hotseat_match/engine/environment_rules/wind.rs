use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    environment_rules::{WindHost, select_wind},
    random::GameRandomStream,
    worm_movement::MovementMatchServices,
};

pub(in crate::hotseat_match::engine) struct NormalWindEnvironment<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
}
impl NormalWindEnvironment<'_, '_> {
    ///438fd0 asks the selected registered actor for7d0. Table41e804 index0
    ///selects41e6eb: virtual5c writes actorCC/D0 to output words0/1. The caller
    ///passes word0 BY VALUE to438d30, after rounding the round counter.
    pub fn select_for_actor(&mut self, slot: usize, strength: u8) -> Result<i32, String> {
        let query_word = self
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .position
            .x;
        self.select(query_word, strength)
    }
    pub fn select(&mut self, query_word: i32, strength: u8) -> Result<i32, String> {
        select_wind(query_word, strength, self)
    }
}
impl WindHost for NormalWindEnvironment<'_, '_> {
    type Error = String;
    fn draw_wind(&mut self) -> Result<u32, String> {
        self.services
            .with_random(|r| Ok::<_, String>(r.next_u32(GameRandomStream::State1138)))
    }
    fn current_wind(&mut self) -> Result<i32, String> {
        Ok(self.services.environment().force_x)
    }
    fn publish_wind(&mut self, force: i32) -> Result<(), String> {
        let mut environment = self.services.environment();
        environment.force_x = force;
        //Existing children read the registry14 projection of this same force_x
        //at their next visit; nothing else is published.
        self.services.set_environment(environment);
        Ok(())
    }
}
