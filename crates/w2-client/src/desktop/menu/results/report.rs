//! Full report: the round's team and worm statistics, awards, round history
//! and supplies as a page over Results. It reads the same frozen App report
//! the original Results pages do (`match_ui::results::report`); nothing here
//! changes match or series data.

use super::*;
use crate::desktop::menu::workshop::controls::{self, Scroll};
use crate::round_series::stockpiling::{self, RoundSupplies};
use w2_app::TeamId;
use w2_app::round_series::results::{RoundReport, Statistics, StatisticsRanking, format_time};

const TABS: [&str; 5] = ["Teams", "Worms", "Awards", "Rounds", "Supplies"];
const TEAMS: usize = 0;
const WORMS: usize = 1;
const AWARDS: usize = 2;
const ROUNDS: usize = 3;
const SUPPLIES: usize = 4;

/// The statistic columns in the original report's four pages.
const GROUPS: [(&str, &[(usize, &str)]); 4] = [
    (
        "Combat",
        &[
            (2, "Health"),
            (4, "Kills"),
            (5, "Damage"),
            (6, "Own kills"),
            (7, "Own damage"),
        ],
    ),
    (
        "Shots",
        &[
            (9, "Shots"),
            (10, "Missed"),
            (8, "Rope contacts"),
            (11, "Pickups"),
        ],
    ),
    (
        "Best",
        &[
            (15, "Best kills"),
            (16, "Best damage"),
            (14, "Time"),
            (12, "Tool actions"),
            (13, "Tool uses"),
        ],
    ),
    (
        "Scores",
        &[
            (17, "Performance"),
            (18, "Best shot"),
            (20, "Damage score"),
            (24, "Damage / shot"),
            (27, "Entertainment"),
        ],
    ),
];

/// Statistic columns that hold seconds.
const TIME_COLUMNS: [usize; 2] = [14, 26];

/// Award categories: column, the value a leader must beat, title.
const WORM_AWARDS: [(usize, i32, &str); 7] = [
    (17, 1, "Performance"),
    (5, 300, "Damage"),
    (15, 1, "Best shot"),
    (19, 150, "Missed shots and tool uses"),
    (21, 5, "Pickups"),
    (22, 30, "Tool actions"),
    (26, 0, "Time"),
];
const TEAM_AWARDS: [(usize, i32, &str); 2] = [(22, 50, "Tool actions"), (21, 6, "Pickups")];

/// What the Full report keeps between frames.
#[derive(Default)]
pub(super) struct FullReport {
    /// The report shown, while it is open.
    owner: Option<ResultsOwner>,
    opened: f64,
    tab: usize,
    /// The whole game's totals instead of the last round's.
    whole: bool,
    group: usize,
    by_health: bool,
    scroll: Scroll,
}

impl FullReport {
    pub fn open(&mut self, owner: ResultsOwner, now: f64) {
        *self = Self {
            owner: Some(owner),
            opened: now,
            ..Self::default()
        };
    }

    pub fn close(&mut self) {
        self.owner = None;
    }

    pub fn showing(&self, owner: ResultsOwner) -> bool {
        self.owner == Some(owner)
    }
}

struct Column {
    title: &'static str,
    /// Fixed width in rem; `None` takes the rest of the row.
    width: Option<f32>,
    right: bool,
}

impl Column {
    fn flex(title: &'static str) -> Self {
        Self {
            title,
            width: None,
            right: false,
        }
    }

