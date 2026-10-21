//! Read-only compact Results projection and its deliberately selected details.
//! This owns layout only; history, scoring and all five counters stay with App.
use super::{ResultsOwner, ResultsView, results_heading, typography};
use crate::desktop::frontend_ui::controls;
use typography::Role;
use w2_app::{
    TeamId,
    round_series::{RoundSeries, SeriesScoring, WormRoundDamage},
};
use w2_ui as ui;

mod views;
pub(super) use views::View as ReportView;
const PAGE_KEY: &str = "results171-report-page";
/// Two control rows per column, their labels and an optional retry row.
const CONTINUATION_HEIGHT: f32 = 102.0;
/// The caller's fixed status strip at the bottom of the continuation.
const STATUS_HEIGHT: f32 = 26.0;
const SCROLL_BAR_WIDTH: f32 = 8.0;

fn navigation_height(ui: &ui::Ui) -> f32 {
    let style = ui.ctx().style();
    let font = style
        .override_font_id
        .clone()
        .unwrap_or_else(|| ui::TextStyle::Button.resolve(&style));
    (ui.painter()
        .layout_no_wrap("Columns".into(), font, ui::Color32::BLACK)
        .size()
        .y
        + 2.0 * style.spacing.button_padding.y
        + SCROLL_BAR_WIDTH)
        .max(24.0)
}

fn statistics_bottom(view: &ResultsView<'_>, mode: ReportView) -> f32 {
    if mode != ReportView::Summary {
        return if mode == ReportView::Worms {
            144.0
                + view
                    .series
                    .and_then(|series| series.rounds().last())
                    .and_then(|round| round.report())
                    .map_or(0, |report| report.worms.len()) as f32
                    * 18.0
        } else {
            120.0 + view.hud.teams.len().max(7) as f32 * 18.0
        };
    }
    if views::report(view, false).is_some() {
        return 88.0 + (view.hud.teams.len() + 1) as f32 * 20.0 + 8.0 + 28.0;
    }
    let row_height = if view.hud.teams.len() <= 2 {
        20.0
    } else {
        14.0
    };
    110.0 + view.hud.teams.len() as f32 * row_height
}

#[derive(Clone)]
struct Page {
    owner: ResultsOwner,
    details: bool,
    body: Option<ui::Rect>,
    view: ReportView,
    accumulated: bool,
    columns: usize,
    original_mode: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct TeamObservation {
    pub team: TeamId,
    pub wins: Option<i32>,
    pub removed: Option<i32>,
    pub zero_health: Option<i32>,
}

/// Sum the actual latest report's per-worm counters with their original signed
/// wrapping arithmetic. Missing observations remain missing, including a team
/// absent from an otherwise available row set. Never interpret health as kills.
pub(super) fn observations(view: &ResultsView<'_>) -> Vec<TeamObservation> {
    let round = view
        .series
        .and_then(|series| series.rounds().last())
        .filter(|round| round.result().report == view.result.report);
    view.hud
        .teams
        .iter()
        .map(|team| {
            let rows = round.and_then(|round| round.damage_statistics());
            let values = rows.and_then(|rows| totals(rows, team.id));
            TeamObservation {
                team: team.id,
                wins: view
                    .series
                    .and_then(RoundSeries::progress)
                    .and_then(|rows| rows.iter().find(|row| row.team == team.id))
                    .map(|row| row.wins),
                removed: values.map(|values| values.0),
                zero_health: values.map(|values| values.1),
            }
        })
        .collect()
}

fn totals(rows: &[WormRoundDamage], team: TeamId) -> Option<(i32, i32)> {
    let mut matching = rows.iter().filter(|row| row.team == team).peekable();
    matching.peek()?;
    Some(matching.fold((0_i32, 0_i32), |(removed, zero), row| {
        (
            removed.wrapping_add(row.counts.other_team_removed),
            zero.wrapping_add(row.counts.other_team_zero_health),
        )
    }))
}

fn cell(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    text: &str,
    label: &str,
    description: &str,
    role: Role,
    colour: ui::Color32,
) {
    let response = typography::label_at(ui, role, rect, text, colour);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(label);
        node.set_value(text);
        node.set_description(typography::description(role, text, description));
    });
}

fn optional(value: Option<i32>) -> String {
    value.map_or_else(|| "Unavailable".into(), |value| value.to_string())
}

