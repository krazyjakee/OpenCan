//! Root3eb pointer admissions, before412000 visits any child task.
//!
//! These preserve the common sort's input count/order while the existing HUD
//! owner paints its supported UI separately. They do not claim native pixels.
//! Bitmap clipping, font choice and alpha do not guard40f150 registration.

use crate::desktop::match_ui::ClockState;
use w2_sim::hotseat_match::MAX_TEAMS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::runtime::presentation) enum Marker {
    ClockBackground,
    TurnClock,
    RoundClock,
    Caption,
    TeamName { row: usize, team: u32 },
    TeamHealth { row: usize, team: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Admission {
    pub order: u32,
    pub marker: Marker,
}

///439c80 first calls43a500, then428650 calls428340 before428220's TV.
///ClockState.owner is the actual retained48c/490 attribution observation;
///9d1f is the checked configuration.hide_time flag. No input/phase guess.
///Caption12c must come from the native42d ring/428410 owner, not the audio
///description CaptionLog, the turn banner, or an assumed inactive default.
pub(super) fn before_replay(
    clock: ClockState,
    hide_time: bool,
    caption_phase_12c: Option<u32>,
) -> Result<Vec<Admission>, String> {
    let caption_phase = caption_phase_12c
        .ok_or("The common root prefix requires the retained native caption phase12c.")?;
    let mut result = Vec::new();
    if clock.owner.is_some_and(|[team, _]| team != 0) {
        result.push(Admission {
            order: 1,
            marker: Marker::ClockBackground,
        });
        result.push(Admission {
            order: 0,
            marker: Marker::TurnClock,
        });
        //43a677..43a69a branches on9d1f only. Turn-clock bitmap is still
        //submitted in its zero branch; a zero round timer does not hide it.
        if hide_time {
            result.push(Admission {
                order: 0,
                marker: Marker::RoundClock,
            });
        }
    }
    //428353..428361 tests12c, not134 (the caption's display fraction).
    if caption_phase != 0 {
        result.push(Admission {
            order: 0,
            marker: Marker::Caption,
        });
    }
    Ok(result)
}

///428650 calls427e70 after the six TV submissions, before child traversal.
///The caller supplies the actual retained rootc0/cc/... row identities in
///root108 order. A zero row admits neither pointer but still consumes its
///ordinal/key step. Roster health and bar fractions are never row-presence
///predicates. Configuration team order is not an inferred display-row owner.
pub(super) fn after_replay(team_rows: &[u32]) -> Result<Vec<Admission>, String> {
    if team_rows.len() > MAX_TEAMS || team_rows.iter().any(|&team| team > MAX_TEAMS as u32) {
        return Err(
            "The common root health rows exceed the checked physical team domain.".to_owned(),
        );
    }
    let mut result = Vec::new();
    for (row, &team) in team_rows.iter().enumerate() {
        if team == 0 {
            continue;
        }
        let order = 13_u32.wrapping_sub((row as u32).wrapping_mul(2));
        result.push(Admission {
            order,
            marker: Marker::TeamName { row, team },
        });
        result.push(Admission {
            order,
            marker: Marker::TeamHealth { row, team },
        });
    }
    Ok(result)
}
