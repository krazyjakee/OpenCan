//! Read-only ranked lines and award pages over the retained terminal report.
use super::{ResultsView, Role, cell};
use crate::desktop::hotseat::HotseatOutcome;
use w2_app::{
    TeamId,
    round_series::results::{RoundReport, Statistics, StatisticsRanking, format_time},
};
use w2_ui as ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::desktop::match_ui::results) enum View {
    #[default]
    Summary,
    Teams,
    Worms,
    IndividualAwards,
    TeamAwards,
}

pub(super) fn report(view: &ResultsView<'_>, accumulated: bool) -> Option<RoundReport> {
    let series = view.series?;
    if accumulated {
        series.accumulated_report()
    } else {
        series
            .rounds()
            .last()
            .filter(|round| round.result().report == view.result.report)?
            .report()
            .cloned()
    }
}

fn team_name(view: &ResultsView<'_>, id: TeamId) -> String {
    view.hud
        .teams
        .iter()
        .find(|team| team.id == id)
        .map_or_else(
            || format!("Team {}", id.0),
            |team| team.name.chars().take(128).collect(),
        )
}

///47b8e4/profile0 and47ba0d/profile3 share the ranked team table, but
///retain distinct best-shot and performance selections beneath it. The normal
///owner has already frozen every numeric value; this view never manufactures
///an award when the observed positive/unique guards do not pass.
pub(super) fn draw_original_summary(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    origin: ui::Pos2,
    width: f32,
    selection: (View, bool, usize),
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
    mode: u8,
) {
    let Some(report) = report(view, selection.1) else {
        return;
    };
    let rect = ui::Rect::from_min_size(origin + ui::vec2(0.0, 88.0), ui::vec2(width, 1200.0));
    let mut body = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("results-original-summary")
            .max_rect(rect),
    );
    let teams: Vec<_> = view
        .hud
        .teams
        .iter()
        .map(|team| {
            let wins = view
                .series
                .and_then(|series| series.progress())
                .and_then(|rows| rows.iter().find(|row| row.team == team.id))
                .map_or(0, |row| row.wins);
            (team.id, wins)
        })
        .collect();
    let Some(ranked) = report.ranked_teams(&teams) else {
        body.label("Statistics required for the original team order were not recorded.");
        return;
    };
    let tags = template_values(view);
    //47c25e..47c2a7 concatenates the four prepared296..299 labels with
    //caret separators. Resource343 is a separate unused table proposal.
    let [score, team, kills, damage] = [
        (296, "Score"),
        (297, "Team"),
        (298, "Kills"),
        (299, "Damage"),
    ]
    .map(|(id, fallback)| {
        panel
            .and_then(|panel| panel.original_string(id))
            .unwrap_or(fallback)
    });
    let header = format!("{score}^^{team}^^^^{kills}^{damage}");
    let headers = template_cells(&header, &tags);
    let mut rows = vec![headers];
    for (team, values) in ranked {
        rows.push(vec![
            teams
                .iter()
                .find(|(id, _)| *id == team)
                .unwrap()
                .1
                .to_string(),
            String::new(),
            team_name(view, team),
            String::new(),
            String::new(),
            String::new(),
            value(values.0[4], false),
            value(values.0[5], false),
        ]);
    }
    draw_columns(&mut body, width, &rows);
    let teams: Vec<_> = teams.iter().map(|(team, _)| *team).collect();
    let (column, threshold, resource, fallback) = if mode == 2 {
        (17, 1, 313, "Performance")
    } else {
        (15, 0, 306, "Best shot")
    };
    let award = report
        .award(column, false, &teams)
        .filter(|award| award.unique && award.value > threshold);
    if let Some(award) = award {
        let worm = report
            .worms
            .iter()
            .find(|row| row.team == award.team && Some(row.worm) == award.worm)
            .unwrap();
        //47c973 additionally guards both components of profile0's coupled
        //best-shot pair. Its damage component is not an independent maximum.
        if mode != 2 && !worm.values.0[16].is_some_and(|damage| damage > 0) {
            return;
        }
        let title = resource_text(panel, resource, fallback, &tags);
        let mut values = if mode == 2 {
            vec![
                title,
                team_name(view, worm.team),
                worm.name.clone(),
                award.value.to_string(),
            ]
        } else {
            vec![
                title,
                team_name(view, worm.team),
                worm.name.clone(),
                award.value.to_string(),
                value(worm.values.0[16], false),
            ]
        };
        if let Some(detail) = statistic_detail(worm.values, column, panel) {
            values.push(detail);
        }
        draw_columns(&mut body, width, &[values]);
    }
}