fn series_label(view: &ResultsView<'_>) -> String {
    let name = |id| {
        view.hud
            .teams
            .iter()
            .find(|team| team.id == id)
            .map_or("Selected team", |team| team.name.as_str())
    };
    match view.series.map(RoundSeries::scoring) {
        Some(SeriesScoring::OriginalDefaultTwoWins {
            winner: Some(winner),
        })
        | Some(SeriesScoring::OriginalMissionOneWin {
            winner: Some(winner),
        })
        | Some(SeriesScoring::OriginalLocalWins {
            winner: Some(winner),
            ..
        }) => format!("Series winner: {}", name(winner)),
        Some(SeriesScoring::OriginalDefaultTwoWins { winner: None }) => {
            "Series: first to two wins".into()
        }
        Some(SeriesScoring::OriginalMissionOneWin { winner: None }) => "Mission: one win".into(),
        Some(SeriesScoring::OriginalLocalWins {
            required,
            winner: None,
        }) => format!(
            "Series: first to {} {}",
            required.get(),
            if required.get() == 1 { "win" } else { "wins" }
        ),
        _ => "Series scoring unavailable".into(),
    }
}

/// Original time, compact statistics and series rows at fixed report offsets
/// from `origin`; the caller chooses a fixed or compact scrolling parent.
fn statistics(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    origin: ui::Pos2,
    width: f32,
    page: &Page,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) {
    if page.view != ReportView::Summary {
        views::draw(
            ui,
            view,
            origin,
            width,
            (page.view, page.accumulated, page.columns),
            panel,
        );
        return;
    }
    let (time, time_detail) = views::time_line(view, panel);
    cell(
        ui,
        ui::Rect::from_min_size(origin + ui::vec2(0.0, 60.0), ui::vec2(width, 18.0)),
        &time,
        "Round and game time",
        &format!(
            "Accepted round time, accumulated game time and completed round count. {time_detail}. Unavailable values were not recorded."
        ),
        Role::Time,
        ui::Color32::BLUE,
    );
    if views::report(view, false).is_some() {
        views::draw_original_summary(
            ui,
            view,
            origin,
            width,
            (page.view, page.accumulated, page.columns),
            panel,
            page.original_mode,
        );
        series_status(ui, view, origin, width, statistics_bottom(view, page.view));
        return;
    }
    let widths = [0.0, 0.38, 0.52, 0.65, 0.82, 1.0];
    for (index, title) in ["Team", "Health", "Wins", "HP removed", "Zero health"]
        .iter()
        .enumerate()
    {
        let cell_rect = ui::Rect::from_min_max(
            origin + ui::vec2(width * widths[index], 88.0),
            origin + ui::vec2(width * widths[index + 1] - 3.0, 102.0),
        );
        cell(
            ui,
            cell_rect,
            title,
            title,
            "Statistics recorded for this round.",
            Role::Table,
            ui::Color32::BLACK,
        );
    }
    let row_height = if view.hud.teams.len() <= 2 {
        20.0
    } else {
        14.0
    };
    for (index, (team, observed)) in view.hud.teams.iter().zip(observations(view)).enumerate() {
        let y = 110.0 + index as f32 * row_height;
        let values = [
            team.name.chars().take(32).collect::<String>(),
            team.health.to_string(),
            optional(observed.wins),
            optional(observed.removed),
            optional(observed.zero_health),
        ];
        let labels = [
            format!("Team: {}", team.name),
            format!("{} · Remaining health: {}", team.name, team.health),
            format!("{} · Round wins", team.name),
            format!("{} · Health removed from other teams", team.name),
            format!("{} · Other-team zero-health outcomes", team.name),
        ];
        ui.push_id(("results171-team", observed.team.0), |ui| {
            for column in 0..values.len() {
                let cell_rect = ui::Rect::from_min_max(
                    origin + ui::vec2(width*widths[column], y),
                    origin + ui::vec2(width*widths[column+1]-3.0, y+14.0));
                cell(ui, cell_rect, &values[column], &labels[column],
                    "Recorded health, round wins and opponent outcomes. Unavailable values were not recorded.", Role::Table, ui::Color32::RED);
            }
            });
    }
    series_status(ui, view, origin, width, statistics_bottom(view, page.view));
}

