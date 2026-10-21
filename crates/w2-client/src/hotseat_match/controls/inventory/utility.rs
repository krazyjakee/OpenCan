//!Borrowed original415df0/4159d0 team-state operations. The retained words
//!belong to MatchControls; this module owns no roster, inventory, RNG or tick.
use w2_sim::{hotseat_match::Roster, worm_movement::MovementSessionError};

fn team_index(team: u32, registered: usize) -> Result<usize, MovementSessionError> {
    team.checked_sub(1)
        .filter(|index| (*index as usize) < registered.min(6))
        .map(|index| index as usize)
        .ok_or(MovementSessionError::Bounds("utility team identity"))
}

///Actual40a team's415df0 stores1 in its same full-word flag. It never damages
///a worm, spends stock or draws random numbers. Repeated delivery is idempotent.
pub(in crate::hotseat_match) fn surrender(
    flags: &mut [u32],
    team: u32,
) -> Result<(), MovementSessionError> {
    flags[team_index(team, flags.len())?] = 1;
    Ok(())
}

///4159d0 tests all bits of the team flag before summing the supplied current
///health words. Its ADD has full32-bit wrapping, not byte/16-bit narrowing.
pub(in crate::hotseat_match) fn team_health(
    flags: &[u32],
    team: u32,
    health: impl IntoIterator<Item = i32>,
) -> Result<i32, MovementSessionError> {
    if flags[team_index(team, flags.len())?] != 0 {
        return Ok(0);
    }
    Ok(health.into_iter().fold(0_i32, i32::wrapping_add))
}

///Only the controller's4159d0 query is projected. Do not clone/zero a
///roster or replace environmental damage, body health, statistics or UI health.
pub(in crate::hotseat_match) fn controller_team_health<const N: usize>(
    roster: &Roster,
    flags: &[u32; N],
) -> [i32; N] {
    core::array::from_fn(|index| {
        let team = (index + 1) as u32;
        team_health(
            flags,
            team,
            roster
                .worms()
                .iter()
                .flatten()
                .filter(|worm| u32::from(worm.team) == team && !worm.removed)
                .map(|worm| worm.health),
        )
        .expect("checked registered controller team")
    })
}
