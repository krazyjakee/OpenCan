//! Shared actor word accessors, pose entry, and action retirement helpers
//! borrowed by the mobility, ninja-rope, strike, animal, and placed adapters.

use super::{MatchControls, PreparedMatchResources, request_journal};
use crate::StringErr;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::launch_record::{LaunchRecordInput, launch_record_words};
use w2_sim::motion_step::MotionVelocity;
use w2_sim::ninja_rope::{AttachedFireWords, HangInputs};
use w2_sim::provider_phase::ProviderPhaseEntry;
use w2_sim::worm_movement::{MovementMatchServices, MovementRequest};

pub(super) fn actor_mode(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<u32, String> {
    Ok(services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c)
}

pub(super) fn actor_velocity(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<MotionVelocity, String> {
    let body = services.actor(slot).string_err()?.words().body;
    Ok(MotionVelocity::new(
        body.contact.landing.velocity_x,
        body.contact.landing.entry.velocity_y,
    ))
}

pub(super) fn actor_position(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<GroundPosition, String> {
    Ok(services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .position)
}

pub(super) fn actor_hang_inputs(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<HangInputs, String> {
    let actor = services.actor(slot).string_err()?;
    let common = actor.common();
    Ok(HangInputs([
        common.word_1c4,
        common.word_1c8,
        actor.words().control.word_1cc,
        common.word_1d0,
    ]))
}

pub(super) fn attached_class1_packet(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    controls: &MatchControls,
    slot: usize,
    position: GroundPosition,
    direction: MotionVelocity,
    words: AttachedFireWords,
) -> Result<[u32; 11], String> {
    let entry = services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    let shooting = controls.shooting[slot];
    Ok(launch_record_words(LaunchRecordInput {
        position,
        velocity: direction,
        descriptor_class: words.discriminators[0],
        descriptor_kind: words.discriminators[1],
        descriptor_subtype: words.discriminators[2],
        actor_21c: words.charge_21c,
        identity: [entry.word_134, entry.word_138],
        auxiliary: controls.targets[slot]
            .map(|target| target.packet_words())
            .unwrap_or([0; 2]),
        selector_294: i32::from(shooting.high_bounce),
        selector_290: i32::from(shooting.fuse),
    }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn enter_actor_pose(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    controls: &MatchControls,
    journal: &mut request_journal::MatchRequestJournal,
    slot: usize,
    mode: u32,
    clear: bool,
    poses: &[ProviderPhaseEntry],
) -> Result<(), String> {
    journal.flush(services).string_err()?;
    // An ordinary 0x65 entry also runs 41fd10's table row.
    let idle = if mode == 0x65 && !clear && poses.is_empty() {
        let actor = services.actor(slot).string_err()?;
        Some(super::idle_pose::entry(actor, &controls.surrendered, resources).string_err()?)
    } else {
        None
    };
    let (clear, poses) = match &idle {
        Some((clear, poses)) => (*clear, poses.as_slice()),
        None => (clear, poses),
    };
    services
        .enter_match_pose(slot, mode, clear, poses)
        .string_err()?;
    journal.flush(services).string_err()
}

pub(super) fn finish_actor_action(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    controls: &mut MatchControls,
    journal: &mut request_journal::MatchRequestJournal,
    slot: usize,
    clear_herd: bool,
) -> Result<(), String> {
    let old = controls.animal_actor[slot].selected_168;
    if old == 0 && !controls.ammo_pending[slot] {
        return Ok(());
    }
    journal.flush(services).string_err()?;
    let entry = services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    // 419480 snapshots identity + old 168 before clearing the retained action.
    if clear_herd {
        services.set_match_herd_total(slot, 0).string_err()?;
        controls.animal_actor[slot].uses_258 = 0;
        controls.animal_actor[slot].limit_25c = 0;
    }
    controls.animal_actor[slot].selected_168 = 0;
    controls.finish_ammunition(slot);
    controls.shooting[slot].interrupt();
    journal
        .retain_detached(
            slot,
            MovementRequest {
                tag: 0x425,
                words: [entry.word_134, entry.word_138, old],
            },
        )
        .string_err()
}
