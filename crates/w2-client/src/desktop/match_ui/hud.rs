use super::layout::MatchLayout;
use w2_app::TeamId;
use w2_ui::{self as ui, Color32, FontId, Painter, Rect, Sense, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindDirection {
    Left,
    Calm,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudTeamRow {
    pub(crate) id: TeamId,
    pub(crate) name: String,
    pub(crate) raw_name: Vec<u8>,
    ///427e70 uses actual raw team+8 for the team-name text cache too.
    pub(crate) text_selector: u8,
    pub(crate) health: i32,
    /// Actual4279f0 committed interpolated16.16 fraction. Never recomputed here.
    pub(crate) displayed_fraction: i32,
    /// Existing checked font palette supplies a colour only if monochrome.
    pub(crate) ink: Option<[u8; 3]>,
    /// Retained427e70 16.16 row-pitch offset from the stack bottom, including
    /// a swap's arc and an eliminated row's fall.
    pub(crate) placement: [i32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudFrame {
    pub(crate) teams: Vec<HudTeamRow>,
    pub(crate) clock: Option<i32>,
    ///The existing committed attribution owner, cleared at final settlement.
    ///This is neither rotation history nor the currently enabled input owner.
    pub(crate) clock_team: Option<u8>,
    pub(crate) clock_state: super::ClockState,
    pub(crate) round_ms: Option<i32>,
    pub(crate) wind: WindDirection,
    pub(crate) sudden_death: bool,
}

/// Paint one immutable snapshot over the SAME normal world viewport. The
/// Team-name roles use the same proved original byte glyphs as actor labels.
/// Other role fonts and the compositor coordinate/cache contract remain open.
///The normal root supplies its retained device palette observation. This
///contains no timer, health interpolation, authoritative state or new clock.
pub(crate) struct HudPresentation<'a> {
    pub(crate) clock_visibility: i32,
    pub(crate) palette_key: [i32; 2],
    pub(crate) colour: &'a dyn Fn([u8; 3]) -> [u8; 3],
}

pub(crate) fn paint_hud_at<'a>(
    ui: &ui::Ui,
    viewport: Rect,
    frame: &HudFrame,
    presentation: HudPresentation<'_>,
    font: impl Fn(u8) -> Option<&'a super::BitmapFont>,
    wind_snapshot: super::WindGaugeSnapshot,
    art: &super::MatchUiArt,
) {
    if !viewport.is_positive() {
        return;
    }
    let layout = MatchLayout::new(viewport);
    let painter = ui
        .painter()
        .with_clip_rect(viewport.intersect(ui.clip_rect()));
    let mapped = |colour: Color32| {
        let [r, g, b, alpha] = colour.to_srgba_unmultiplied();
        let [r, g, b] = (presentation.colour)([r, g, b]);
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    };
    let clock_visibility = presentation.clock_visibility;
    let white = mapped(Color32::WHITE);
    let colour =
        |ink: Option<[u8; 3]>| ink.map_or(white, |[r, g, b]| mapped(Color32::from_rgb(r, g, b)));
    //Queued Root captions and TEAM A8 banners are painted only at their
    //actual sorted admissions. Technical phase strings stay outside this canvas.
    if let Some(ms) = frame.clock {
        let rect = layout.clock_at(clock_visibility);
        if let Some(team) = frame.clock_team {
            super::clock::paint_background_with_colours(
                &painter,
                rect.min,
                layout.source_scale(),
                team,
                presentation.colour,
            );
        }
        let seconds = super::clock::text(ms);
        let original = super::clock::paint_text_with_colours(
            &painter,
            frame.clock_state,
            rect.center()
                + ui::vec2(0.0, if frame.round_ms.is_some() { -5.0 } else { 1.0 })
                    * layout.source_scale(),
            layout.source_scale(),
            art,
            presentation.colour,
        );
        let label = format!("Turn time remaining: {ms} milliseconds");
        let semantic_bounds = if rect.intersects(viewport) {
            rect.intersect(viewport)
        } else {
            viewport
        };
        let response = ui.interact(
            semantic_bounds,
            ui.id().with(("match-baseline", "turn-clock")),
            Sense::hover(),
        );
        response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &label));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(label.clone());
            node.set_value(seconds.clone());
        });
        if let Err(reason) = original {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_description(reason.clone()));
        }
        response.on_hover_text(label);
    }

    // Rows follow the retained root order, including their source identities.
    for (row, team) in frame.teams.iter().take(6).enumerate() {
        let name = layout.team_name(team.placement);
        let bar = layout.team_bar(team.placement);
        // A row falling out past the screen edge leaves no semantic node.
        if !name.union(bar).intersects(viewport) {
            continue;
        }
        let ink = colour(team.ink);
        // Only the host-font fallback is clipped to the badge. The original
        // cached label carries its own grey frame, which the clip would cut.
        let name_painter = painter.with_clip_rect(name.shrink(2.0 * layout.scale));
        let original_drawn = font(team.text_selector).is_some_and(|font| {
            let colours: Vec<_> = font
                .colours()
                .iter()
                .copied()
                .map(presentation.colour)
                .collect();
            font.paint_cached_with_colours(
                &painter,
                team.text_selector,
                &team.raw_name,
                name.center(),
                layout.source_scale(),
                (
                    super::TextCacheStyle {
                        limits: [256, 15],
                        background: Some(mapped(super::palette::BACKGROUND)),
                        border: Some(mapped(super::palette::BORDER)),
                    },
                    &colours,
                ),
            )
            .is_ok()
        });
        if !original_drawn {
            badge(&painter, name, white, layout.scale);
            fallback_name(
                &name_painter,
                name_painter.clip_rect(),
                &team.name,
                23.0 * layout.scale,
                ink,
            );
        }
        //427e70 changes source width, not a percentage of a fixed host badge.
        //The exact427d20 corner/frame raster is now shared by normal drawing.
        //448bb0 supplies actual style7 grey, style8 black and team1..6 RGB.
        //The unproved flash predicate is not inferred from health or turn state.
        let fill = team
            .text_selector
            .checked_sub(8)
            .and_then(super::palette::team)
            .map(mapped)
            .unwrap_or(white);
        let bar = super::health_bar::paint(
            &painter,
            bar.min,
            layout.source_scale(),
            team.displayed_fraction,
            fill,
            mapped(super::palette::BORDER),
            mapped(super::palette::BACKGROUND),
        )
        .unwrap_or(bar);
        semantic(
            ui,
            name.union(bar),
            ("team-health", team.id),
            &format!("Team {}: {}; health {}", row + 1, team.name, team.health),
        );
    }

    let (wind, diagnostic) = super::wind::paint_with_colours(
        &painter,
        layout,
        wind_snapshot,
        art,
        presentation.palette_key,
        presentation.colour,
    );
    let response = ui.interact(
        wind,
        ui.id().with(("match-baseline", "wind")),
        Sense::hover(),
    );
    response.widget_info(|| {
        ui::WidgetInfo::labeled(
            ui::WidgetType::Label,
            true,
            format!("Wind: {:?}", frame.wind),
        )
    });
    let description = format!(
        "Observed scene wind: {}; phase {}; visibility {}. Original source stripes, recovered RGB roles and saved receiver-prefix placement; later native bitmap flags and clipping remain unproved.{}",
        wind_snapshot.current_wind,
        wind_snapshot.drift_phase,
        wind_snapshot.wind_visibility,
        diagnostic.map_or(String::new(), |reason| format!(" {reason}"))
    );
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description.clone())
    });
    response.on_hover_text(description);
    if let Some(ms) = frame.round_ms {
        let rect = layout.clock_at(clock_visibility);
        let round = Rect::from_center_size(
            rect.center() + ui::vec2(0.0, 10.0 * layout.source_scale()),
            ui::vec2(rect.width(), 16.0 * layout.scale),
        );
        let seconds = super::clock::round_text(ms);
        let original = super::clock::paint_round_text_with_colours(
            &painter,
            frame.clock_state,
            ms,
            round.center(),
            layout.source_scale(),
            &font,
            presentation.colour,
        );
        let label = format!("Round time remaining: {ms} milliseconds");
        let semantic_bounds = if round.intersects(viewport) {
            round.intersect(viewport)
        } else {
            viewport
        };
        let response = ui.interact(
            semantic_bounds,
            ui.id().with(("match-baseline", "round-clock")),
            Sense::hover(),
        );
        response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &label));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(label.clone());
            node.set_value(seconds.clone());
            node.set_description("Actual round timer; original signed %02d:%02d bitmap row.");
        });
        if let Err(reason) = original {
            super::record_announcement_diagnostic(ui.ctx(), &reason);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(format!("Actual round timer: {reason}"));
            });
        }
        response.on_hover_text(label);
    }
    if frame.sudden_death {
        semantic(ui, viewport, "round-status", "Sudden death");
    }
}

