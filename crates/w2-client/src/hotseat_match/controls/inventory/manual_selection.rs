//! Manual worm selection over the existing turn, roster and actor owners.
//! The controller owns one4b4 lock. TeamA8 is retained by the same TurnState.
use super::super::{MatchAction, MatchControls, physical_slot};
use w2_sim::{
    hotseat_match::{TurnPhase, TurnState},
    worm_movement::{MovementMatchServices, MovementSessionError, PreparedControl},
};

///439c80/41e tests the full415ed0 word and the actual controller4b4 latch.
///The retained environment mode can change from2 to0 at sudden death.
pub(super) const fn available(mode: u8, locked: bool, roster_guard: u32) -> bool {
    mode == 2 && !locked && roster_guard == 0
}

///407e40/41e increments the current physical worm, wraps through1..count,
///tests signed415a50 health>0, and visits at mostcount entries. The sole living
///current worm is a valid unchanged result; it must not cause416/413 or a draw.
pub(in crate::hotseat_match) fn next_worm(
    current: u8,
    count: u8,
    mut health: impl FnMut(u8) -> i32,
) -> Result<Option<u8>, MovementSessionError> {
    if !(1..=8).contains(&count) || !(1..=count).contains(&current) {
        return Err(MovementSessionError::Bounds(
            "manual selection physical worm",
        ));
    }
    let mut next = current;
    for _ in 0..count {
        next = if next == count { 1 } else { next + 1 };
        if health(next) > 0 {
            return Ok(Some(next));
        }
    }
    Ok(None)
}

///41a9a0's actual422 producers, before action-specific mode admission.
///401/402 use260;40e..411 use raw13c. Other commands do not invent a lock.
fn input_locks(action: MatchAction, input_260: u32, controlled_13c: u32) -> bool {
    match action {
        MatchAction::Movement(tag) => {
            matches!(tag, 0x3ff | 0x400 | 0x403..=0x408)
                || (matches!(tag, 0x401 | 0x402) && input_260 != 0)
                || (matches!(tag, 0x40e..=0x411) && controlled_13c != 0)
        }
        MatchAction::CpuTarget(_) => controlled_13c != 0,
        MatchAction::Aim { up, down } => (up || down) && input_260 != 0,
        //Modern pointer aim leaves the next-worm choice open.
        MatchAction::PointerAim { .. } => false,
        MatchAction::BeginCharge | MatchAction::ReleaseFire => true,
        MatchAction::CycleFuse
        | MatchAction::SetFuse(_)
        | MatchAction::SetQuantity(_)
        | MatchAction::SetBounce(_) => controlled_13c != 0,
        _ => false,
    }
}

impl MatchControls {
    pub(in crate::hotseat_match) fn manual_worm_candidate<const N: usize>(
        &self,
        turn: &TurnState,
        services: &MovementMatchServices<'_, 48>,
        counts: [u8; N],
        mode: u8,
    ) -> Result<Option<usize>, MovementSessionError> {
        self.manual_worm_candidate_from_actors(turn, services.actors(), counts, mode)
    }

    pub(in crate::hotseat_match) fn manual_worm_candidate_from_actors<const N: usize>(
        &self,
        turn: &TurnState,
        actors: &[Option<PreparedControl>; 48],
        counts: [u8; N],
        mode: u8,
    ) -> Result<Option<usize>, MovementSessionError> {
        let Some(owner) = turn.active else {
            return Ok(None);
        };
        if turn.phase != TurnPhase::Active
            || !(1..=N.min(6) as u8).contains(&owner.0)
            || !(1..=8).contains(&owner.1)
        {
            return Ok(None);
        }
        let slot = physical_slot(owner);
        let Some(actor) = actors[slot].as_ref() else {
            return Ok(None);
        };
        if actor.health().is_none_or(|health| health.current <= 0)
            || !available(mode, self.manual_selection_locked, actor.tools().roster_f00)
        {
            return Ok(None);
        }
        let team = usize::from(owner.0 - 1);
        let next = next_worm(owner.1, counts[team], |worm| {
            actors[team * 8 + usize::from(worm - 1)]
                .as_ref()
                .and_then(PreparedControl::health)
                .map_or(0, |health| health.current)
        })?;
        Ok(next.map(|worm| team * 8 + usize::from(worm - 1)))
    }

    ///The root invokes this before family-specific early dispatch too. The
    ///same committed422 latch covers ordinary movement, tools and weapons.
    pub(in crate::hotseat_match) fn record_manual_selection_input(
        &mut self,
        turn: &TurnState,
        slot: usize,
        actor: &PreparedControl,
        action: MatchAction,
    ) -> bool {
        if slot < 48
            && turn.phase == TurnPhase::Active
            && turn.active.map(physical_slot) == Some(slot)
            && actor.health().is_some_and(|health| health.current > 0)
            && input_locks(
                action,
                self.animal_actor[slot].input_260,
                actor.words().control.word_13c,
            )
        {
            self.manual_selection_locked = true;
            return true;
        }
        false
    }
}