///The normal table consumes47e47d's ordered cells without rendering a caret or
///reinterpreting resource markers in accepted team/worm names. Measured widths
///and horizontal scrolling retain long/localized labels on compact displays.
fn draw_columns(ui: &mut ui::Ui, width: f32, rows: &[Vec<String>]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    let mut widths = vec![0.0_f32; columns];
    for row in rows {
        for (column, text) in row.iter().enumerate() {
            widths[column] = widths[column].max(
                ui.painter()
                    .layout_no_wrap(
                        text.clone(),
                        super::typography::font_id(Role::Table),
                        ui::Color32::BLACK,
                    )
                    .size()
                    .x
                    + 12.0,
            );
        }
    }
    let total = widths.iter().sum::<f32>();
    let height = rows.len() as f32 * 20.0;
    ui::ScrollArea::horizontal()
        .id_salt(("original-results-columns", ui.next_auto_id()))
        .max_width(width)
        .max_height(height + 8.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let origin = ui.cursor().min;
            for (line, row) in rows.iter().enumerate() {
                let mut x = 0.0;
                for (column, text) in row.iter().enumerate() {
                    cell(
                        ui,
                        ui::Rect::from_min_size(
                            origin + ui::vec2(x, line as f32 * 20.0),
                            ui::vec2(widths[column] - 3.0, 18.0),
                        ),
                        text,
                        text,
                        "Original Results resource columns over frozen terminal observations.",
                        Role::Table,
                        if line == 0 {
                            ui::Color32::BLACK
                        } else {
                            ui::Color32::RED
                        },
                    );
                    x += widths[column];
                }
            }
            ui.set_min_size(ui::vec2(total, height));
        });
}
fn value(value: Option<i32>, time: bool) -> String {
    value.map_or_else(
        || "Unavailable".into(),
        |value| {
            if time {
                format_time(value)
            } else {
                value.to_string()
            }
        },
    )
}

///47c5ff appends these four field-specific explanations using literal
///prepared298/299/312 labels. The score and its operands belong to the same
///frozen row; a missing operand cannot become a fabricated zero.
pub(super) fn statistic_detail(
    statistics: Statistics,
    column: usize,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) -> Option<String> {
    let label = |id, fallback| {
        panel
            .and_then(|panel| panel.original_string(id))
            .unwrap_or(fallback)
    };
    let kills = label(298, "Kills");
    let damage = label(299, "Damage");
    let shots = label(312, "Shots");
    match column {
        5 => Some(format!("({damage}: {})", statistics.0[5]?)),
        15 => Some(format!(
            "({kills}: {}, {damage}: {})",
            statistics.0[15]?, statistics.0[16]?
        )),
        17 => Some(format!(
            "({kills}: {}, {damage}: {})",
            statistics.0[4]?, statistics.0[5]?
        )),
        24 => Some(format!(
            "({damage}: {}, {shots}: {})",
            statistics.0[5]?, statistics.0[9]?
        )),
        _ => None,
    }
}

