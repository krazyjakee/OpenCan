use super::super::super::rope_host;
use super::*;
use crate::StringErr;
use w2_sim::ninja_rope::{RopeDetachHost, RopeDetachOutcome, detach_rope};

struct World<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
}
impl RopeDetachHost for World<'_, '_, '_, '_> {
    type Error = String;
    fn mode(&self) -> Result<u32, String> {
        Ok(self
            .context
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c)
    }
    fn input_gate_9d3a(&self) -> Result<u8, String> {
        Ok(self
            .context
            .services
            .control_context(self.slot)
            .string_err()?
            .input_gate_9d3a)
    }
    fn override_ec(&mut self) -> Result<u32, String> {
        rope_host::override_ec(self.context, self.slot)
    }
    fn byte_9d1d(&self) -> Result<u8, String> {
        //Accepted GAME copybase90e8+c35=9d1d, OPT12/fall_damage byte.
        Ok(self.context.configuration.fall_damage_percent)
    }
    fn write_154(&mut self, value: u32) -> Result<(), String> {
        self.context
            .services
            .set_match_fall_context(self.slot, value)
            .string_err()
    }
    fn enter_72(&mut self) -> Result<(), String> {
        let pose = self.context.resources.pose(0x17, 0)?;
        rope_host::common_entry(self.context, self.slot, 0x72, true, &[pose])
    }
    fn write_238(&mut self, value: i32) -> Result<(), String> {
        self.context.state_mut(self.slot)?.word_238 = value;
        Ok(())
    }
}

///Actual Jump405/406 normal adapter, before the ordinary clear104 movement
///consumer rejects an attached body. Angle is the event-start104 getter value.
pub(in crate::hotseat_match::engine) fn normal_detach(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    tag: u32,
    angle_at_event_start: i32,
) -> Result<RopeDetachOutcome, String> {
    let outcome = detach_rope(&mut World { context, slot }, tag, angle_at_event_start)?;
    context.journal.flush(context.services).string_err()?;
    Ok(outcome)
}
