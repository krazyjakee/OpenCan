//! Serialized427510 selection,41d request and81 principal in the real owner.

use super::PreparedMatchResources;
use w2_sim::hotseat_match::Grave;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::{GameRandomStream, GameRandomStreams};
use w2_sim::worm_movement::{MovementSessionError, PreparedControl};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DeathAnimation {
    pub slot: usize,
    pub cues: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DeathState {
    pub requested: Option<usize>,
    pub animation: Option<DeathAnimation>,
    /// A removed physical worm slot is never reused in this match.
    pub graves: [Option<Grave>; MATCH_WORMS],
    /// Original worm20c: four-control-visit drowning bubble/RNG accumulator.
    pub water_bubbles: [u32; MATCH_WORMS],
}

impl DeathState {
    pub fn new() -> Self {
        Self {
            requested: None,
            animation: None,
            graves: [None; MATCH_WORMS],
            water_bubbles: [0; MATCH_WORMS],
        }
    }
}

/// Signed X minimum, preserving physical team/worm order for ties. HP ownership
/// stays in PreparedControl, and removing an actor leaves its physical hole.
pub(super) fn select(actors: &[Option<PreparedControl>; MATCH_WORMS]) -> Option<usize> {
    actors
        .iter()
        .enumerate()
        .filter_map(|(slot, actor)| {
            let actor = actor.as_ref()?;
            (actor.health()?.current == 0
                && actor.words().body.contact.landing.entry.word_8c != 0x84)
                .then_some((slot, actor.words().body.contact.landing.position.x))
        })
        .min_by_key(|(slot, x)| (*x, *slot))
        .map(|(slot, _)| slot)
}

/// Called at the existing entity stage, after registry physics. A requested
/// death enters81 only after this visit's old provider step. Its new provider
/// first advances on the following visit, preserving the original delay.
pub(super) fn control(
    slot: usize,
    actor: &mut PreparedControl,
    random: &mut GameRandomStreams,
    resources: &PreparedMatchResources,
    requested: &mut Option<usize>,
    animation: &mut Option<DeathAnimation>,
) -> Result<(bool, bool), MovementSessionError> {
    let mode = actor.words().body.contact.landing.entry.word_8c;
    let map = |error| MovementSessionError::Actor { slot, error };
    if *requested == Some(slot) && mode == 0x65 {
        let pose = resources
            .pose(0xe, 0)
            .map_err(|_| MovementSessionError::Bounds("ordinary death sprite"))?;
        actor.enter_match_pose(0x81, true, &[pose]).map_err(map)?;
        let cue = if random.next_u32(GameRandomStream::State1138) & 0x10000 == 0 {
            0x21
        } else {
            6
        };
        actor.emit_match_queued_cue(cue, 3, true).map_err(map)?;
        *requested = None;
        *animation = Some(DeathAnimation { slot, cues: 0 });
        return Ok((true, false));
    }
    if mode != 0x81 {
        return Ok((false, false));
    }
    let current = animation
        .as_mut()
        .filter(|current| current.slot == slot)
        .ok_or(MovementSessionError::Bounds(
            "ordinary death animation owner",
        ))?;
    let provider = actor.words().provider.current;
    if provider.resource_8 != 0xe {
        return Err(MovementSessionError::Bounds("ordinary death provider"));
    }
    for (index, threshold) in [0x1514, 0x4b4a, 0x6c6b, 0xbab9, 0xe7e6]
        .into_iter()
        .enumerate()
    {
        if provider.phase_c as i32 > threshold && current.cues == index {
            actor
                .emit_match_queued_cue(6 + index as u32, 3, false)
                .map_err(map)?;
            current.cues += 1;
        }
    }
    Ok((true, (provider.phase_c & 0xffff0000) as i32 > 0xffff))
}
