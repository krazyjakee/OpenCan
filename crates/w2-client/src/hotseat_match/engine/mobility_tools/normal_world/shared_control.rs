//!Actual61 borrowed side of60's sole common steering/attached-use exports.
//!The wrapper adds only the physical slot; no body, tether or clock is copied.

use super::super::super::ninja_rope::{NormalAttachedWorld, normal_attached_fire};
use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::{
    motion_step::MotionVelocity,
    ninja_rope::{
        AttachedFireHost, AttachedFireOutcome, AttachedFireWords, HangInputs, HangSteeringWorld,
        control_hang,
    },
};

struct World<'a, 'b, 'session> {
    context: &'a mut NormalMobilityContext<'b, 'session>,
    slot: usize,
}

impl HangSteeringWorld for World<'_, '_, '_> {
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
        installed::directional_inputs(self.context, self.slot, inputs)
    }
    fn impulse_114(&mut self, x: i32, y: i32, third: u32) -> Result<(), String> {
        debug_assert_eq!(third, 0);
        self.context
            .services
            .add_match_impulse(self.slot, MotionVelocity { x, y })
            .string_err()?;
        Ok(())
    }
    fn word_2ac(&mut self, value: u32) -> Result<(), String> {
        installed::word_2ac(self.context, self.slot, value)
    }
    fn limit_234(&self) -> Result<i32, String> {
        installed::rope_limit_234(self.context, self.slot)
    }
    fn value_d0(&mut self) -> Result<i32, String> {
        super::super::normal_value_d0(self.context, self.slot)
    }
    fn update_d4(&mut self, value: i32) -> Result<bool, String> {
        super::super::normal_update_d4(self.context, self.slot, value)
    }
    fn value_1d8(&self) -> Result<i32, String> {
        Ok(self.context.action().bungee.spring_1d8)
    }
    fn update_1d8(&mut self, value: i32) -> Result<(), String> {
        self.context.action_mut().bungee.spring_1d8 = value;
        Ok(())
    }
}

impl AttachedFireHost for World<'_, '_, '_> {
    type Error = String;

    fn words(&self) -> Result<AttachedFireWords, String> {
        installed::words(self.context, self.slot)
    }
    fn stop_sound(&mut self) -> Result<(), String> {
        installed::before_fire_45bee0(self.context, self.slot)
    }
    fn throw_423060(&mut self) -> Result<(), String> {
        super::attached_throw::normal_throw_class1(self.context, self.slot).map(|_| ())
    }
    fn deploy_423190(&mut self) -> Result<(), String> {
        installed::deploy(self.context, self.slot)
    }
    fn tool_4232d0(&mut self) -> Result<(), String> {
        let index = self.context.controls.selected_weapons[self.slot];
        let weapon = self.context.configuration.weapons[index];
        if weapon.id.value() == MobilityId::Teleport.raw() {
            let selected = weapon
                .mobility
                .ok_or("The selected Teleport has no prepared mobility descriptor.")?;
            super::attached_teleport::normal_attached_teleport(self.context, self.slot, selected)?;
            return Ok(());
        }
        //The other4/7/15/16 bodies retain their actual family owners.60 has
        //already stopped45bee0 once; this is a direct producer callback.
        installed::dispatch_tool(self.context, self.slot)
    }
    fn class3_words(&mut self, words: AttachedFireWords) -> Result<(), String> {
        installed::attached_class3_words(self.context, self.slot, words)
    }
    fn dispatch_class3(&mut self) -> Result<(), String> {
        installed::dispatch_strike(self.context, self.slot)
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        installed::reset(self.context, self.slot)?;
        //The class3 attached producer completes synchronously here, just as
        //the class1/Teleport wrappers do at their own419480 boundary. Waiting
        //for a later standing principal would retain a second pending use.
        self.context.controls.finish_ammunition(self.slot);
        self.context.flush()
    }
}

impl NormalAttachedWorld for World<'_, '_, '_> {
    fn current_mode(&self) -> Result<u32, String> {
        HangSteeringWorld::mode(self)
    }
}

///At41cd40 before its ordinary timers.60 owns normalization/steering/clear;
///the existing61 BungeeState is the actual1d8 storage read and written above.
pub(in crate::hotseat_match::engine) fn normal_hang_control(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<bool, String> {
    context.check_slot(slot)?;
    control_hang(&mut World { context, slot })
}

///The normal human Aim command becomes the existing401/402 raw common inputs
///in78/79/7a. Preserve earlier flags in the same accepted command window;
///normalization and clearing belong to the single subsequent control visit.
///Other modes retain the existing ordinary weapon-aim owner.
pub(in crate::hotseat_match::engine) fn normal_aim_input(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    up: bool,
    down: bool,
) -> Result<bool, String> {
    context.check_slot(slot)?;
    let actor = context.services.actor(slot).string_err()?;
    if !matches!(
        actor.words().body.contact.landing.entry.word_8c,
        0x78..=0x7a
    ) {
        return Ok(false);
    }
    let common = actor.common();
    let inputs = HangInputs([
        if up { 1 } else { common.word_1c4 },
        if down { 1 } else { common.word_1c8 },
        actor.words().control.word_1cc,
        common.word_1d0,
    ]);
    installed::directional_inputs(context, slot, inputs)?;
    Ok(true)
}

///Route BEFORE the newly selected weapon family. Some(Ignored) consumes the
///attached input without launching, spending stock or inventing a detach.
pub(in crate::hotseat_match::engine) fn normal_attached_use(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<Option<AttachedFireOutcome>, String> {
    context.check_slot(slot)?;
    normal_attached_fire(&mut World { context, slot })
}
