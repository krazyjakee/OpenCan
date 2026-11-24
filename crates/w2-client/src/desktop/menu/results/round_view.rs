//! Round results report card: outcome, summary and team standings.

use super::*;

/// The battle's report: outcome, summary and each team's standing.
pub(super) fn round_report(
    kit: &mut Kit,
    rect: Rect,
    kicker: &str,
    heading: &str,
    summary: &str,
    rows: &[Standing],
    series: Option<&str>,
) {
    let rem = kit.rem;
    let painter = kit.painter();
    let pad = vec2(1.6 * rem, 1.4 * rem);
    let inner_width = rect.width() - 2.0 * pad.x;
    let gap = 0.6 * rem;
    let row_height = 2.4 * rem;
    let summary_height = text_height(&painter, summary, 0.9 * rem, inner_width);
    let height = 2.0 * pad.y
        + 1.1 * rem
        + gap
        + 3.0 * rem
        + gap
        + summary_height
        + gap
        + 1.2 * rem
        + row_height * rows.len() as f32
        + series.map_or(0.0, |_| gap + 1.6 * rem);
    let panel = Rect::from_min_size(rect.min, vec2(rect.width(), height.min(rect.height())));
    kit.paper(panel, 1.2 * rem, 47);
    let inner = panel.shrink2(pad);
    let painter = painter.with_clip_rect(panel);
    let mut y = inner.top();
    kit.kicker(pos2(inner.left(), y), kicker, theme::CRIMSON_DEEP);
    y += 1.1 * rem + gap;
    let heading_rect = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 3.0 * rem));
    title_line(&painter, heading_rect, 0.0, heading, 2.6 * rem);
    kit.describe(
        Id::new("menu-results-outcome"),
        heading_rect,
        ui::WidgetType::Label,
        heading,
        true,
    );
    y += 3.0 * rem + gap;
    if !summary.is_empty() {
        theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner_width,
            summary,
            0.9 * rem,
            theme::INK_SOFT,
        );
    }
    y += summary_height + gap;

    let has_wins = rows.iter().any(|row| row.wins.is_some());
    let wins_right = inner.right();
    let health_right = if has_wins {
        inner.right() - 5.5 * rem
    } else {
        inner.right()
    };
    let name_left = inner.left() + 1.4 * rem;
    // Right-aligned column captions, measured as `kicker` spaces them.
    let header = |text: &str, right: f32| {
        let spaced: String = text
            .to_uppercase()
            .chars()
            .flat_map(|c| [c, '\u{200a}'])
            .collect();
        let size = theme::measure(
            painter.ctx(),
            &spaced,
            0.72 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        pos2(right - size.x - 0.4 * rem, y)
    };
    kit.kicker(pos2(name_left, y), "Team", theme::INK_SOFT);
    kit.kicker(header("Health", health_right), "Health", theme::INK_SOFT);
    if has_wins {
        kit.kicker(header("Wins", wins_right), "Wins", theme::INK_SOFT);
    }
    y += 1.2 * rem;
    for (index, row) in rows.iter().enumerate() {
        let bounds = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, row_height));
        if row.winner {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::GOLD, 0.45)),
            );
        } else if index % 2 == 1 {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::PAPER_DEEP, 0.35)),
            );
        }
        let chip = Rect::from_center_size(
            pos2(inner.left() + 0.6 * rem, bounds.center().y),
            vec2(0.5 * rem, 1.4 * rem),
        );
        theme::rounded(
            &painter,
            chip,
            0.25 * rem,
            Fill::Solid(theme::TEAM_COLOURS[index % theme::TEAM_COLOURS.len()]),
        );
        let name = if row.winner {
            format!("{}  ★", row.name)
        } else {
            row.name.clone()
        };
        theme::text_in(
            &painter.with_clip_rect(Rect::from_min_max(
                pos2(name_left, bounds.top()),
                pos2(health_right - 4.5 * rem, bounds.bottom()),
            )),
            Rect::from_min_max(pos2(name_left, bounds.top()), bounds.max),
            vec2(0.0, 0.5),
            &name,
            1.05 * rem,
            TextStyle::DisplayPlain(theme::INK),
        );
        let cell = |right: f32| {
            Rect::from_min_max(
                pos2(right - 4.5 * rem, bounds.top()),
                pos2(right - 0.4 * rem, bounds.bottom()),
            )
        };
        theme::text_in(
            &painter,
            cell(health_right),
            vec2(1.0, 0.5),
            &row.health.to_string(),
            1.0 * rem,
            TextStyle::Plain(theme::INK),
        );
        if has_wins {
            theme::text_in(
                &painter,
                cell(wins_right),
                vec2(1.0, 0.5),
                &row.wins
                    .map_or_else(|| "—".to_owned(), |wins| wins.to_string()),
                1.15 * rem,
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
            );
        }
        let mut label = format!("{}, health {}", row.name, row.health);
        if let Some(wins) = row.wins {
            label.push_str(&format!(", {wins} round wins"));
        }
        if row.winner {
            label.push_str(", winner");
        }
        kit.describe(
            Id::new(("menu-results-team", index)),
            bounds,
            ui::WidgetType::Label,
            &label,
            true,
        );
        y += row_height;
    }
    if let Some(series) = series {
        y += gap;
        theme::text_in(
            &painter,
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 1.6 * rem)),
            vec2(0.0, 0.5),
            series,
            1.0 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
    }
}
