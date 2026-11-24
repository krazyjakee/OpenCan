use super::*;
use w2_sim::mobility_tools::{MobilityDetachOutcome, detach_mobility};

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
