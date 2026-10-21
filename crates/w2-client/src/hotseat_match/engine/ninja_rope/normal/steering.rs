use super::super::super::rope_host;
use super::*;
use crate::StringErr;
use w2_sim::{
    motion_step::MotionVelocity,
    ninja_rope::{HangInputs, HangSteeringWorld, control_hang},
};

struct World<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
}
impl HangSteeringWorld for World<'_, '_, '_, '_> {
    type Error = String;
    fn velocity_60(&mut self) -> Result<MotionVelocity, String> {
        let body = self
            .context
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body;
        Ok(MotionVelocity::new(
            body.contact.landing.velocity_x,
            body.contact.landing.entry.velocity_y,
        ))
    }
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
    fn inputs(&self) -> Result<HangInputs, String> {
        let actor = self.context.services.actor(self.slot).string_err()?;
        let common = actor.common();
        Ok(HangInputs([
            common.word_1c4,
            common.word_1c8,
            actor.words().control.word_1cc,
            common.word_1d0,
        ]))
    }
    fn write_inputs(&mut self, inputs: HangInputs) -> Result<(), String> {
        rope_host::directional_inputs(self.context, self.slot, inputs)
    }
    fn impulse_114(&mut self, x: i32, y: i32, third: u32) -> Result<(), String> {
        debug_assert_eq!(third, 0);
        let _ = self
            .context
            .services
            .add_match_impulse(self.slot, MotionVelocity { x, y })
            .string_err()?;
        Ok(())
    }
    fn word_2ac(&mut self, value: u32) -> Result<(), String> {
        rope_host::word_2ac(self.context, self.slot, value)
    }
    fn limit_234(&self) -> Result<i32, String> {
        Ok(self.context.state(self.slot)?.word_234)
    }
    fn value_d0(&mut self) -> Result<i32, String> {
        super::super::normal_value_d0(self.context, self.slot)
    }
    fn update_d4(&mut self, value: i32) -> Result<bool, String> {
        super::super::normal_update_d4(self.context, self.slot, value)
    }
    fn value_1d8(&self) -> Result<i32, String> {
        rope_host::value_1d8(self.context, self.slot)
    }
    fn update_1d8(&mut self, value: i32) -> Result<(), String> {
        rope_host::update_1d8(self.context, self.slot, value)
    }
}

///Actual41cd40 rope78 common-input visit, before ordinary signed timers. The
///same pure body is exported to61 for its borrowed Bungee79 world/1d8.
pub(in crate::hotseat_match::engine) fn normal_hang_control(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<bool, String> {
    control_hang(&mut World { context, slot })
}

///Translate accepted human Aim commands into the same401/402 common input
///cells while actually hanging from a rope. Do not rerun420060 or replace the
///attached provider with an aiming pose. Opposing flags are preserved here;
///the single later control_hang visit normalizes and consumes them together.
pub(in crate::hotseat_match::engine) fn normal_aim_input(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    up: bool,
    down: bool,
) -> Result<bool, String> {
    let mut world = World { context, slot };
    if world.mode()? != 0x78 {
        return Ok(false);
    }
    let mut inputs = world.inputs()?;
    if up {
        inputs.0[0] = 1;
    }
    if down {
        inputs.0[1] = 1;
    }
    world.write_inputs(inputs)?;
    Ok(true)
}