pub(super) fn draw(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    origin: ui::Pos2,
    width: f32,
    selection: (View, bool, usize),
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) {
    let (mode, accumulated, page) = selection;
    let rect = ui::Rect::from_min_size(origin + ui::vec2(0.0, 88.0), ui::vec2(width, 1200.0));
    let mut body = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("results67-numeric-view")
            .max_rect(rect),
    );
    let Some(report) = report(view, accumulated) else {
        body.label("Statistics were not recorded for this match.");
        return;
    };
    let teams: Vec<_> = view.hud.teams.iter().map(|team| team.id).collect();
    let values = template_values(view);
    if matches!(mode, View::IndividualAwards | View::TeamAwards) {
        let team_awards = mode == View::TeamAwards;
        let categories: &[(usize, i32, &str)] = if team_awards {
            &[(22, 50, "Tool actions"), (21, 6, "Pickups")]
        } else {
            &[
                (17, 1, "Performance"),
                (5, 300, "Damage"),
                (15, 1, "Best shot"),
                (19, 150, "Missed shots and tool uses"),
                (21, 5, "Pickups"),
                (22, 30, "Tool actions"),
                (26, 0, "Time"),
            ]
        };
        // 47bb73/47bbbb load the same prepared 346/347 resources as the
        // original award views. Font directives are metadata, not visible ink.
        draw_resource(
            &mut body,
            width,
            panel,
            if team_awards { 347 } else { 346 },
            if team_awards {
                "Team Awards"
            } else {
                "Individual Awards"
            },
            &values,
        );
        let mut shown = false;
        for &(column, threshold, title) in categories {
            if let Some(award) = report
                .award(column, team_awards, &teams)
                .filter(|award| award.unique && award.value > threshold)
            {
                let worm = award.worm.and_then(|worm| {
                    report
                        .worms
                        .iter()
                        .find(|row| row.team == award.team && row.worm == worm)
                });
                let name = if let Some(worm) = worm {
                    format!("{} ({})", team_name(view, worm.team), worm.name)
                } else {
                    team_name(view, award.team)
                };
                let resource = match (team_awards, column) {
                    (false, 17) => 313,
                    (false, 5) => 309,
                    (false, 15) => 306,
                    (false, 19) => 310,
                    (false, 21) => 314,
                    (false, 22) => 315,
                    (false, 26) => 321,
                    (true, 22) => 329,
                    (true, 21) => 328,
                    _ => 0,
                };
                let title = resource_text(panel, resource, title, &values);
                let mut text = format!(
                    "{title}: {name} · {}",
                    value(Some(award.value), column == 26)
                );
                if let Some(detail) =
                    worm.and_then(|worm| statistic_detail(worm.values, column, panel))
                {
                    text.push(' ');
                    text.push_str(&detail);
                }
                let response = body.label(&text);
                body.ctx().accesskit_node_builder(response.id,|node|{node.set_label(text.as_str());node.set_description("Recorded unique award leader. Tied or below-threshold categories are omitted.");});
                shown = true;
            }
        }
        if !shown {
            draw_resource(
                &mut body,
                width,
                panel,
                348,
                "No unique awards this round.",
                &values,
            );
        }
        return;
    }
    let columns: &[(usize, &str)] = match page {
        0 => &[
            (2, "Health"),
            (4, "Kills"),
            (5, "Damage"),
            (6, "Own kills"),
            (7, "Own damage"),
        ],
        1 => &[
            (9, "Shots"),
            (10, "Missed"),
            (8, "Rope contacts"),
            (11, "Pickups"),
        ],
        2 => &[
            (15, "Best kills"),
            (16, "Best damage"),
            (14, "Time"),
            (12, "Tool actions"),
            (13, "Tool uses"),
        ],
        _ => &[
            (17, "Performance"),
            (18, "Best shot"),
            (20, "Damage score"),
            (24, "Damage / shot"),
            (27, "Entertainment score"),
        ],
    };
    let choice_id = body.id().with((
        "results-statistic-choice",
        view.owner.session,
        view.owner.report,
    ));
    let mut choice = body
        .ctx()
        .data_mut(|data| data.get_temp::<(bool, bool)>(choice_id))
        .unwrap_or_default();
    if mode == View::Worms {
        // Portable read-only choices consume the two original comparators and
        //484727's first-equal signed minimum; they never alter accepted play.
        body.horizontal(|ui| {
            let health = ui.selectable_label(choice.0, "Health order");
            super::controls::focus(ui, &health);
            if health.clicked() { choice.0 = !choice.0; }
            let minimum = ui.selectable_label(choice.1, "Lowest statistic per team");
            super::controls::focus(ui, &minimum);
            ui.ctx().accesskit_node_builder(minimum.id, |node| {
                node.set_description(format!("Show the first worm with the lowest recorded {} for each team. Columns changes the selected statistic. This changes no match data.", columns[0].1));
            });
            if minimum.clicked() { choice.1 = !choice.1; }
        });
        body.ctx()
            .data_mut(|data| data.insert_temp(choice_id, choice));
    }
    let rows: Option<Vec<(TeamId, String, Statistics)>> = if mode == View::Teams {
        let teams: Vec<_> = teams
            .iter()
            .map(|&team| {
                let wins = view
                    .series
                    .and_then(|series| series.progress())
                    .and_then(|rows| rows.iter().find(|row| row.team == team))
                    .map_or(0, |row| row.wins);
                (team, wins)
            })
            .collect();
        report.ranked_teams(&teams).map(|rows| {
            rows.into_iter()
                .map(|(team, values)| (team, team_name(view, team), values))
                .collect()
        })
    } else {
        let ranking = if choice.0 {
            StatisticsRanking::Health
        } else {
            StatisticsRanking::KillsThenDamage
        };
        report.ranked_worms(&teams, ranking).and_then(|rows| {
            let selected = if choice.1 {
                Some(
                    teams
                        .iter()
                        .map(|&team| {
                            report
                                .selected_worm(team, columns[0].0, true)
                                .map(|row| (row.team, row.worm))
                        })
                        .collect::<Option<Vec<_>>>()?,
                )
            } else {
                None
            };
            Some(
                rows.into_iter()
                    .filter(|row| {
                        selected
                            .as_ref()
                            .is_none_or(|selected| selected.contains(&(row.team, row.worm)))
                    })
                    .map(|row| {
                        (
                            row.team,
                            format!("{} · {}", team_name(view, row.team), row.name),
                            row.values,
                        )
                    })
                    .collect(),
            )
        })
    };
    let Some(rows) = rows else {
        body.label("Statistics required for this ordering were not recorded.");
        return;
    };
    let ordering = if mode == View::Teams {
        "Ranked by recorded series wins, opposing kills, then damage; equal rows retain team order."
    } else if choice.0 {
        "Ranked by recorded signed remaining health; equal rows retain physical worm order."
    } else {
        "Ranked by recorded opposing kills then damage; equal rows retain physical worm order."
    };
    let head = if mode == View::Teams { "Team" } else { "Worm" };
    let headers: Vec<_> = core::iter::once(head)
        .chain(columns.iter().map(|(_, title)| *title))
        .collect();
    let values: Vec<Vec<String>> = rows
        .iter()
        .map(|(_, name, statistics)| {
            core::iter::once(name.clone())
                .chain(columns.iter().map(|&(column, _)| {
                    let mut text = value(statistics.0[column], column == 14);
                    if statistics.0[column].is_some()
                        && let Some(detail) = statistic_detail(*statistics, column, panel)
                    {
                        text.push(' ');
                        text.push_str(&detail);
                    }
                    text
                }))
                .collect()
        })
        .collect();
    // Ranked views are a readable extension of the original report. Give the
    // identity column its measured width instead of truncating every name to
    // one equal fraction. Wide signed values remain reachable by scrolling.
    let measure = |text: &str| {
        body.painter()
            .layout_no_wrap(
                text.to_owned(),
                super::typography::font_id(Role::Table),
                ui::Color32::BLACK,
            )
            .size()
            .x
            + 8.0
    };
    let mut widths: Vec<f32> = headers.iter().map(|text| measure(text)).collect();
    for row in &values {
        for (column, text) in row.iter().enumerate() {
            widths[column] = widths[column].max(measure(text));
        }
    }
    let measured: f32 = widths.iter().sum();
    let spare = ((width - measured) / widths.len() as f32).max(0.0);
    for cell in &mut widths {
        *cell += spare;
    }
    let total_width = widths.iter().sum::<f32>();
    let table_height = 20.0 + rows.len() as f32 * 18.0;
    ui::ScrollArea::horizontal()
        .id_salt(("results67-numeric-table", mode as u8, accumulated, page))
        .max_width(width)
        .max_height(table_height + 8.0)
        .auto_shrink([false, true])
        .show(&mut body, |body| {
            let origin = body.cursor().min;
            let mut x = 0.0;
            for (col, title) in headers.iter().enumerate() {
                cell(
                    body,
                    ui::Rect::from_min_size(
                        origin + ui::vec2(x, 0.0),
                        ui::vec2(widths[col] - 3.0, 16.0),
                    ),
                    title,
                    title,
                    ordering,
                    Role::Table,
                    ui::Color32::BLACK,
                );
                x += widths[col];
            }
            for (rank, row) in values.iter().enumerate() {
                let name = &row[0];
                let mut x = 0.0;
                for (col, text) in row.iter().enumerate() {
                    let label = if col == 0 {
                        format!("Rank {}: {name}", rank + 1)
                    } else {
                        format!("{name}: {}", columns[col - 1].1)
                    };
                    cell(
                        body,
                        ui::Rect::from_min_size(
                            origin + ui::vec2(x, 20.0 + rank as f32 * 18.0),
                            ui::vec2(widths[col] - 3.0, 17.0),
                        ),
                        text,
                        &label,
                        "Accepted terminal statistics. Drawing changes no match or round history.",
                        Role::Table,
                        ui::Color32::RED,
                    );
                    x += widths[col];
                }
            }
            body.set_min_size(ui::vec2(total_width, table_height));
        });
}

