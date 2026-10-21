use super::super::super::rope_host;
use super::*;
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    motion_step::MotionVelocity,
    ninja_rope::{RopeActorView, RopeFlightWorld, RopeUseWords},
};

impl RopeFlightWorld for NormalRopeContext<'_, '_, '_> {
    type Error = String;
    fn view(&self, slot: usize) -> Result<RopeActorView, String> {
        let words = self.services.actor(slot).string_err()?.words();
        let aux = rope_host::auxiliary(self, slot)?;
        Ok(RopeActorView {
            position: words.body.contact.landing.position,
            word_13c: words.control.word_13c,
            word_140: aux.word_140,
            mode_8c: words.body.contact.landing.entry.word_8c,
        })
    }
    fn velocity(&self, slot: usize) -> Result<MotionVelocity, String> {
        let body = self.services.actor(slot).string_err()?.words().body;
        Ok(MotionVelocity::new(
            body.contact.landing.velocity_x,
            body.contact.landing.entry.velocity_y,
        ))
    }
    fn terrain_solid(&mut self, x: i32, y: i32) -> Result<bool, String> {
        crate::hotseat_match::engine::terrain_changes::sample_417590(
            self.resources,
            self.terrain,
            [x, y],
        )
    }
    fn try_position(&mut self, slot: usize, target: GroundPosition) -> Result<bool, String> {
        rope_host::position_fc(self, slot, target)
    }
    fn attach_c8(&mut self, slot: usize, target: GroundPosition) -> Result<bool, String> {
        super::super::normal_attach_c8(self, slot, target)
    }
    fn publish_word(&mut self, slot: usize, field: RopeField, value: i32) -> Result<(), String> {
        self.commit_word(slot, field, value)
    }
    fn current_word(&self, slot: usize, field: RopeField) -> Result<i32, String> {
        let words = self.snapshot(slot)?;
        Ok(match field {
            RopeField::Word224 => words.word_224,
            RopeField::Word228 => words.word_228,
            RopeField::Word22c => words.word_22c,
            RopeField::Word230 => words.word_230,
            RopeField::Word238 => words.word_238,
            RopeField::Word23c => words.word_23c,
        })
    }
    fn enter(&mut self, slot: usize, mode: u32) -> Result<(), String> {
        //422060 mode78 clears/enqueues resource16, then its label projection
        //reads the already-published actual228. Common4194f0 belongs to ROOT.
        let pose = self.resources.pose(0x16, 0)?;
        rope_host::common_entry(self, slot, mode, true, &[pose])
    }
    fn sound(&mut self, slot: usize, cue: u32) -> Result<(), String> {
        self.services
            .emit_match_effect_kind(slot, cue, 3)
            .string_err()?;
        self.journal.flush(self.services).string_err()
    }
    fn roster_415f80(&mut self, slot: usize, value: u32) -> Result<(), String> {
        rope_host::roster_415f80(self, slot, value)
    }
    fn roster_415f00(&mut self, slot: usize, value: u32) -> Result<(), String> {
        rope_host::roster_415f00(self, slot, value)
    }
    fn use_words(&self, slot: usize) -> Result<RopeUseWords, String> {
        rope_host::use_words(self, slot)
    }
    fn uses_258(&mut self, slot: usize, count: u32) -> Result<(), String> {
        rope_host::uses_258(self, slot, count)
    }
    fn command_424(&mut self, slot: usize, words: [u32; 8]) -> Result<(), String> {
        rope_host::command_424(self, slot, words)
    }
    fn reset_419480(&mut self, slot: usize) -> Result<(), String> {
        rope_host::reset(self, slot)
    }
}