fn series_status(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    origin: ui::Pos2,
    width: f32,
    bottom: f32,
) {
    let series = series_label(view);
    cell(
        ui,
        ui::Rect::from_min_size(origin + ui::vec2(0.0, bottom), ui::vec2(width, 16.0)),
        &series,
        &series,
        "Progress in the current series.",
        Role::Table,
        ui::Color32::BLACK,
    );
}

///Report returns to the actual round/series entry, independently of the last
///award page selected for this same retained report owner.
fn default_original_mode(view: &ResultsView<'_>) -> u8 {
    if view
        .series
        .is_some_and(|series| series.progress().is_some())
        && view
            .series
            .is_none_or(|series| series.scoring().winner().is_none())
    {
        1
    } else {
        2
    }
}

/// The heading never belongs to a scrolling region. Draw the bounded continuation
/// through `controls_body` and return the rectangle whose bottom strip holds the
/// fixed status, or reserve exactly one details viewport for the caller's existing
/// competition/supply/history presenters after its snapshot borrows have ended.
pub(super) fn begin(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
    reset: bool,
    controls_body: impl FnOnce(&mut ui::Ui, ui::Rect) -> ui::Rect,
) -> Option<ui::Rect> {
    let rect = ui.max_rect();
    let mut page = ui
        .ctx()
        .data(|data| data.get_temp::<Page>(ui::Id::new(PAGE_KEY)))
        .filter(|page| page.owner == view.owner)
        .unwrap_or(Page {
            owner: view.owner,
            details: false,
            body: None,
            view: ReportView::Summary,
            accumulated: false,
            columns: 0,
            original_mode: default_original_mode(view),
        });
    if reset {
        page.details = false;
    }
    page.body = None;
    let mut heading = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("fixed-results-heading")
            .max_rect(ui::Rect::from_min_size(
                rect.min,
                ui::vec2(rect.width(), 60.0),
            )),
    );
    heading.set_clip_rect(rect.intersect(ui.clip_rect()));
    ui.ctx()
        .data_mut(|data| data.insert_temp(ui::Id::new(PAGE_KEY), page.clone()));
    results_heading(&mut heading, view, panel);
    let link = ui::Rect::from_min_size(
        ui::pos2(rect.right() - 130.0, rect.top()),
        ui::vec2(130.0, 22.0),
    );
    let was_details = page.details;
    let details_button = controls::button(
        ui,
        link,
        "results171-details",
        if was_details {
            "Return to report"
        } else {
            "Round details"
        },
        true,
        false,
    );
    ui.ctx().accesskit_node_builder(details_button.id, |node| {
        node.set_description(if view.captions.is_some() {
            "Open retained round history, health accounting, supplies, competition save status and committed notices."
        } else { "Open retained round history, health accounting, supplies and competition save status." });
    });
    if details_button.clicked() {
        page.details = !page.details;
    }
    // The current frame's layout is chosen before the toggle. Never paint an
    // asynchronously selected details body over controls from this same frame.
    let continuation = if was_details {
        page.body = page.details.then_some(ui::Rect::from_min_max(
            rect.min + ui::vec2(0.0, 62.0),
            rect.max,
        ));
        None
    } else {
        let navigation_height = navigation_height(ui);
        let top = statistics_bottom(view, page.view) + 18.0 + navigation_height;
        if rect.height() >= top + CONTINUATION_HEIGHT {
            statistics(ui, view, rect.min, rect.width(), &page, panel);
            navigation(
                ui,
                rect.min + ui::vec2(0.0, top - navigation_height - 2.0),
                rect.width(),
                &mut page,
                rect.width() < 594.0 || rect.height() < 321.0 || !super::awards::pictured(panel),
                views::report(view, false).is_some(),
                default_original_mode(view),
            );
            // Keep the continuation extension to the left of the original
            // lower-right report illustration region, rather than covering art.
            let rect = ui::Rect::from_min_max(
                rect.min + ui::vec2(0.0, top),
                ui::pos2((rect.left() + 376.0).min(rect.right()), rect.bottom()),
            );
            controls_body(ui, rect);
            Some(rect)
        } else {
            // A chosen UI scale can leave less logical height than the fixed
            // report needs (640x480 at 2x is 320x240 points). The heading,
            // outcome and Round details link stay fixed; only the statistics
            // and continuation scroll, above the fixed status strip, and focus
            // reveals the focused control.
            let viewport = ui::Rect::from_min_max(
                rect.min + ui::vec2(0.0, 60.0),
                ui::pos2(
                    rect.right(),
                    (rect.bottom() - STATUS_HEIGHT).max(rect.top() + 61.0),
                ),
            );
            let mut body = ui.new_child(
                ui::UiBuilder::new()
                    .id_salt("results171-compact-body")
                    .max_rect(viewport),
            );
            body.set_clip_rect(viewport.intersect(ui.clip_rect()));
            ui::ScrollArea::vertical()
                .id_salt("results171-compact-report")
                .max_height(viewport.height())
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    let origin = ui.max_rect().min - ui::vec2(0.0, 60.0);
                    let width = (rect.width() - SCROLL_BAR_WIDTH).max(1.0);
                    statistics(ui, view, origin, width, &page, panel);
                    navigation(
                        ui,
                        origin + ui::vec2(0.0, top - navigation_height - 2.0),
                        width,
                        &mut page,
                        rect.width() < 594.0
                            || rect.height() < 321.0
                            || !super::awards::pictured(panel),
                        views::report(view, false).is_some(),
                        default_original_mode(view),
                    );
                    let continuation = ui::Rect::from_min_size(
                        origin + ui::vec2(0.0, top),
                        ui::vec2(width.min(376.0), CONTINUATION_HEIGHT),
                    );
                    let used = controls_body(ui, continuation);
                    let bottom = used.bottom().max(continuation.top()) + 4.0;
                    ui.set_min_size(ui::vec2(width, bottom - ui.max_rect().top()));
                });
            Some(ui::Rect::from_min_max(
                ui::pos2(rect.left(), viewport.bottom()),
                rect.max,
            ))
        }
    };
    ui.ctx()
        .data_mut(|data| data.insert_temp(ui::Id::new(PAGE_KEY), page));
    continuation
}