fn resource_text(
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
    id: u16,
    fallback: &str,
    values: &[(&str, String)],
) -> String {
    template(
        panel
            .and_then(|panel| panel.original_string(id))
            .unwrap_or(fallback),
        values,
    )
}

fn draw_resource(
    ui: &mut ui::Ui,
    width: f32,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
    id: u16,
    fallback: &str,
    values: &[(&str, String)],
) {
    let cells = template_cells(
        panel
            .and_then(|panel| panel.original_string(id))
            .unwrap_or(fallback),
        values,
    );
    if cells.len() > 1 {
        draw_columns(ui, width, &[cells]);
    } else {
        ui.label(cells.first().map_or("", String::as_str));
    }
}

/// Resource341's GameTime is the accepted accumulated report time. Keep the
/// separate round observation in the semantic description rather than replacing
/// an available original line with a hard-coded English composition.
pub(super) fn time_line(
    view: &ResultsView<'_>,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) -> (String, String) {
    let round = report(view, false)
        .and_then(|report| report.elapsed_seconds)
        .map_or_else(|| "Unavailable".into(), format_time);
    let total = report(view, true)
        .and_then(|report| report.elapsed_seconds)
        .map_or_else(|| "Unavailable".into(), format_time);
    let detail = format!(
        "Round {}: {round} · Game time: {total}",
        view.series.map_or(0, |series| series.rounds().len()),
    );
    let line = panel
        .and_then(|panel| panel.original_string(341))
        .map_or_else(
            || detail.clone(),
            |source| template(source, &template_values(view)),
        );
    (line, detail)
}

