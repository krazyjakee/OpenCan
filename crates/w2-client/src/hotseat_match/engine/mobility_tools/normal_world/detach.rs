use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::{
    mobility_tools::{MobilityDetachOutcome, MobilityDetachWorld, detach_mobility},
    motion_step::MotionVelocity,
};

impl MobilityDetachWorld for NormalMobilityContext<'_, '_> {
    fn input_gate_9d3a(&self, slot: usize) -> Result<u8, String> {
        Ok(self
            .services
            .control_context(slot)
            .string_err()?
            .input_gate_9d3a)
    }
    fn override_ec(&mut self, slot: usize) -> Result<u32, String> {
        installed::override_ec(self, slot)
    }
    fn fall_damage_byte(&self) -> u8 {
        self.configuration.fall_damage_percent
    }
    fn fall_context_154(&mut self, slot: usize, value: u32) -> Result<(), String> {
        self.services
            .set_match_fall_context(slot, value)
            .string_err()
    }
    fn spring_1d8(&self, slot: usize) -> Result<i32, String> {
        self.check_slot(slot)?;
        Ok(self.action().bungee.spring_1d8)
    }
    fn detach_impulse_114(&mut self, slot: usize, impulse: MotionVelocity) -> Result<(), String> {
        self.services
            .add_match_impulse(slot, impulse)
            .string_err()?;
        Ok(())
    }
}

///Before the existing ordinary405/406 movement route. NotHandled permits its
///normal owner; Unchanged is a handled native no-op, never fallback Jump.
pub(in crate::hotseat_match::engine) fn normal_detach(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    tag: u32,
) -> Result<MobilityDetachOutcome, String> {
    context.check_slot(slot)?;
    let outcome = detach_mobility(context, slot, tag)?;
    if outcome == MobilityDetachOutcome::Detached {
        context.action_mut().phase = MobilityPhase::Idle;
    }
    context.flush()?;
    Ok(outcome)
}