    fn fixed(title: &'static str, width: f32, right: bool) -> Self {
        Self {
            title,
            width: Some(width),
            right,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Line {
    /// A caption across the table (a team's supplies).
    Group(String),
    Row {
        /// The team's colour index.
        team: Option<usize>,
        cells: Vec<String>,
    },
}

struct Table {
    columns: Vec<Column>,
    lines: Vec<Line>,
    /// Shown instead of rows when there are none.
    empty: &'static str,
    /// A line above the table.
    note: Option<String>,
}

fn value(value: Option<i32>, time: bool) -> String {
    match value {
        Some(value) if time => format_time(value).trim().to_owned(),
        Some(value) => value.to_string(),
        None => "—".to_owned(),
    }
}

fn team_index(teams: &[HudTeam], id: TeamId) -> Option<usize> {
    teams.iter().position(|team| team.id == id)
}

fn team_name(teams: &[HudTeam], id: TeamId) -> String {
    teams
        .iter()
        .find(|team| team.id == id)
        .map_or_else(|| format!("Team {}", id.0), |team| team.name.clone())
}

fn wins(series: Option<&RoundSeries>, team: TeamId) -> i32 {
    series
        .and_then(RoundSeries::progress)
        .and_then(|rows| rows.iter().find(|row| row.team == team))
        .map_or(0, |row| row.wins)
}

/// The report for this round, or the whole game's.
fn chosen_report(
    series: Option<&RoundSeries>,
    report: w2_app::ReportId,
    whole: bool,
) -> Option<RoundReport> {
    let series = series?;
    if whole {
        series.accumulated_report()
    } else {
        series
            .rounds()
            .last()
            .filter(|round| round.result().report == report)?
            .report()
            .cloned()
    }
}

/// Ranked teams or worms with one group of statistic columns.
fn statistics_table(
    report: Option<&RoundReport>,
    teams: &[HudTeam],
    series: Option<&RoundSeries>,
    worms: bool,
    group: usize,
    by_health: bool,
) -> Table {
    let (_, fields) = GROUPS[group.min(GROUPS.len() - 1)];
    let mut columns = vec![Column::flex(if worms { "Worm" } else { "Team" })];
    columns.extend(
        fields
            .iter()
            .map(|(_, title)| Column::fixed(title, 7.0, true)),
    );
    let ids: Vec<TeamId> = teams.iter().map(|team| team.id).collect();
    let cells = |name: String, values: &Statistics| {
        std::iter::once(name)
            .chain(
                fields
                    .iter()
                    .map(|(column, _)| value(values.0[*column], TIME_COLUMNS.contains(column))),
            )
            .collect::<Vec<_>>()
    };
    let rows: Option<Vec<Line>> = report.and_then(|report| {
        if worms {
            let ranking = if by_health {
                StatisticsRanking::Health
            } else {
                StatisticsRanking::KillsThenDamage
            };
            report.ranked_worms(&ids, ranking).map(|rows| {
                rows.into_iter()
                    .map(|row| Line::Row {
                        team: team_index(teams, row.team),
                        cells: cells(
                            format!("{}  ·  {}", row.name, team_name(teams, row.team)),
                            &row.values,
                        ),
                    })
                    .collect()
            })
        } else {
            let ranked: Vec<_> = ids.iter().map(|&id| (id, wins(series, id))).collect();
            report.ranked_teams(&ranked).map(|rows| {
                rows.into_iter()
                    .map(|(team, values)| Line::Row {
                        team: team_index(teams, team),
                        cells: cells(team_name(teams, team), &values),
                    })
                    .collect()
            })
        }
    });
    let note = report.map(|report| {
        let order = if !worms {
            "Ranked by round wins, kills, then damage"
        } else if by_health {
            "Ranked by remaining health"
        } else {
            "Ranked by kills, then damage"
        };
        match report.elapsed_seconds {
            Some(seconds) => format!("{order} · Time {}", format_time(seconds).trim()),
            None => order.to_owned(),
        }
    });
    Table {
        columns,
        lines: rows.unwrap_or_default(),
        empty: "Statistics were not recorded for this battle.",
        note,
    }
}

/// The unique leaders of each award category.
fn awards_table(report: Option<&RoundReport>, teams: &[HudTeam]) -> Table {
    let ids: Vec<TeamId> = teams.iter().map(|team| team.id).collect();
    let mut lines = Vec::new();
    if let Some(report) = report {
        for (team_award, categories) in [(false, &WORM_AWARDS[..]), (true, &TEAM_AWARDS[..])] {
            for &(column, threshold, title) in categories {
                let Some(award) = report
                    .award(column, team_award, &ids)
                    .filter(|award| award.unique && award.value > threshold)
                else {
                    continue;
                };
                let worm = award.worm.and_then(|worm| {
                    report
                        .worms
                        .iter()
                        .find(|row| row.team == award.team && row.worm == worm)
                });
                let winner = match worm {
                    Some(worm) => format!("{}  ·  {}", worm.name, team_name(teams, award.team)),
                    None => team_name(teams, award.team),
                };
                let title = if team_award {
                    format!("Team {}", title.to_lowercase())
                } else {
                    title.to_owned()
                };
                lines.push(Line::Row {
                    team: team_index(teams, award.team),
                    cells: vec![
                        title,
                        winner,
                        value(Some(award.value), TIME_COLUMNS.contains(&column)),
                    ],
                });
            }
        }
    }
    Table {
        columns: vec![
            Column::fixed("Award", 15.0, false),
            Column::flex("Winner"),
            Column::fixed("Value", 7.0, true),
        ],
        lines,
        empty: if report.is_some() {
            "No unique award winners this time."
        } else {
            "Statistics were not recorded for this battle."
        },
        note: None,
    }
}

/// Every completed round of the series.
fn rounds_table(series: Option<&RoundSeries>, teams: &[HudTeam], line: Option<String>) -> Table {
    let names: Vec<(TeamId, &str)> = teams
        .iter()
        .map(|team| (team.id, team.name.as_str()))
        .collect();
    let lines = series
        .map(|series| crate::round_series::history_lines(series, &names))
        .unwrap_or_default()
        .into_iter()
        .map(|round| Line::Row {
            team: None,
            cells: vec![
                round.round.to_string(),
                round.outcome,
                round.resolved_seed.to_string(),
            ],
        })
        .collect();
    Table {
        columns: vec![
            Column::fixed("Round", 5.0, false),
            Column::flex("Result"),
            Column::fixed("Seed", 9.0, true),
        ],
        lines,
        empty: "No completed rounds are recorded.",
        note: line,
    }
}

/// Each team's weapon stock: what is left, and what the next round starts with.
fn supplies_table(snapshot: &RoundSupplies, terminal_only: bool) -> Table {
    let mut lines = Vec::new();
    for team in &snapshot.teams {
        lines.push(Line::Group(team.name.clone()));
        for physical in 1..49 {
            if team.prepared[physical] == 0
                && team.terminal.is_none_or(|stock| stock[physical] == 0)
            {
                continue;
            }
            let label = w2_formats::game_weapon_dispatch::GameWeaponId::new(physical as u32)
                .ok()
                .and_then(|id| id.metadata().long_label)
                .unwrap_or("Weapon");
            let left = team.terminal.map_or_else(
                || "—".to_owned(),
                |stock| stockpiling::quantity_label(stock[physical]),
            );
            let mut cells = vec![label.to_owned(), left];
            if !terminal_only {
                cells.push(stockpiling::quantity_label(team.prepared[physical]));
            }
            lines.push(Line::Row { team: None, cells });
        }
    }
    let mut columns = vec![
        Column::flex("Weapon"),
        Column::fixed("Remaining", 8.0, true),
    ];
    if !terminal_only {
        columns.push(Column::fixed("Next round", 8.0, true));
    }
    let note = format!(
        "Stockpiling {} · Crates {}% · Secret weapons {}",
        if snapshot.stockpiling { "on" } else { "off" },
        snapshot.crate_chance,
        if snapshot.secret_weapons { "on" } else { "off" },
    );
    Table {
        columns,
        lines,
        empty: "No weapons are stocked.",
        note: Some(note),
    }
}

impl DesktopShell {
    /// The Full report over Results for `owner`'s round.
    pub(super) fn results_full_report(
        &mut self,
        kit: &mut Kit,
        area: Rect,
        hud: &HotseatHud,
        result: &HotseatResult,
        series_text: Option<String>,
    ) {
        let rem = kit.rem;
        let series = self.shell.app().round_series();
        let supplies = stockpiling::supplies(&self.shell).ok().flatten();
        let tabs = if supplies.is_some() {
            &TABS[..]
        } else {
            &TABS[..SUPPLIES]
        };
        let state = &mut self.menu.results.report;
        state.tab = state.tab.min(tabs.len() - 1);
        let mut tab = state.tab;
        if kit.tabs(
            Id::new("menu-report-tab"),
            pos2(area.center().x, area.top()),
            tabs,
            &mut tab,
        ) {
            state.tab = tab;
            state.scroll = Scroll::default();
        }
        let tab = state.tab;
        let whole_available = series.is_some_and(|series| {
            series.rounds().len() > 1 && series.accumulated_report().is_some()
        });
        if !whole_available {
            state.whole = false;
        }
        let report = chosen_report(series, result.report, state.whole);

        let panel = Rect::from_min_max(pos2(area.left(), area.top() + 3.8 * rem), area.max);
        kit.paper(panel, 1.2 * rem, 67);
        let inner = panel.shrink2(vec2(1.6 * rem, 1.3 * rem));

        // Options for the statistics: which report, which columns, order.
        let bar = Rect::from_min_size(inner.min, vec2(inner.width(), 2.6 * rem));
        let mut left = bar.left();
        if tab <= AWARDS && whole_available {
            let segment =
                Rect::from_min_size(pos2(left, bar.top()), vec2(19.0 * rem, bar.height()));
            let mut whole = usize::from(state.whole);
            if kit.segmented(
                Id::new("menu-report-scope"),
                segment,
                &["This round", "Whole game"],
                &mut whole,
            ) {
                state.whole = whole == 1;
                state.scroll = Scroll::default();
            }
            left = segment.right() + 0.8 * rem;
        }
        if tab == WORMS {
            let toggle = Rect::from_min_size(pos2(left, bar.top()), vec2(15.0 * rem, bar.height()));
            if kit.toggle(
                Id::new("menu-report-health"),
                toggle,
                "Order by health",
                &mut state.by_health,
                true,
            ) {
                state.scroll = Scroll::default();
            }
        }
        if tab <= WORMS {
            let carousel = Rect::from_min_max(
                pos2(bar.right() - 13.0 * rem, bar.top()),
                bar.right_bottom(),
            );
            let step = kit.carousel(
                Id::new("menu-report-columns"),
                carousel,
                "Columns",
                GROUPS[state.group].0,
            );
            if step != 0 {
                state.group = (state.group as i32 + step).rem_euclid(GROUPS.len() as i32) as usize;
            }
        }
        let has_bar = (tab <= AWARDS && whole_available) || tab <= WORMS;

        let table = match tab {
            TEAMS | WORMS => statistics_table(
                report.as_ref(),
                &hud.teams,
                series,
                tab == WORMS,
                state.group,
                state.by_health,
            ),
            AWARDS => awards_table(report.as_ref(), &hud.teams),
            ROUNDS => rounds_table(series, &hud.teams, series_text),
            _ => match &supplies {
                Some(snapshot) => supplies_table(
                    snapshot,
                    self.shell.view() == View::Results && !snapshot.continuation_allowed,
                ),
                None => return,
            },
        };

        // Rounds ends with the round's own actions.
        let footer = (tab == ROUNDS)
            .then(|| Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.6 * rem), inner.max));
        let top = if has_bar {
            bar.bottom() + 0.9 * rem
        } else {
            inner.top()
        };
        let bottom = footer.map_or(inner.bottom(), |footer| footer.top() - 0.8 * rem);
        let body = Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), bottom));
        self.report_table(kit, body, &table);
        if let Some(footer) = footer {
            self.report_round_actions(kit, footer);
        }

        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            kit.cue(Cue::Back);
            self.menu.results.report.close();
            kit.nav.set_focus(Id::new("menu-results-report"));
        }
        self.menu.prompts = Some(vec![
            (Action::TabNext, "Switch tab"),
            (Action::Confirm, "Select"),
            (Action::Back, "Back to results"),
        ]);
        if !kit.anim.reduce_motion && kit.anim.time - self.menu.results.report.opened < 0.5 {
            kit.ui.ctx().request_repaint();
        }
    }

    /// Draw a table: fixed captions, then rows scrolling beneath them. Rows
    /// take focus, so a pad or the keyboard scrolls them into view.
    fn report_table(&mut self, kit: &mut Kit, rect: Rect, table: &Table) {
        let rem = kit.rem;
        let mut y = rect.top();
        if let Some(note) = &table.note {
            theme::text_in(
                &kit.painter().with_clip_rect(rect),
                Rect::from_min_size(rect.min, vec2(rect.width(), 1.3 * rem)),
                vec2(0.0, 0.5),
                note,
                0.85 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            y += 1.9 * rem;
        }
        // Column edges: fixed widths from the right, the flexible one first.
        let fixed: f32 = table
            .columns
            .iter()
            .filter_map(|column| column.width)
            .sum::<f32>()
            * rem;
        let flex = (rect.width() - 1.2 * rem - fixed).max(6.0 * rem);
        let mut edges = Vec::with_capacity(table.columns.len());
        let mut x = rect.left() + 1.2 * rem;
        for column in &table.columns {
            let width = column.width.map_or(flex, |width| width * rem);
            edges.push((x, x + width));
            x += width;
        }
        let cell = |index: usize, top: f32, height: f32| {
            let (left, right) = edges[index];
            Rect::from_min_max(pos2(left, top), pos2(right - 0.5 * rem, top + height))
        };
        for (index, column) in table.columns.iter().enumerate() {
            let at = cell(index, y, 1.1 * rem);
            let width = theme::measure(
                kit.ui.ctx(),
                &column.title.to_uppercase(),
                0.72 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            )
            .x * 1.15;
            let x = if column.right {
                at.right() - width
            } else {
                at.left()
            };
            kit.kicker(pos2(x, at.top()), column.title, theme::INK_SOFT);
        }
        y += 1.5 * rem;
        let view = Rect::from_min_max(pos2(rect.left(), y), rect.max);
        if table.lines.is_empty() {
            theme::text_in(
                &kit.painter(),
                view,
                vec2(0.5, 0.25),
                table.empty,
                1.0 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            return;
        }

        let mut scroll = self.menu.results.report.scroll;
        let offset = scroll.begin(kit, view);
        let row_height = 2.3 * rem;
        let group_height = 2.0 * rem;
        let mut reveal = None;
        let content = controls::clipped(kit, view, |kit| {
            let painter = kit.painter();
            let mut y = view.top() - offset;
            for (index, line) in table.lines.iter().enumerate() {
                match line {
                    Line::Group(name) => {
                        theme::text_in(
                            &painter,
                            Rect::from_min_size(
                                pos2(view.left() + 0.3 * rem, y),
                                vec2(view.width(), group_height),
                            ),
                            vec2(0.0, 0.7),
                            name,
                            1.1 * rem,
                            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                        );
                        y += group_height;
                    }
                    Line::Row { team, cells } => {
                        let bounds = Rect::from_min_size(
                            pos2(view.left(), y),
                            vec2(view.width(), row_height),
                        );
                        let id = Id::new(("menu-report-row", index));
                        let state = kit.item(id, bounds, focus::Kind::Button, true);
                        let label = table
                            .columns
                            .iter()
                            .zip(cells)
                            .map(|(column, text)| format!("{}: {text}", column.title))
                            .collect::<Vec<_>>()
                            .join(", ");
                        kit.describe(id, bounds, ui::WidgetType::Label, &label, true);
                        if state.gained {
                            reveal = Some(bounds);
                        }
                        let band = bounds.shrink2(vec2(0.0, 0.12 * rem));
                        if index % 2 == 1 {
                            theme::rounded(
                                &painter,
                                band,
                                0.5 * rem,
                                Fill::Solid(theme::with_alpha(theme::PAPER_DEEP, 0.35)),
                            );
                        }
                        if state.focused {
                            theme::stroke_outline(
                                &painter,
                                &theme::rounded_outline(band, 0.5 * rem),
                                2.0,
                                theme::CRIMSON,
                            );
                        }
                        if let Some(team) = team {
                            theme::rounded(
                                &painter,
                                Rect::from_center_size(
                                    pos2(view.left() + 0.55 * rem, bounds.center().y),
                                    vec2(0.45 * rem, 1.3 * rem),
                                ),
                                0.22 * rem,
                                Fill::Solid(theme::TEAM_COLOURS[team % theme::TEAM_COLOURS.len()]),
                            );
                        }
                        for (column, text) in cells.iter().enumerate() {
                            let at = cell(column, bounds.top(), row_height);
                            let style = if column == 0 {
                                TextStyle::DisplayPlain(theme::INK)
                            } else {
                                TextStyle::Plain(theme::INK)
                            };
                            let size = theme::fit_size(
                                painter.ctx(),
                                text,
                                if column == 0 { 1.0 * rem } else { 0.95 * rem },
                                at.width(),
                                style,
                            );
                            theme::text_in(
                                &painter.with_clip_rect(at.intersect(view)),
                                at,
                                vec2(
                                    if table.columns[column].right {
                                        1.0
                                    } else {
                                        0.0
                                    },
                                    0.5,
                                ),
                                text,
                                size,
                                style,
                            );
                        }
                        y += row_height;
                    }
                }
            }
            y + offset - view.top()
        });
        if let Some(item) = reveal {
            scroll.reveal(kit, view, item);
        }
        scroll.end(kit, view, content);
        self.menu.results.report.scroll = scroll;
    }

    /// Watch the last action again, and retry a failed statistics save.
    fn report_round_actions(&mut self, kit: &mut Kit, footer: Rect) {
        let rem = kit.rem;
        let replay = self.action_replay_status();
        let available = replay.as_ref().is_some_and(|status| status.available);
        let watch = kit.button(
            Id::new("menu-report-replay"),
            Rect::from_min_size(footer.min, vec2(14.0 * rem, footer.height())),
            "Watch last action",
            ButtonStyle::Ghost,
            available,
        );
        if watch.activated && available {
            kit.cue(Cue::Confirm);
            self.action_replay_command(crate::action_replay::ReplayCommand::View);
        }
        let (message, retry) = self.competition_save_status();
        let mut left = footer.left() + 14.8 * rem;
        if retry {
            let enabled = !self.worker.busy();
            if kit
                .button(
                    Id::new("menu-report-retry"),
                    Rect::from_min_size(
                        pos2(left, footer.top()),
                        vec2(15.0 * rem, footer.height()),
                    ),
                    "Retry saving statistics",
                    ButtonStyle::Small,
                    enabled,
                )
                .activated
                && enabled
            {
                kit.cue(Cue::Confirm);
                self.retry_competition_save();
            }
            left += 15.8 * rem;
        }
        let status = replay
            .map(|status| status.message)
            .filter(|message| !message.is_empty())
            .or_else(|| (!message.is_empty()).then_some(message));
        if let Some(status) = status {
            let at = Rect::from_min_max(pos2(left, footer.top()), footer.max);
            theme::paragraph(
                &kit.painter().with_clip_rect(at),
                at.left_top(),
                at.width(),
                &status,
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use w2_app::round_series::results::WormStatistics;

    fn team(id: u64, name: &str) -> HudTeam {
        HudTeam {
            id: TeamId(id),
            name: name.to_owned(),
            health: 100,
        }
    }

    fn worm(team: u64, worm: u8, name: &str, kills: i32, damage: i32) -> WormStatistics {
        let mut values = Statistics([Some(0); 28]);
        values.0[4] = Some(kills);
        values.0[5] = Some(damage);
        WormStatistics {
            team: TeamId(team),
            worm,
            name: name.to_owned(),
            values,
        }
    }

    fn cells(line: &Line) -> &[String] {
        match line {
            Line::Row { cells, .. } => cells,
            Line::Group(_) => panic!("expected a row"),
        }
    }

    #[test]
    fn worm_rows_rank_by_kills_then_damage_with_their_team() {
        let teams = [team(1, "Reds"), team(2, "Blues")];
        let report = RoundReport {
            elapsed_seconds: Some(95),
            worms: vec![
                worm(1, 1, "Boggy", 0, 40),
                worm(2, 1, "Spadge", 2, 10),
                worm(2, 2, "Chuck", 0, 80),
            ],
        };
        let table = statistics_table(Some(&report), &teams, None, true, 0, false);
        let names: Vec<&str> = table
            .lines
            .iter()
            .map(|line| cells(line)[0].as_str())
            .collect();
        assert_eq!(
            names,
            ["Spadge  ·  Blues", "Chuck  ·  Blues", "Boggy  ·  Reds"]
        );
        assert_eq!(cells(&table.lines[0])[2], "2");
        assert!(matches!(table.lines[0], Line::Row { team: Some(1), .. }));
        assert!(table.note.unwrap().ends_with("Time 0:01:35"));
    }

    #[test]
    fn missing_statistics_say_so_instead_of_inventing_rows() {
        let teams = [team(1, "Reds"), team(2, "Blues")];
        let table = statistics_table(None, &teams, None, false, 0, false);
        assert!(table.lines.is_empty());
        assert_eq!(table.empty, "Statistics were not recorded for this battle.");
        let awards = awards_table(None, &teams);
        assert!(awards.lines.is_empty());
    }

    #[test]
    fn only_unique_leaders_above_the_threshold_win_awards() {
        let teams = [team(1, "Reds"), team(2, "Blues")];
        let report = RoundReport {
            elapsed_seconds: None,
            worms: vec![worm(1, 1, "Boggy", 1, 450), worm(2, 1, "Spadge", 1, 200)],
        };
        let table = awards_table(Some(&report), &teams);
        let damage = table
            .lines
            .iter()
            .find(|line| cells(line)[0] == "Damage")
            .expect("damage award");
        assert_eq!(cells(damage)[1], "Boggy  ·  Reds");
        assert_eq!(cells(damage)[2], "450");
        // A zero best shot beats nobody.
        assert!(table.lines.iter().all(|line| cells(line)[0] != "Best shot"));
    }

    #[test]
    fn columns_come_in_the_original_four_groups() {
        assert_eq!(GROUPS.len(), 4);
        let mut seen: Vec<usize> = GROUPS
            .iter()
            .flat_map(|(_, columns)| columns.iter().map(|(column, _)| *column))
            .collect();
        let count = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), count, "a statistic appears twice");
        assert_eq!(value(Some(75), true), "0:01:15");
        assert_eq!(value(None, false), "—");
    }
}
