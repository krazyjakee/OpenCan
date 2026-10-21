//!Team407e40 A8/AC and the same controller433/434 owner. Every mutation is
//!staged in TurnState and the existing request journal; no wall clock or RNG.
use super::request_journal::MatchRequestJournal;
use w2_sim::hotseat_match::{MATCH_WORMS, MAX_TEAMS, TurnState};
use w2_sim::worm_movement::{MovementRequest, MovementSessionError};

/// Read the real active team's A8 hold. This observation does not own a
/// countdown and does not infer a handoff from an unrelated controller block.
impl super::MatchCore {
    pub(crate) fn pre_action_pause_ms(&self) -> Option<i32> {
        if self.turn.phase != w2_sim::hotseat_match::TurnPhase::Active
            || !self.turn.controller_blocked
        {
            return None;
        }
        let (team, _) = self.turn.active?;
        self.turn
            .selection_pause_ms
            .get(usize::from(team.checked_sub(1)?))
            .copied()
            .filter(|&remaining| remaining > 0)
    }
}

fn controller_event(
    turn: &mut TurnState,
    journal: &mut MatchRequestJournal,
    slot: usize,
    tag: u32,
) -> Result<(), MovementSessionError> {
    journal.retain_detached(slot, MovementRequest { tag, words: [0; 3] })?;
    turn.controller_event(tag);
    Ok(())
}

///Actual matching team416/41e/422 prelude, before forwarding to its actor.
///ZeroA8 emits nothing even if an unrelated433 has retained controller4b0.
pub(super) fn clear_team(
    turn: &mut TurnState,
    journal: &mut MatchRequestJournal,
    slot: usize,
) -> Result<(), MovementSessionError> {
    if slot >= MATCH_WORMS {
        return Err(MovementSessionError::Bounds(
            "selection pause physical owner",
        ));
    }
    if turn.clear_selection_pause((slot / 8 + 1) as u8) {
        controller_event(turn, journal, slot, 0x434)?;
    }
    Ok(())
}

///Only the actual TEAM413 caller owns this arm. Manual407500 sends actor413
///and must never call it, increment94, revisit delay/wind or reset a turn.
pub(super) fn arm_team(
    turn: &mut TurnState,
    journal: &mut MatchRequestJournal,
    slot: usize,
    seconds: u8,
) -> Result<(), MovementSessionError> {
    if slot >= MATCH_WORMS {
        return Err(MovementSessionError::Bounds(
            "selection pause physical owner",
        ));
    }
    if seconds != 0 {
        controller_event(turn, journal, slot, 0x433)?;
        turn.arm_selection_pause((slot / 8 + 1) as u8, seconds);
    }
    Ok(())
}

///The genuine41a9a0 input producer, before family/mode early returns. The
///controller sets4b4; matching team422 then clears its A8 before434.
pub(super) fn input_422(
    turn: &mut TurnState,
    journal: &mut MatchRequestJournal,
    slot: usize,
) -> Result<(), MovementSessionError> {
    journal.retain_detached(
        slot,
        MovementRequest {
            tag: 0x422,
            words: [(slot / 8 + 1) as u32, (slot % 8 + 1) as u32, 0],
        },
    )?;
    clear_team(turn, journal, slot)
}

///Raw original cue guards. They affect only cue3c delivery, never the timer or
///expiry434. Negative kind/audio bytes retain their signed source domain.
#[derive(Clone, Copy)]
pub(super) struct CueAdmission {
    ///None retains unavailable provenance; proved311c==0 bypasses this query.
    pub local_kind_9d44: Option<i8>,
    pub local_only_311c: u32,
    pub audio_gate_9d86: i8,
}
impl CueAdmission {
    ///Only the ordinary offline normal factory context. Its GAME10c=0 loader
    ///constructs4162d0/vtable46b4d8; virtual8=416330 returns literal0, hence
    ///shared311c=0. Frontend GAMEc9e=+1 is normalized to shared9d86=0 before
    ///4403e0 copies the record.311c bypasses unknown9d44 without inventing it.
    ///This is not a default for negative GAME, network or restore contexts.
    pub(super) const fn ordinary_offline() -> Self {
        Self {
            local_kind_9d44: None,
            local_only_311c: 0,
            audio_gate_9d86: 0,
        }
    }

    fn permits(self, team_kind: i32) -> bool {
        (self.local_only_311c == 0
            || self
                .local_kind_9d44
                .is_some_and(|kind| i32::from(kind) == team_kind))
            && self.audio_gate_9d86 >= 0
    }
}

///Actual registered teams each receive one3ea per accepted normal work visit,
///after their children and before controller43aa40. Journal attribution borrows
///the same retained team88 physical worm; no actor or registry entry is created.
pub(super) fn visit_teams(
    turn: &mut TurnState,
    journal: &mut MatchRequestJournal,
    cue_admission: Option<CueAdmission>,
    registered_teams: usize,
) -> Result<(), MovementSessionError> {
    if !(2..=MAX_TEAMS).contains(&registered_teams) {
        return Err(MovementSessionError::Bounds(
            "selection pause registered team count",
        ));
    }
    for team in 1..=registered_teams as u8 {
        if turn.selection_pause_ms[usize::from(team - 1)] == 0 {
            continue;
        }
        let worm = turn.previous_worms()[usize::from(team - 1)];
        if !(1..=8).contains(&worm) {
            return Err(MovementSessionError::Bounds(
                "selection pause retained team88",
            ));
        }
        let slot = usize::from(team - 1) * 8 + usize::from(worm - 1);
        let (expired, pitch) =
            turn.visit_selection_pause(team)
                .ok_or(MovementSessionError::Bounds(
                    "selection pause registered team",
                ))?;
        //Normal Start admits only ST1 human kind0. It does not invent an AI arm.
        if let Some(pitch) = pitch.filter(|_| cue_admission.is_some_and(|gate| gate.permits(0))) {
            journal.retain_fire_effect(
                slot,
                u32::from(team),
                [0x3c, 8, pitch as u32, 0x10000, 0],
            )?;
        }
        if expired {
            controller_event(turn, journal, slot, 0x434)?;
        }
    }
    Ok(())
}
