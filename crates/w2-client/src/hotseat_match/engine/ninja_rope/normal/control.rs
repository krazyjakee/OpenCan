use super::super::super::rope_host;
use super::*;
use crate::StringErr;
use w2_sim::ninja_rope::{RopeControlHost, RopeControlWords, begin_rope_use, repeat_swing_shot};

///Actual420060 rope selection/aim entry. Missing real sprite metadata returns
///an error; no substitute resource, provider rate or geometry is fabricated.
pub(in crate::hotseat_match::engine) fn normal_aim(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    old_mode: u32,
    aim: i32,
    selected_168: u32,
) -> Result<i32, String> {
    rope_host::charge_21c(context, slot, 0)?;
    let Some(plan) = w2_sim::ninja_rope::prepare_aim(old_mode, aim, selected_168) else {
        return Ok(aim);
    };
    let mut poses = Vec::with_capacity(2);
    if let Some(resource) = plan.preceding_resource {
        poses.push(context.resources.pose(resource, 0)?);
    }
    poses.push(context.resources.pose(plan.resource, plan.provider_phase)?);
    context
        .services
        .set_match_provider(slot, true, &poses)
        .string_err()?;
    context.state_mut(slot)?.word_240 = 0;
    context.state_mut(slot)?.word_23c = 1;
    rope_host::aim_220(context, slot, plan.aim_220)?;
    Ok(plan.aim_220)
}

struct ControlHost<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
    aim: i32,
    settings: super::super::RopeSettings,
}
impl RopeControlHost for ControlHost<'_, '_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<RopeControlWords, String> {
        rope_host::control_words(self.context, self.slot)
    }
    fn roster_blocked(&mut self) -> Result<bool, String> {
        rope_host::roster_blocked(self.context, self.slot)
    }
    fn fire_words(&mut self, values: [u32; 3]) -> Result<(), String> {
        rope_host::fire_words(self.context, self.slot, values)
    }
    fn stop_sound(&mut self) -> Result<(), String> {
        self.context.stop_sound(self.slot)
    }
    fn enter(&mut self, mode: u32) -> Result<(), String> {
        rope_host::common_entry(self.context, self.slot, mode, false, &[])?;
        normal_enter(self.context, self.slot, self.aim, self.settings)
    }
}

///Owned actual control adapter at423490. Mode72 retains its special branch
///even after a selection change; ordinary/airborne first use reads the current
///checked descriptor. Attached78/79/7a must first use the separate recovered
///normal_rope_attached_fire route, regardless of the newly selected family.
pub(in crate::hotseat_match::engine) fn normal_fire(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    aim: i32,
    settings: super::super::RopeSettings,
) -> Result<bool, String> {
    let input = rope_host::control_words(context, slot)?;
    if input.mode_8c == 0x72 {
        let mut words = context.snapshot(slot)?;
        return repeat_swing_shot(
            &mut words,
            input.mode_8c,
            &mut EntryHost {
                context,
                slot,
                pose: None,
            },
        );
    }
    if matches!(input.mode_8c, 0x75..=0x77 | 0x7b) {
        if input.discriminators != w2_sim::ninja_rope::DISCRIMINATORS {
            return Ok(false);
        }
        return normal_refire(
            context,
            slot,
            aim,
            settings,
            input.selected_168,
            input.input_260,
        );
    }
    begin_rope_use(&mut ControlHost {
        context,
        slot,
        aim,
        settings,
    })
}
