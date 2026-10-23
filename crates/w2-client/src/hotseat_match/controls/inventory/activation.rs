//!The modeled413 actor effects in their actual normal owner-activation slot.
//!The caller retains the existing outer control/movement/RNG transaction.
use super::super::MatchControls;
use w2_sim::{
    random::GameRandomStream,
    worm_movement::{MovementMatchServices, MovementSessionError},
};

///Presentation may consume the ordinal after commit, without a private table
///or a second draw. This is not an audio cue or an authoritative menu command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnActivationNotice {
    pub owner: [u32; 2],
    pub text_draw: u8,
}

pub(in crate::hotseat_match) fn actor_413(
    controls: &mut MatchControls,
    services: &mut MovementMatchServices<'_, 48>,
    slot: usize,
    focus_marker: &mut [u32; 5],
    active_elapsed_ms: u32,
    mut caption: impl FnMut(&MatchControls, TurnActivationNotice) -> Result<(), MovementSessionError>,
) -> Result<TurnActivationNotice, MovementSessionError> {
    let body = services.actor(slot)?.words().body.contact.landing;
    //A turn that ended by a hit or knock-back (or a tool Skip) never reached
    //the owner's416, which restores the label its own input hid. Only the
    //worm activated here may keep its label hidden.
    for (other, draw) in controls.actor_draw.iter_mut().enumerate() {
        if other != slot && draw.target_label_308 == 0 {
            draw.retire();
        }
    }
    controls.actor_draw[slot].activate();
    *focus_marker = w2_sim::animal_weapons::animal_phase_marker(body.position);
    let cells = &mut controls.animal_actor[slot];
    cells.uses_258 = 0;
    cells.limit_25c = 0;
    cells.input_260 = 1;
    services.set_match_controlled(slot, true)?;
    //The same missing416 leaves the controls-ended word140 that a414 (a
    //multi-action weapon or rope between uses) set. 416 and415 alone clear
    //it, so the worm's next turn refused every weapon change and kept the
    //activation default, the Bazooka (#59). The original always delivers
    //416 before this worm's next413, so the word is zero here.
    services.set_match_tool_word_140(slot, 0)?;
    super::selection::retain_active_worm(
        &mut controls.inventory_active_worms,
        body.entry.word_134,
        body.entry.word_138,
    )?;
    let text_draw = services.with_random(|random| {
        Ok::<_, MovementSessionError>(random.next_u32(GameRandomStream::State1138) as u8)
    })?;
    let notice = TurnActivationNotice {
        owner: [body.entry.word_134, body.entry.word_138],
        text_draw,
    };
    //41ba06 queues the activation text, then41ba17 status, before14c/stamp.
    caption(controls, notice)?;
    //41ba1f zeroes15c between the status and14c, so a new turn waits its
    //own25 standing visits before41d80b takes the weapon back out.
    controls.actor_draw[slot].idle_15c = 0;
    //The existing14c pickup producer belongs after the text draw in413.
    services.set_match_pickup_gate(slot, 1)?;
    controls.inventory_started_at[slot] = Some(active_elapsed_ms);
    Ok(notice)
}
