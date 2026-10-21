//!Immutable observations at the accepted round boundary. The match remains
//!stock and outcome owner; these rows neither merge stock nor infer a winner.
use super::{MatchDraft, RoundSeriesError, TeamId, TeamRoundHealth};

///41ea92 retains the low byte of each of4161a0's49 physical stock DWORDs.
///This snapshot is a completed-round baseline, never a second live inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamRoundInventory {
    pub team: TeamId,
    pub bytes: [u8; 49],
}

pub(super) fn freeze_inventories(
    draft: &MatchDraft,
    rows: Option<&[TeamRoundInventory]>,
) -> Result<Option<Vec<TeamRoundInventory>>, RoundSeriesError> {
    let Some(rows) = rows else {
        return Ok(None);
    };
    if rows.len() != draft.teams.len()
        || rows
            .iter()
            .enumerate()
            .any(|(index, row)| rows[..index].iter().any(|prior| prior.team == row.team))
    {
        return Err(RoundSeriesError::InventoryRosterMismatch);
    }
    draft
        .teams
        .iter()
        .map(|selection| {
            rows.iter()
                .find(|row| row.team == selection.team)
                .cloned()
                .ok_or(RoundSeriesError::InventoryRosterMismatch)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

///Actual4159d0 can return zero for a surrendered team whose real health is
///positive. Only the existing outcome consistency check uses this observation.
///It cannot replace actual health, damage/statistics or the retained roster.
pub(super) fn freeze_outcome_health(
    draft: &MatchDraft,
    health: Option<&[TeamRoundHealth]>,
    rows: Option<&[TeamRoundHealth]>,
) -> Result<Option<Vec<TeamRoundHealth>>, RoundSeriesError> {
    let Some(rows) = rows else {
        return Ok(None);
    };
    let health = health.ok_or(RoundSeriesError::OutcomeHealthRosterMismatch)?;
    if rows.len() != draft.teams.len()
        || rows
            .iter()
            .enumerate()
            .any(|(index, row)| rows[..index].iter().any(|prior| prior.team == row.team))
    {
        return Err(RoundSeriesError::OutcomeHealthRosterMismatch);
    }
    draft
        .teams
        .iter()
        .map(|selection| {
            let row = rows
                .iter()
                .find(|row| row.team == selection.team)
                .ok_or(RoundSeriesError::OutcomeHealthRosterMismatch)?;
            let actual = health
                .iter()
                .find(|actual| actual.team == row.team)
                .ok_or(RoundSeriesError::OutcomeHealthRosterMismatch)?;
            if row.remaining != 0 && row.remaining != actual.remaining {
                return Err(RoundSeriesError::SeriesOutcomeMismatch);
            }
            Ok(*row)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

///Map accepted app IDs to the host's actual selected GAME slots. Inputs stay
///immutable; the caller performs its existing single replenishment merge.
pub fn physical_inventory_baseline(
    existing: &[[u8; 49]; 6],
    selected: &[(TeamId, usize)],
    completed: &[TeamRoundInventory],
) -> Result<[[u8; 49]; 6], String> {
    if selected.len() != completed.len()
        || selected.len() > 6
        || selected.iter().enumerate().any(|(index, (id, slot))| {
            *slot >= 6
                || selected[..index]
                    .iter()
                    .any(|(prior, prior_slot)| prior == id || prior_slot == slot)
        })
        || completed.iter().enumerate().any(|(index, row)| {
            !selected.iter().any(|(id, _)| *id == row.team)
                || completed[..index]
                    .iter()
                    .any(|prior| prior.team == row.team)
        })
    {
        return Err(
            "The completed inventory does not match the retained physical team slots.".into(),
        );
    }
    let mut output = *existing;
    for (id, slot) in selected {
        output[*slot] = completed
            .iter()
            .find(|row| row.team == *id)
            .ok_or("The completed inventory is missing a selected team.")?
            .bytes;
    }
    Ok(output)
}

#[cfg(test)]
mod tests;