///47ded1/47e0ef's six tags share the same frozen terminal owners in every
///normal Results resource. Round and Rounds both call42ea16 in the original.
pub(super) fn template_values(view: &ResultsView<'_>) -> [(&'static str, String); 6] {
    let round = view
        .series
        .map_or(0, |series| series.rounds().len())
        .to_string();
    let winner = series_winner(view).or(match view.result.outcome {
        HotseatOutcome::Winner(team) => Some(team),
        _ => None,
    });
    let leaders = leaders(view);
    [
        ("Round", round.clone()),
        (
            "Winner",
            winner.map_or_else(|| "Draw".into(), |team| team_name(view, team)),
        ),
        (
            "Leader",
            if leaders.len() == 1 {
                leaders[0].clone()
            } else {
                "No unique series leader".into()
            },
        ),
        ("Rounds", round),
        (
            "RoundTime",
            report(view, false)
                .and_then(|report| report.elapsed_seconds)
                .map_or_else(|| "Unavailable".into(), format_time),
        ),
        (
            "GameTime",
            report(view, true)
                .and_then(|report| report.elapsed_seconds)
                .map_or_else(|| "Unavailable".into(), format_time),
        ),
    ]
}

///Parse only resource-owned delimiters, never bytes substituted from a name.
///47e47d's caret columns retain their order; trailing caret ends the last cell.
///Font directives are metadata consumed by the existing Results role fonts.
///The portable renderer retains a one-character tail (native47e47d skipped it)
///so an accepted short external caption remains visible and accessible.
pub(super) fn template_cells(source: &str, values: &[(&str, String)]) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut remaining = 1024;
    let mut tail = source;
    let mut trailing_caret = false;
    while !tail.is_empty() && remaining > 0 {
        let start = tail.find(['%', '#', '^']).unwrap_or(tail.len());
        append_bounded(cells.last_mut().unwrap(), &tail[..start], &mut remaining);
        tail = &tail[start..];
        if tail.is_empty() || remaining == 0 {
            break;
        }
        if tail.starts_with('^') {
            tail = &tail[1..];
            if cells.len() == 32 {
                break;
            }
            cells.push(String::new());
            trailing_caret = true;
            continue;
        }
        trailing_caret = false;
        let delimiter = tail.as_bytes()[0] as char;
        let after = &tail[1..];
        let Some(end) = after.find(delimiter) else {
            append_bounded(cells.last_mut().unwrap(), tail, &mut remaining);
            break;
        };
        if delimiter == '%' {
            let key = &after[..end];
            let value = values
                .iter()
                .find(|(name, _)| *name == key)
                .map_or("Unavailable", |(_, value)| value.as_str());
            append_bounded(cells.last_mut().unwrap(), value, &mut remaining);
        }
        tail = &after[end + 1..];
    }
    if trailing_caret && cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    cells
}

