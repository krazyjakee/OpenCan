//! Selected55 consumers of the one recovered attached-fire dispatcher.
//! This host borrows the same actor/registry transaction; attachment physics,
//! steering and detach remain with the installed movement/tool owner.
use super::super::placed_actor::NormalPlacedActorContext;
use super::PlacedFamily;
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    launch_record::{LaunchRecordInput, launch_record_words},
    motion_step::MotionVelocity,
    ninja_rope::{
        AttachedFireHost, AttachedFireWords, Class1ThrowField, Class1ThrowHost, attached_fire,
        throw_attached_class1,
    },
};

struct Host<'a, 'borrow, 'session> {
    context: &'a mut NormalPlacedActorContext<'borrow, 'session>,
}

impl Host<'_, '_, '_> {
    fn selected_words(&self) -> Result<AttachedFireWords, String> {
        let ctx = &self.context;
        let cells = ctx.controls.animal_actor[ctx.slot];
        Ok(AttachedFireWords {
            selected_168: cells.selected_168,
            input_260: cells.input_260,
            discriminators: ctx.settings()?.family.discriminators(),
            uses_258: cells.uses_258,
            aim_lock_23c: ctx.controls.rope[ctx.slot].word_23c as u32,
            charge_21c: ctx.controls.shooting[ctx.slot].charge,
            word_264: cells.ordinal_264 as u32,
            word_268: cells.total_268 as u32,
        })
    }
}

impl AttachedFireHost for Host<'_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<AttachedFireWords, String> {
        self.selected_words()
    }
    fn stop_sound(&mut self) -> Result<(), String> {
        self.context.controls.firearm_loop[self.context.slot] = false;
        Ok(())
    }
    fn throw_423060(&mut self) -> Result<(), String> {
        throw_attached_class1(self).map(|_| ())
    }
    fn deploy_423190(&mut self) -> Result<(), String> {
        self.context.airborne_drop(true).map(|_| ())
    }
    fn tool_4232d0(&mut self) -> Result<(), String> {
        Err("A selected placed explosive cannot enter the attached tool producer.".into())
    }
    fn class3_words(&mut self, _: AttachedFireWords) -> Result<(), String> {
        Err("A selected placed explosive cannot enter the attached class3 producer.".into())
    }
    fn dispatch_class3(&mut self) -> Result<(), String> {
        Err("A selected placed explosive has no class3 factory.".into())
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        self.context.finish()
    }
}

impl Class1ThrowHost for Host<'_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<AttachedFireWords, String> {
        self.selected_words()
    }
    fn write_word(&mut self, field: Class1ThrowField, value: u32) -> Result<(), String> {
        let ctx = &mut self.context;
        match field {
            Class1ThrowField::AimLock23c => ctx.controls.rope[ctx.slot].word_23c = value as i32,
            Class1ThrowField::Word264 => {
                ctx.controls.animal_actor[ctx.slot].ordinal_264 = value as i32
            }
            Class1ThrowField::Uses258 => ctx.controls.animal_actor[ctx.slot].uses_258 = value,
            Class1ThrowField::Word268 => {
                ctx.controls.animal_actor[ctx.slot].total_268 = value as i32
            }
            Class1ThrowField::Charge21c => ctx.controls.shooting[ctx.slot].charge = value as i32,
        }
        Ok(())
    }
    fn velocity_60(&mut self) -> Result<MotionVelocity, String> {
        let actor = self
            .context
            .services
            .actor(self.context.slot)
            .string_err()?;
        let landing = actor.words().body.contact.landing;
        Ok(MotionVelocity::new(
            landing.velocity_x,
            landing.entry.velocity_y,
        ))
    }
    fn position_5c(&mut self) -> Result<GroundPosition, String> {
        Ok(self
            .context
            .services
            .actor(self.context.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .position)
    }
    fn descriptor_kind(&self) -> Result<u32, String> {
        Ok(self.selected_words()?.discriminators[1])
    }
    fn dispatch(
        &mut self,
        position: GroundPosition,
        direction: MotionVelocity,
    ) -> Result<(), String> {
        //The sole423060 kernel has already applied its ordered scalar stores.
        //Read CURRENT identity/descriptor/fuse/charge after those stores, then
        //use the existing checked factory and synchronous constructor effects.
        let words = self.selected_words()?;
        let ctx = &mut self.context;
        let entry = ctx
            .services
            .actor(ctx.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let shooting = ctx.controls.shooting[ctx.slot];
        let packet = launch_record_words(LaunchRecordInput {
            position,
            velocity: direction,
            descriptor_class: words.discriminators[0],
            descriptor_kind: words.discriminators[1],
            descriptor_subtype: words.discriminators[2],
            actor_21c: words.charge_21c,
            identity: [entry.word_134, entry.word_138],
            auxiliary: ctx.controls.targets[ctx.slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            selector_294: i32::from(shooting.high_bounce),
            selector_290: i32::from(shooting.fuse),
        });
        ctx.construct(packet)
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        self.context.finish()
    }
}

///Called at the ordinary admitted human Fire boundary, before grounded
///charging. No implicit detach, actor mode change, launch-angle RNG or second
///tick. Unsupported/current other families remain with their own consumer.
pub(in crate::hotseat_match::engine) fn normal_attached_placed_fire(
    context: &mut NormalPlacedActorContext<'_, '_>,
) -> Result<bool, String> {
    if !matches!(context.mode()?, 0x78..=0x7a) {
        return Ok(false);
    }
    let settings = context.settings()?;
    if !matches!(
        settings.family,
        PlacedFamily::Dynamite
            | PlacedFamily::DeployableMine
            | PlacedFamily::HolyGrenade
            | PlacedFamily::MingVase
    ) {
        return Ok(false);
    }
    //Selection is a retained checked human choice. Bind its168 at the same
    //action boundary as grounded/drop consumers; the original kernel still
    //reads the actual260 guard and rereads current cells after the one stop.
    context.controls.animal_actor[context.slot].selected_168 = settings.family.physical_id();
    attached_fire(&mut Host { context })?;
    Ok(true)
}
