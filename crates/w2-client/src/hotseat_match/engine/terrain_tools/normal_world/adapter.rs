use super::super::host;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::terrain_tools::ToolRosterOperation;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::melee::{ContactCandidate, ContactHit, MeleeContacts};
use w2_sim::random::GameRandomStream;
use w2_sim::terrain_tools::{DigActorView, DigMask, TerrainToolWorld};

fn slot(source: u32) -> Result<usize, String> {
    if source < MATCH_WORMS as u32 {
        Ok(source as usize)
    } else {
        Err("A terrain-tool principal requires a physical actor identity.".to_owned())
    }
}
impl MeleeContacts for NormalTerrainToolContext<'_, '_> {
    type Cursor = usize;
    type Error = String;
    fn begin(&mut self) -> Result<usize, String> {
        MeleeContacts::begin(&mut self.common)
    }
    fn next(&mut self, cursor: &mut usize) -> Result<Option<ContactCandidate>, String> {
        MeleeContacts::next(&mut self.common, cursor)
    }
    fn hit(&mut self, source: u32, target: u32, hit: ContactHit) -> Result<(), String> {
        MeleeContacts::hit(&mut self.common, source, target, hit)
    }
    fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), String> {
        self.common.sound(source, cue, kind)
    }
    fn effect(&mut self, source: u32, position: [i32; 2], resource: u32) -> Result<(), String> {
        MeleeContacts::effect(&mut self.common, source, position, resource)
    }
}
impl TerrainToolWorld for NormalTerrainToolContext<'_, '_> {
    fn view(&self, source: u32) -> Result<DigActorView, String> {
        let slot = slot(source)?;
        let words = self.common.services.actor(slot).string_err()?.words();
        Ok(DigActorView {
            position: [
                words.body.contact.landing.position.x,
                words.body.contact.landing.position.y,
            ],
            facing: words.body.contact.word_1a0 as i32,
            aim: self.common.controls.shooting[slot].aim,
            provider_resource: words.provider.current.resource_8,
            collision_mask: words.body.word_7c,
        })
    }
    fn actor_update(&mut self, source: u32) -> Result<(), String> {
        //Committed418a80 presentation read, with no input/RNG/cache/clock write.
        self.common.services.actor(slot(source)?).string_err()?;
        Ok(())
    }
    fn enter_mode(&mut self, source: u32, mode: u32) -> Result<(), String> {
        host::common_entry(self, slot(source)?, mode)
    }
    fn provider(&mut self, source: u32, resource: u32, clear: bool) -> Result<(), String> {
        let pose = self.common.resources.pose(resource, 0)?;
        self.common
            .services
            .set_match_provider(slot(source)?, clear, &[pose])
            .string_err()
    }
    fn provider_phase(&mut self, source: u32, phase: i32) -> Result<(), String> {
        self.common
            .services
            .set_match_phase(slot(source)?, phase as u32)
            .string_err()
    }
    fn clear_provider(&mut self, source: u32) -> Result<(), String> {
        self.common
            .services
            .set_match_provider(slot(source)?, true, &[])
            .string_err()
    }
    fn selected_aim_resource(&self, source: u32) -> Result<u32, String> {
        host::selected_aim_resource(self, slot(source)?)
    }
    fn append_provider_at(&mut self, source: u32, resource: u32, phase: i32) -> Result<(), String> {
        let pose = self.common.resources.pose(resource, phase as u32)?;
        self.common
            .services
            .set_match_provider(slot(source)?, false, &[pose])
            .string_err()
    }
    fn clear_aim_tracking(&mut self, source: u32) -> Result<(), String> {
        host::clear_aim_tracking(self, slot(source)?)
    }
    fn body_90(&mut self, source: u32, value: u32) -> Result<(), String> {
        host::body_90(self, slot(source)?, value)
    }
    fn mark_team(&mut self, source: u32, marker: u32) -> Result<(), String> {
        let identity = self.tool_identity(source)?;
        host::roster(self, identity, ToolRosterOperation::Mark416080, marker)
    }
    fn acknowledge_team(&mut self, source: u32, marker: u32) -> Result<(), String> {
        let identity = self.tool_identity(source)?;
        host::roster(
            self,
            identity,
            ToolRosterOperation::Acknowledge4160c0,
            marker,
        )
    }
    fn draw_1138(&mut self) -> Result<u32, String> {
        self.common
            .services
            .with_random(|random| Ok(random.next_u32(GameRandomStream::State1138)))
    }
    fn erase(&mut self, mask: DigMask, pixel: [i32; 2]) -> Result<(), String> {
        host::stamp(self, mask, pixel)
    }
    fn try_position(&mut self, source: u32, target: [i32; 2]) -> Result<bool, String> {
        host::position_fc(self, slot(source)?, target)
    }
    fn position_f8(&mut self, source: u32, target: [i32; 2]) -> Result<bool, String> {
        host::position_f8(self, slot(source)?, target)
    }
    fn entry_18c(&mut self, source: u32, value: u32) -> Result<(), String> {
        host::entry_18c(self, slot(source)?, value)
    }
    fn registry_collision(&mut self, source: u32, target: [i32; 2]) -> Result<bool, String> {
        host::registry_collision(self, slot(source)?, target)
    }
    fn collision_mask(&mut self, source: u32, value: u32) -> Result<(), String> {
        host::collision_mask(self, slot(source)?, value)
    }
    fn loop_active(&self, source: u32) -> Result<bool, String> {
        host::loop_active(self, slot(source)?)
    }
    fn start_loop(&mut self, source: u32, words: [u32; 4]) -> Result<(), String> {
        host::start_loop(self, slot(source)?, words)
    }
    fn loop_volume(&mut self, source: u32, volume: i32) -> Result<(), String> {
        host::loop_volume(self, slot(source)?, volume)
    }
}