fn navigation(
    ui: &mut ui::Ui,
    origin: ui::Pos2,
    width: f32,
    page: &mut Page,
    compact_awards: bool,
    available: bool,
    entry_mode: u8,
) {
    let rect = ui::Rect::from_min_size(origin, ui::vec2(width, navigation_height(ui)));
    let mut tabs = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("results67-view-switching")
            .max_rect(rect),
    );
    tabs.set_clip_rect(rect.intersect(ui.clip_rect()));
    // These added view controls use the saved modern text size. The original
    // report labels and picture controls retain their source font profiles.
    let modern = ui.ctx().style();
    tabs.style_mut().text_styles = modern.text_styles.clone();
    tabs.style_mut().override_font_id = modern.override_font_id.clone();
    // These view tabs are a modern Results extension. Their selected white
    // text needs the accessible dark blue, independent of original bitmaps.
    tabs.visuals_mut().selection.bg_fill = ui::Color32::from_rgb(0, 70, 130);
    tabs.visuals_mut().selection.stroke.color = ui::Color32::WHITE;
    ui::ScrollArea::horizontal()
        .id_salt("results67-view-controls")
        .max_width(width)
        .show(&mut tabs, |ui| {
            let mut labels = vec!["Report", "End of round", "Game over", "Teams", "Worms"];
            if compact_awards {
                labels.extend(["Individual Awards", "Team Awards"]);
            }
            if page.view != ReportView::Summary {
                labels.extend(["Columns", "Series"]);
            }
            let font = ui
                .style()
                .override_font_id
                .clone()
                .unwrap_or_else(|| ui::TextStyle::Button.resolve(ui.style()));
            let intrinsic = labels
                .iter()
                .map(|label| {
                    ui.painter()
                        .layout_no_wrap((*label).to_owned(), font.clone(), ui::Color32::WHITE)
                        .size()
                        .x
                        + 2.0 * ui.spacing().button_padding.x
                        + 8.0
                })
                .sum::<f32>()
                + ui.spacing().item_spacing.x * labels.len().saturating_sub(1) as f32;
            // The scroll child owns the full row width. Otherwise buttons at
            // its right edge wrap vertically before scrolling can reveal them.
            ui.set_width(width.max(intrinsic));
            ui.horizontal(|ui| {
                for (mode, label) in [
                    (ReportView::Summary, "Report"),
                    (ReportView::Teams, "Teams"),
                    (ReportView::Worms, "Worms"),
                ] {
                    let response = ui.selectable_label(page.view == mode, label);
                    controls::focus(ui, &response);
                    if response.clicked() {
                        page.view = mode;
                        if mode == ReportView::Summary {
                            page.original_mode = entry_mode;
                        }
                    }
                }
                for (mode, label) in [(1, "End of round"), (2, "Game over")] {
                    let response = ui.selectable_label(
                        page.view == ReportView::Summary && page.original_mode == mode,
                        label,
                    );
                    controls::focus(ui, &response);
                    if response.clicked() {
                        page.original_mode = mode;
                        page.view = ReportView::Summary;
                        page.details = false;
                    }
                }
                if compact_awards {
                    for (mode, label) in [
                        (ReportView::IndividualAwards, "Individual Awards"),
                        (ReportView::TeamAwards, "Team Awards"),
                    ] {
                        let response = ui.add_enabled(available, ui::Button::new(label));
                        controls::focus(ui, &response);
                        if response.clicked() {
                            page.view = mode;
                            page.original_mode = if mode == ReportView::IndividualAwards {
                                3
                            } else {
                                4
                            };
                        }
                    }
                }
                if page.view != ReportView::Summary {
                    let columns = ui.button("Columns");
                    controls::focus(ui, &columns);
                    if columns.clicked() {
                        page.columns = (page.columns + 1) % 4;
                    }
                    let series = ui.selectable_label(page.accumulated, "Series");
                    controls::focus(ui, &series);
                    if series.clicked() {
                        page.accumulated = !page.accumulated;
                    }
                }
            });
        });
}

