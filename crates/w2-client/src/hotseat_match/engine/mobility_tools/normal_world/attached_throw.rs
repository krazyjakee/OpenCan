//! Direct423060 on the SAME borrowed mobility actor, after60's one45bee0.
//! The recovered algorithm stays in60; this host lends the existing factory.

use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    launch_record::{LaunchRecordInput, launch_record_words},
    mobility_tools::AttachedTeleportCell,
    motion_step::MotionVelocity,
    ninja_rope::{AttachedFireWords, Class1ThrowField, Class1ThrowHost, throw_attached_class1},
};

struct World<'a, 'b, 'session> {
    context: &'a mut NormalMobilityContext<'b, 'session>,
    slot: usize,
}

impl Class1ThrowHost for World<'_, '_, '_> {
    type Error = String;

    fn words(&self) -> Result<AttachedFireWords, String> {
        let mut words = installed::words(self.context, self.slot)?;
        words.uses_258 = self.context.action().uses_258 as u32;
        words.charge_21c = self.context.controls.shooting[self.slot].charge;
        Ok(words)
    }

    fn write_word(&mut self, field: Class1ThrowField, value: u32) -> Result<(), String> {
        //One requested scalar per source operation. The shared setter already
        //names these same23c/264/268 cells for attached Teleport; it must never
        //write a whole snapshot or execute a class3 prelude here.
        let cell = match field {
            Class1ThrowField::AimLock23c => AttachedTeleportCell::AimLock23c,
            Class1ThrowField::Word264 => AttachedTeleportCell::Ordinal264,
            Class1ThrowField::Word268 => AttachedTeleportCell::Total268,
            Class1ThrowField::Uses258 => {
                self.context.action_mut().uses_258 = value as i32;
                return Ok(());
            }
            Class1ThrowField::Charge21c => {
                self.context.controls.shooting[self.slot].charge = value as i32;
                return Ok(());
            }
        };
        installed::store(self.context, self.slot, cell, value)
    }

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

    fn position_5c(&mut self) -> Result<GroundPosition, String> {
        Ok(self
            .context
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .position)
    }

    fn descriptor_kind(&self) -> Result<u32, String> {
        Ok(self.words()?.discriminators[1])
    }

    fn dispatch(
        &mut self,
        position: GroundPosition,
        direction: MotionVelocity,
    ) -> Result<(), String> {
        //Read all metadata at dispatch, AFTER the pure producer's final kind
        //reread and charge store. ctx.settings is the running30/31 descriptor,
        //not this newly selected class1 weapon. No424090 or momentum addition.
        let words = self.words()?;
        let entry = self
            .context
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let shooting = self.context.controls.shooting[self.slot];
        let packet = launch_record_words(LaunchRecordInput {
            position,
            velocity: direction,
            descriptor_class: words.discriminators[0],
            descriptor_kind: words.discriminators[1],
            descriptor_subtype: words.discriminators[2],
            actor_21c: words.charge_21c,
            identity: [entry.word_134, entry.word_138],
            auxiliary: self.context.controls.targets[self.slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            selector_294: i32::from(shooting.high_bounce),
            selector_290: i32::from(shooting.fuse),
        });
        self.context.flush()?;
        installed::dispatch_class1(self.context, self.slot, packet)?;
        self.context.flush()
    }

    fn reset_419480(&mut self) -> Result<(), String> {
        installed::reset(self.context, self.slot)?;
        self.context.action_mut().uses_258 = 0;
        self.context.controls.finish_ammunition(self.slot);
        self.context.flush()
    }
}

///A false recheck is the handled original no-op. Errors propagate to the
///existing outer MatchCore transaction, including common scalar/factory writes.
pub(in crate::hotseat_match::engine) fn normal_throw_class1(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<bool, String> {
    context.check_slot(slot)?;
    let result = throw_attached_class1(&mut World { context, slot })?;
    context.flush()?;
    Ok(result)
}
