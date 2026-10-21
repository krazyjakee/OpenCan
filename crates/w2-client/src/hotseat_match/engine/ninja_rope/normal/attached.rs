use super::super::super::rope_host;
use super::NormalRopeContext;
use crate::StringErr;
use w2_sim::ninja_rope::{AttachedFireHost, AttachedFireOutcome, AttachedFireWords, attached_fire};

///Actual borrowed normal context supplied by the consuming family adapter.
///61 implements this for its SAME mutable actor/BungeeState/normal host; common
///receiver bindings remain with ROOT, algorithms stay in their owned children.
pub(in crate::hotseat_match::engine) trait NormalAttachedWorld:
    AttachedFireHost<Error = String>
{
    fn current_mode(&self) -> Result<u32, String>;
}

///Call BEFORE dispatching by newly selected family. Some(Ignored) means the
///attached input was handled as an original no-op, never a ballistic fallback.
///No attachment/constraint/body clone, second clock or owner is introduced.
pub(in crate::hotseat_match::engine) fn normal_attached_fire<W: NormalAttachedWorld>(
    world: &mut W,
) -> Result<Option<AttachedFireOutcome>, String> {
    if !matches!(world.current_mode()?, 0x78..=0x7a) {
        return Ok(None);
    }
    attached_fire(world).map(Some)
}

struct World<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
}
impl AttachedFireHost for World<'_, '_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<AttachedFireWords, String> {
        rope_host::attached_words(self.context, self.slot)
    }
    fn stop_sound(&mut self) -> Result<(), String> {
        self.context.stop_sound(self.slot)
    }
    fn throw_423060(&mut self) -> Result<(), String> {
        super::attached_throw::normal_throw_class1(self.context, self.slot).map(|_| ())
    }
    fn deploy_423190(&mut self) -> Result<(), String> {
        self.context
            .journal
            .flush(self.context.services)
            .string_err()?;
        self.context.families.deploy_423190(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
        )
    }
    fn tool_4232d0(&mut self) -> Result<(), String> {
        self.context
            .journal
            .flush(self.context.services)
            .string_err()?;
        self.context.families.tool_4232d0(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
        )
    }
    fn class3_words(&mut self, words: AttachedFireWords) -> Result<(), String> {
        self.context.state_mut(self.slot)?.word_23c = words.aim_lock_23c as i32;
        rope_host::class3_words(self.context, self.slot, words)
    }
    fn dispatch_class3(&mut self) -> Result<(), String> {
        self.context
            .journal
            .flush(self.context.services)
            .string_err()?;
        self.context.families.dispatch_class3(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
        )
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        rope_host::reset(self.context, self.slot)
    }
}
impl NormalAttachedWorld for World<'_, '_, '_, '_> {
    fn current_mode(&self) -> Result<u32, String> {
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
}

///Concrete60 side of the same generic borrowed export consumed by61. No
///selected-rope gate is added: a different newly selected family dispatches
///through its actual owner at this input visit.
pub(in crate::hotseat_match::engine) fn normal_rope_attached_fire(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<Option<AttachedFireOutcome>, String> {
    let result = normal_attached_fire(&mut World { context, slot })?;
    context.journal.flush(context.services).string_err()?;
    Ok(result)
}