pub(super) fn select(ctx: &ui::Context, selected: ReportView) {
    let id = ui::Id::new(PAGE_KEY);
    if let Some(page) = ctx.data(|data| data.get_temp::<Page>(id)) {
        let mode = match selected {
            ReportView::IndividualAwards => 3,
            ReportView::TeamAwards => 4,
            _ => page.original_mode.min(2),
        };
        if select_original(ctx, page.owner, mode)
            && let Some(mut page) = ctx.data(|data| data.get_temp::<Page>(id))
        {
            page.view = selected;
            ctx.data_mut(|data| data.insert_temp(id, page));
        }
    }
}

/// Four retained frontend modes belong to the current immutable Results owner.
/// A stale dialog event cannot replace another match's page.
pub(super) fn select_original(ctx: &ui::Context, owner: ResultsOwner, mode: u8) -> bool {
    let id = ui::Id::new(PAGE_KEY);
    let Some(mut page) = ctx
        .data(|data| data.get_temp::<Page>(id))
        .filter(|page| page.owner == owner && (1..=4).contains(&mode))
    else {
        return false;
    };
    page.original_mode = mode;
    page.view = match mode {
        3 => ReportView::IndividualAwards,
        4 => ReportView::TeamAwards,
        _ => ReportView::Summary,
    };
    page.details = false;
    ctx.data_mut(|data| data.insert_temp(id, page));
    true
}

pub(super) fn heading_for_owner(
    ctx: &ui::Context,
    view: &ResultsView<'_>,
    panel: Option<&crate::desktop::frontend_ui::MenuPanel>,
) -> (String, String, String) {
    let mode = ctx
        .data(|data| data.get_temp::<Page>(ui::Id::new(PAGE_KEY)))
        .filter(|page| page.owner == view.owner)
        .map(|page| page.original_mode);
    match mode {
        Some(mode) => views::heading_for_mode(view, panel, mode),
        None => views::heading(view, panel),
    }
}

/// Optional details reuse the original owners. Where the fixed report fits, this
/// is the only scrollable region; it never opens automatically on entry, retry
/// or focus restoration.
pub(in crate::desktop) fn results_details(
    ui: &mut ui::Ui,
    owner: ResultsOwner,
    contents: impl FnOnce(&mut ui::Ui),
) {
    let body = ui
        .ctx()
        .data(|data| data.get_temp::<Page>(ui::Id::new(PAGE_KEY)))
        .filter(|page| page.owner == owner && page.details)
        .and_then(|page| page.body);
    let Some(rect) = body else {
        return;
    };
    let mut child = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("results171-details-body")
            .max_rect(rect),
    );
    controls::classic_style(&mut child);
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    ui::ScrollArea::vertical()
        .id_salt("results171-selected-details")
        .max_height(rect.height())
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            typography::diagnostic_status(ui);
            contents(ui);
        });
}