fn append_bounded(output: &mut String, text: &str, remaining: &mut usize) {
    let mut end = text.len().min(*remaining);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    output.push_str(&text[..end]);
    *remaining -= end;
}

///Plain-text callers retain caret separators. Column painters use the parsed
///cells directly so caret characters inside accepted names remain literal.
pub(super) fn template(source: &str, values: &[(&str, String)]) -> String {
    let output = template_cells(source, values).join("^");
    let mut remaining = 1024;
    let mut bounded = String::new();
    append_bounded(&mut bounded, &output, &mut remaining);
    bounded
}

fn series_winner(view: &ResultsView<'_>) -> Option<TeamId> {
    view.series.and_then(|series| series.scoring().winner())
}

fn leaders(view: &ResultsView<'_>) -> Vec<String> {
    let mut leaders = Vec::new();
    if let Some(progress) = view.series.and_then(|series| series.progress()) {
        let max = progress.iter().map(|row| row.wins).max().unwrap_or(0);
        if max > 0 {
            leaders.extend(
                progress
                    .iter()
                    .filter(|row| row.wins == max)
                    .map(|row| team_name(view, row.team)),
            );
        }
    }
    leaders
}

pub(in crate::desktop::match_ui::results) fn heading(
    view: &ResultsView<'_>,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) -> (String, String, String) {
    let ongoing = view
        .series
        .is_some_and(|series| series.progress().is_some())
        && series_winner(view).is_none();
    heading_for_mode(view, panel, if ongoing { 1 } else { 2 })
}

pub(in crate::desktop::match_ui::results) fn heading_for_mode(
    view: &ResultsView<'_>,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
    mode: u8,
) -> (String, String, String) {
    let values = template_values(view);
    if matches!(mode, 3 | 4) {
        let title = resource_text(
            panel,
            if mode == 3 { 346 } else { 347 },
            if mode == 3 {
                "Individual Awards"
            } else {
                "Team Awards"
            },
            &values,
        );
        return (title.clone(), String::new(), title);
    }
    let winner = series_winner(view);
    let ongoing = mode == 1;
    let round_winner = match view.result.outcome {
        HotseatOutcome::Winner(team) => Some(team),
        _ => None,
    };
    let display = |id| team_name(view, id);
    let leaders = leaders(view);
    let title = panel
        .and_then(|panel| panel.original_string(if ongoing { 344 } else { 339 }))
        .unwrap_or(if ongoing {
            "End of round %Round%."
        } else {
            "Game Over."
        });
    let (outcome, accessible) = if ongoing {
        let text = if leaders.len() == 1 {
            template(
                panel
                    .and_then(|panel| panel.original_string(345))
                    .unwrap_or("%Leader% is currently in the lead."),
                &values,
            )
        } else {
            "No unique series leader".into()
        };
        let accessible =
            round_winner.map_or_else(|| "Draw".into(), |id| format!("Winner: {}", display(id)));
        (text, accessible)
    } else if winner.or(round_winner).is_some() {
        (
            template(
                panel
                    .and_then(|panel| panel.original_string(340))
                    .unwrap_or("%Winner% wins the game."),
                &values,
            ),
            format!("Winner: {}", values[1].1),
        )
    } else {
        ("Draw".into(), "Draw".into())
    };
    (template(title, &values), outcome, accessible)
}
