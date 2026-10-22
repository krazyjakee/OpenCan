//! Statistics: the original ranking table over the teams' stored history.

use super::*;
use crate::desktop::team_editor::rankings::history_text;
use focus::Kind;

impl DesktopShell {
    /// The ranking modal. Returns true when it asks to close.
    pub(super) fn teams_statistics(&mut self, kit: &mut Kit, screen: Rect) -> bool {
        let rem = kit.rem;
        let opened = self.menu.teams.modal_opened;
        let inner = kit.modal_box(
            screen,
            vec2(60.0 * rem, 42.0 * rem),
            "Statistics",
            None,
            opened,
        );
        let sort = self.menu.teams.sort;
        // Rows in the original 46ad69 order for the chosen column; values are
        // the stored words, with "." for an unplayed zero as the original.
        let rows: Vec<(u64, String, bool, Vec<String>)> = self
            .menu_team_library()
            .ranked_teams(sort)
            .into_iter()
            .map(|team| {
                let record = team.record();
                let history = team.competition_history();
                (
                    team.id(),
                    display_narrow(record.team_name().unwrap_or(record.team_name_window())),
                    record.cpu_raw() != 0,
                    history
                        .columns()
                        .iter()
                        .map(|value| history_text(*value, history.played))
                        .collect(),
                )
            })
            .collect();
        let columns = &TeamRankingColumn::ALL[1..];
        let name_width = inner.width() * 0.3;
        let cell = (inner.width() - name_width) / columns.len() as f32;
        let sort_rect =
            Rect::from_min_size(inner.min, vec2(inner.width().min(26.0 * rem), 2.8 * rem));
        let header_top = sort_rect.bottom() + 0.9 * rem;
        let header = Rect::from_min_size(
            pos2(inner.left(), header_top),
            vec2(inner.width(), 1.6 * rem),
        );
        let close_rect = Rect::from_center_size(
            pos2(inner.center().x, inner.bottom() - 1.4 * rem),
            vec2(9.0 * rem, 2.8 * rem),
        );
        let body = Rect::from_min_max(
            pos2(inner.left(), header.bottom() + 0.2 * rem),
            pos2(inner.right(), close_rect.top() - 0.8 * rem),
        );
        let row_height = 2.1 * rem;
        let content = rows.len() as f32 * row_height;
        let max_scroll = (content - body.height()).max(0.0);
        let state = &mut self.menu.teams;
        if kit
            .ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| body.contains(pos))
        {
            state.stats_scroll -= kit.ui.input(|input| input.raw_scroll_delta.y);
        }
        let focused_row = rows
            .iter()
            .position(|row| kit.nav.focused() == Some(row_id(row.0)));
        if let Some(index) = focused_row
            && kit.nav.focused() != state.last_focus
        {
            let top = index as f32 * row_height;
            state.stats_scroll = reveal(state.stats_scroll, top, top + row_height, body.height());
        }
        state.last_focus = kit.nav.focused();
        state.stats_scroll = state.stats_scroll.clamp(0.0, max_scroll);
        let scroll = state.stats_scroll;
        let (step, close) = chrome::scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-teams-sort"));
            let step = kit.stepper(
                Id::new("menu-teams-sort"),
                sort_rect,
                "Sort by",
                sort.label(),
                true,
            );
            let painter = kit.painter();
            let caption = |rect: Rect, text: &str, align: f32| {
                theme::text_in(
                    &painter,
                    rect,
                    vec2(align, 0.5),
                    text,
                    0.78 * rem,
                    TextStyle::DisplayPlain(theme::INK_SOFT),
                );
            };
            caption(
                Rect::from_min_size(
                    header.min + vec2(0.6 * rem, 0.0),
                    vec2(name_width, header.height()),
                ),
                TeamRankingColumn::Name.label(),
                0.0,
            );
            for (index, column) in columns.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2(
                        header.left() + name_width + index as f32 * cell,
                        header.top(),
                    ),
                    vec2(cell, header.height()),
                );
                let label = column.label();
                if *column == sort {
                    theme::rounded(
                        &painter,
                        rect.shrink(1.0),
                        0.4 * rem,
                        Fill::Solid(theme::ink(0.1)),
                    );
                }
                caption(rect, label, 0.5);
            }
            painter.line_segment(
                [header.left_bottom(), header.right_bottom()],
                ui::Stroke::new(2.0, theme::DIVIDER),
            );
            parts::clipped(kit, body, |kit| {
                if rows.is_empty() {
                    let painter = kit.painter();
                    theme::text_in(
                        &painter,
                        body,
                        vec2(0.5, 0.2),
                        "No teams yet.",
                        1.0 * rem,
                        TextStyle::Plain(theme::INK_SOFT),
                    );
                }
                for (index, (id, name, cpu, values)) in rows.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        pos2(body.left(), body.top() + index as f32 * row_height - scroll),
                        vec2(body.width(), row_height),
                    );
                    let item = row_id(*id);
                    let described = format!(
                        "{name}: {}",
                        columns
                            .iter()
                            .zip(values)
                            .map(|(column, value)| format!("{} {value}", column.label()))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    let state = kit.item(item, rect, Kind::Button, true);
                    kit.describe(item, rect, ui::WidgetType::Label, &described, true);
                    let painter = kit.painter();
                    if state.focused {
                        theme::rounded(
                            &painter,
                            rect.shrink(1.0),
                            0.5 * rem,
                            Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                        );
                        theme::stroke_outline(
                            &painter,
                            &theme::rounded_outline(rect.shrink(1.0), 0.5 * rem),
                            2.0,
                            theme::CRIMSON,
                        );
                    }
                    painter.line_segment(
                        [rect.left_bottom(), rect.right_bottom()],
                        ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.7)),
                    );
                    let name_rect = Rect::from_min_size(
                        rect.min + vec2(0.6 * rem, 0.0),
                        vec2(name_width - 0.8 * rem, rect.height()),
                    );
                    let size = theme::fit_size(
                        painter.ctx(),
                        name,
                        0.95 * rem,
                        name_rect.width() - if *cpu { 2.6 * rem } else { 0.0 },
                        TextStyle::DisplayPlain(theme::INK),
                    );
                    let drawn = theme::text_in(
                        &painter,
                        name_rect,
                        vec2(0.0, 0.5),
                        name,
                        size,
                        TextStyle::DisplayPlain(theme::INK),
                    );
                    if *cpu {
                        theme::text_in(
                            &painter,
                            Rect::from_min_max(
                                pos2(drawn.right() + 0.4 * rem, rect.top()),
                                rect.max,
                            ),
                            vec2(0.0, 0.5),
                            "CPU",
                            0.65 * rem,
                            TextStyle::Plain(theme::INK_SOFT),
                        );
                    }
                    for (column, value) in values.iter().enumerate() {
                        let cell_rect = Rect::from_min_size(
                            pos2(rect.left() + name_width + column as f32 * cell, rect.top()),
                            vec2(cell, rect.height()),
                        );
                        theme::text_in(
                            &painter,
                            cell_rect,
                            vec2(0.5, 0.5),
                            value,
                            0.9 * rem,
                            TextStyle::Plain(theme::INK),
                        );
                    }
                }
            });
            let close = kit.button(
                Id::new("menu-teams-stats-close"),
                close_rect,
                "Close",
                ButtonStyle::Primary,
                true,
            );
            (step, close.activated)
        });
        if step != 0 {
            let all = TeamRankingColumn::ALL;
            let at = all.iter().position(|column| *column == sort).unwrap_or(0) as i32;
            self.menu.teams.sort = all[(at + step).rem_euclid(all.len() as i32) as usize];
            self.menu.teams.stats_scroll = 0.0;
        }
        close
    }
}

fn row_id(team: u64) -> Id {
    Id::new(("menu-teams-stat-row", team))
}
