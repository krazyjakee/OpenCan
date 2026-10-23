//! Convert real committed state to display values; no cached UI health/clock.
use super::{HudFrame, HudTeamRow, WindDirection};
use crate::hotseat_match::MatchCore;

pub(crate) fn observe_normal<const N: usize>(
    core: &MatchCore,
    round_ms: i32,
    sudden_death: bool,
    inks: [Option<[u8; 3]>; N],
    clock_state: super::ClockState,
) -> HudFrame {
    let roster = core.roster();
    let bars = core.displayed_team_health();
    //427e70 walks the retained root rows, not configuration order, so swaps
    //and an eliminated team's drop come from the same committed row words.
    let teams = core
        .team_row_placements()
        .into_iter()
        .filter_map(|(raw_team, placement)| {
            let index = core
                .configuration
                .teams
                .iter()
                .position(|team| u32::from(team.raw_team) == raw_team)?;
            let team = &core.configuration.teams[index];
            Some(HudTeamRow {
                id: team.app_id,
                name: String::from_utf8_lossy(&team.name).into_owned(),
                raw_name: team.name.to_vec(),
                text_selector: team.raw_team + 8,
                health: roster.team_health(team.raw_team),
                displayed_fraction: bars[index],
                ink: inks.get(index).copied().flatten(),
                placement,
            })
        })
        .collect();
    //The runtime supplies its clearable accepted attribution observation;
    //rotation/current-phase values do not recreate48c/490 after settlement.
    let clock_team = clock_state.owner.map(|owner| owner[0] as u8);
    let clock = clock_state.milliseconds();
    //Visible original announcements now borrow Root42d/428410 and TEAM A8
    //at their actual draw admissions. Modern runtime status remains separate.
    HudFrame {
        teams,
        //43a500 always submits the supported turn-clock row. The recovered
        //9d1f byte (frontend label HideTime) gates the EXTRA round-clock row,
        //not all timer presentation; its zero branch still draws turn time.
        clock,
        clock_team,
        clock_state,
        round_ms: clock.and(core.configuration.hide_time.then_some(round_ms)),
        wind: match core.movement().environment().force_x.cmp(&0) {
            std::cmp::Ordering::Less => WindDirection::Left,
            std::cmp::Ordering::Equal => WindDirection::Calm,
            std::cmp::Ordering::Greater => WindDirection::Right,
        },
        sudden_death,
    }
}
