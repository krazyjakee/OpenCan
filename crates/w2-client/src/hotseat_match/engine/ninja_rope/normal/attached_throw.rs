use super::super::super::rope_host;
use super::NormalRopeContext;
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    launch_record::{LaunchRecordInput, launch_record_words},
    motion_step::MotionVelocity,
    ninja_rope::{AttachedFireWords, Class1ThrowField, Class1ThrowHost, throw_attached_class1},
};

struct World<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
}
impl Class1ThrowHost for World<'_, '_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<AttachedFireWords, String> {
        rope_host::attached_words(self.context, self.slot)
    }
    fn write_word(&mut self, field: Class1ThrowField, value: u32) -> Result<(), String> {
        if field == Class1ThrowField::AimLock23c {
            self.context.state_mut(self.slot)?.word_23c = value as i32;
            Ok(())
        } else {
            rope_host::throw_word(self.context, self.slot, field, value)
        }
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
        //423b70 observes the CURRENT descriptor, coefficient and metadata.
        //Reuse its accepted packet composer; never add actor velocity twice
        //or consume424090's ordinary class1 launch-angle random draw.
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
        self.context
            .journal
            .flush(self.context.services)
            .string_err()?;
        self.context.families.dispatch_packet(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
            packet,
        )?;
        self.context
            .journal
            .flush(self.context.services)
            .string_err()
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        rope_host::reset(self.context, self.slot)
    }
}

///Actual direct423060 adapter after the outer stop. Root supplies only the
///borrowed common stores/factory;61 consumes the same pure Class1ThrowHost
///export on its own actual NormalMobilityContext for79/7a.
pub(in crate::hotseat_match::engine) fn normal_throw_class1(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<bool, String> {
    let result = throw_attached_class1(&mut World { context, slot })?;
    context.journal.flush(context.services).string_err()?;
    Ok(result)
}
