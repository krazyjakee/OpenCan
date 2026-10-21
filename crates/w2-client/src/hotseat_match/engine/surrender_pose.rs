//!41fe40's persistent surrendered-team idle provider. This is the SAME live
//!provider after its one prefix step, never a separate flag icon or clock.
//!The shared [`idle_pose`](super::idle_pose) principal selects its10f target.
use super::{MatchControls, PreparedMatchResources, idle_pose};
use w2_sim::worm_movement::{MovementSessionError, PreparedControl};

///415dd0 is the sole retained team flag. Bind its service input before any
///41fd10 entry; the existing movement canonical owner already includes it.
pub(super) fn bind(
    actor: &mut PreparedControl,
    controls: &MatchControls,
) -> Result<(), MovementSessionError> {
    let team = actor.words().body.contact.landing.entry.word_134;
    let flag = team
        .checked_sub(1)
        .and_then(|team| controls.surrendered.get(team as usize))
        .ok_or(MovementSessionError::Bounds("idle surrender team identity"))?;
    actor.set_match_idle_team_gate(*flag);
    Ok(())
}

pub(super) fn idle(actor: &PreparedControl, controls: &MatchControls) -> bool {
    let entry = actor.words().body.contact.landing.entry;
    entry.word_8c == 0x65
        && entry
            .word_134
            .checked_sub(1)
            .and_then(|team| controls.surrendered.get(team as usize))
            .is_some_and(|flag| *flag != 0)
}

///Call only after the actual serialized41d/death receiver has consumed its
///visit. The remaining idle65 actor retains constructor148=0; this bounded
///consumer does not fabricate the separate148!=0/5d death presentation.
pub(super) fn control(
    slot: usize,
    actor: &mut PreparedControl,
    controls: &MatchControls,
    resources: &PreparedMatchResources,
) -> Result<(), MovementSessionError> {
    if !idle(actor, controls) {
        return Ok(());
    }
    idle_pose::control(slot, actor, controls, resources)
}