fn badge(painter: &Painter, rect: Rect, border: Color32, scale: f32) {
    painter.rect_filled(rect, 0.0, Color32::BLACK);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(scale.max(1.0), border),
        StrokeKind::Inside,
    );
}

fn fallback_name(painter: &Painter, bounds: Rect, name: &str, mut size: f32, ink: Color32) {
    // Host font line metrics need not match the original 15-pixel cache.
    // Fit both the line box and glyph ink before centring inside its border.
    for _ in 0..8 {
        let galley = painter.layout_no_wrap(name.to_owned(), FontId::proportional(size), ink);
        let measured = ui::TextShape {
            pos: ui::Pos2::ZERO,
            galley: galley.clone(),
            fallback_color: ink,
            foreground_override: None,
        }
        .visual_bounding_rect();
        let fit = (bounds.width() / measured.width()).min(bounds.height() / measured.height());
        if fit >= 1.0 {
            painter.galley(bounds.center() - measured.center().to_vec2(), galley, ink);
            return;
        }
        size *= fit.min(0.95);
    }
}

fn semantic(ui: &ui::Ui, rect: Rect, key: impl std::hash::Hash + std::fmt::Debug, label: &str) {
    let response = ui.interact(rect, ui.id().with(("match-baseline", key)), Sense::hover());
    response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, label));
    response.on_hover_text(label);
}
