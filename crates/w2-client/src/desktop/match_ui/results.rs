//! Results information hierarchy measured from the retained original report.
//! The ordinary owner still supplies the winner and its failure-safe rematch.
use crate::desktop::frontend_ui::{MenuPanel, controls as frontend_controls};
use w2_ui as ui;
mod awards;
mod continuation;
mod controls;
pub(in crate::desktop) use continuation::{BetweenRoundView, take_cue as take_between_round_cue};
mod report;
mod state;
mod typography;
pub(in crate::desktop) use controls::{
    ResultsCommand, ResultsOwner, ResultsRequest, ResultsView, finish_results_request,
    rematch_seed, request_results, results_controls, results_progress,
};
pub(in crate::desktop) use report::results_details;

/// The original report is a638x431 client region, centered on the match-sized
/// surround. Prepared227 artwork tiles that surrounding viewport at the same
/// source-pixel scale; absent artwork keeps the black fallback. Reuse it from
/// the frontend owner; never start a second loader or embed original pixels.
pub(in crate::desktop) fn results_panel(
    ui: &mut ui::Ui,
    panel: Option<&MenuPanel>,
    navigation_enabled: bool,
    restore_navigation: bool,
    summary: &str,
    awards_available: bool,
    contents: impl FnOnce(&mut ui::Ui),
) -> bool {
    // One finite report, not a child of a scrolling page. UI scale is owned by
    // the desktop context; retain the638x431 source canvas whenever it fits.
    let size = ui::vec2(
        ui.clip_rect().width().clamp(220.0, 638.0),
        ui.clip_rect().height().clamp(180.0, 431.0),
    );
    // Allocate the finite visible surround so preceding content cannot displace
    // the parchment or its speech footer below the viewport.
    let extent = ui::vec2(
        ui.available_width().max(size.x),
        ui.clip_rect().height().max(size.y),
    );
    let (space, _) = ui.allocate_exact_size(extent, ui::Sense::hover());
    let origin = (space.center() - size / 2.0).floor();
    let rect = ui::Rect::from_min_size(origin, size);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    ui.painter().rect_filled(space, 0.0, ui::Color32::BLACK);
    if let Some(panel) = panel {
        panel.paint_background(
            &ui.painter().with_clip_rect(space.intersect(ui.clip_rect())),
            227,
            origin,
        );
    }
    let report = ui.interact(
        rect,
        ui.id().with("results171-report-bounds"),
        ui::Sense::hover(),
    );
    report.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Results report"));
    ui.ctx().accesskit_node_builder(report.id, |node| {
        node.set_label("Results report");
        node.set_description("Completed round summary, statistics and continuation controls.");
    });

    if let Some(texture) = panel.and_then(|panel| panel.original_texture(227)) {
        painter.image(
            texture.id(),
            ui::Rect::from_min_size(origin - ui::vec2(0.0, 23.0), texture.size_vec2()),
            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            ui::Color32::WHITE,
        );
    } else {
        // Readable fallback has no claim to the original artwork/visual parity.
        painter.rect_filled(rect, 0.0, ui::Color32::from_gray(240));
    }
    // Cached original pixels bind250 to the static battle panel at+[4,5].
    // Its faded labels belong to the artwork, not this match's actor state.
    if let Some(texture) = panel.and_then(|panel| panel.original_texture(250)) {
        painter.image(
            texture.id(),
            ui::Rect::from_min_size(origin + ui::vec2(4.0, 5.0), texture.size_vec2()),
            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            ui::Color32::WHITE,
        );
    } else {
        let missing =
            ui::Rect::from_min_size(origin + ui::vec2(410.0, 238.0), ui::vec2(200.0, 20.0));
        painter.text(
            missing.center(),
            ui::Align2::CENTER_CENTER,
            "Report illustrations unavailable",
            ui::FontId::proportional(11.0),
            ui::Color32::BLACK,
        );
        let response = ui.interact(
            missing,
            ui.id().with("results171-missing-art"),
            ui::Sense::hover(),
        );
        response.widget_info(|| {
            ui::WidgetInfo::labeled(
                ui::WidgetType::Label,
                true,
                "Report illustrations unavailable",
            )
        });
    }
    // Award navigation reads retained observations and never dispatches a
    // gameplay/rematch command.
    // Preserve source-size picture buttons only when the complete original
    // report fits. Compact reports put the same actions in their scrollable
    // navigation row instead of leaving clipped focus targets offscreen.
    if size.x >= 638.0 && size.y >= 431.0 && awards::pictured(panel) {
        awards::paint(ui, panel, origin, rect, awards_available);
    }
    let header = ui::Rect::from_min_size(origin + ui::vec2(5.0, 3.0), ui::vec2(95.0, 20.0));
    painter.rect_filled(header, 0.0, ui::Color32::WHITE);
    painter.text(
        header.center(),
        ui::Align2::CENTER_CENTER,
        "Game statistics",
        ui::FontId::proportional(11.0),
        ui::Color32::BLACK,
    );
    // Existing original451/452 arrow, already prepared by the sole frontend
    // resource owner. The saved Results title strip clips its25px bitmap to
    //20px; do not scale/recolour it or create another texture/loader.
    let back = panel
        .filter(|panel| has_back_art(panel))
        .map(|panel| {
            let clip = ui::Rect::from_min_size(
                origin + ui::vec2(size.x - 84.0, 0.0),
                ui::vec2(80.0, 20.0),
            );
            let mut navigation = ui.new_child(
                ui::UiBuilder::new()
                    .id_salt("original-results-navigation")
                    .max_rect(clip),
            );
            navigation.set_clip_rect(clip.intersect(ui.clip_rect()));
            frontend_controls::bitmap_button_with_ink(
                &mut navigation,
                panel,
                (
                    clip,
                    ui::Rect::from_min_size(clip.min, ui::vec2(80.0, 25.0)),
                ),
                [451, 452, 451],
                "Back to setup",
                navigation_enabled,
                restore_navigation,
            )
            .clicked()
        })
        .unwrap_or_else(|| {
            let back = ui::Rect::from_min_size(
                origin + ui::vec2(size.x - 104.0, 0.0),
                ui::vec2(100.0, 20.0),
            );
            frontend_controls::button(
                ui,
                back,
                "results171-readable-back",
                "Back to setup",
                navigation_enabled,
                restore_navigation,
            )
            .clicked()
        });
    let body = ui::Rect::from_min_size(
        origin + ui::vec2(22.0, 36.0),
        ui::vec2(size.x - 44.0, size.y - 110.0),
    );
    let mut child = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("original-results-report")
            .max_rect(body)
            .layout(ui::Layout::top_down(ui::Align::Min)),
    );
    child.visuals_mut().override_text_color = Some(ui::Color32::BLACK);
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    contents(&mut child);
    let speech_x = 119.0_f32.min(size.x * 0.2);
    let speech = ui::Rect::from_min_size(
        origin + ui::vec2(speech_x, size.y - 54.0),
        ui::vec2((size.x - speech_x - 32.0).min(487.0), 44.0),
    );
    //The saved capture's "Start the game." is retained frontend commentary,
    //not a terminal producer. Until that role is bound, expose the actual
    //authoritative result summary in its readable fallback, never a fake cue.
    let summary = state::bounded_message(summary);
    painter
        .with_clip_rect(speech.intersect(painter.clip_rect()))
        .text(
            speech.center(),
            ui::Align2::CENTER_CENTER,
            &summary,
            ui::FontId::proportional(14.0),
            ui::Color32::BLACK,
        );
    let summary_response = ui.interact(
        speech,
        ui.id().with("actual-results-summary"),
        ui::Sense::hover(),
    );
    summary_response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &summary));
    ui.ctx()
        .accesskit_node_builder(summary_response.id, |node| {
            node.set_label("Results summary");
            node.set_value(summary.clone());
            node.set_description("Outcome reported by the completed match.");
        });
    back
}

pub(super) fn has_back_art(panel: &MenuPanel) -> bool {
    [451, 452]
        .into_iter()
        .all(|id| panel.original_texture(id).is_some())
}

pub(in crate::desktop) fn results_heading(
    ui: &mut ui::Ui,
    view: &ResultsView<'_>,
    panel: Option<&MenuPanel>,
) {
    let origin = ui.max_rect().min;
    let width = ui.max_rect().width();
    let (title_text, outcome, accessible) = report::heading_for_owner(ui.ctx(), view, panel);
    let title = typography::label_at(
        ui,
        typography::Role::Heading,
        ui::Rect::from_min_size(origin, ui::vec2(width, 40.0)),
        &title_text,
        ui::Color32::RED,
    );
    ui.ctx()
        .accesskit_node_builder(title.id, |node| node.set_label("Match results"));
    let heading = typography::label_at(
        ui,
        typography::Role::Outcome,
        ui::Rect::from_min_size(origin + ui::vec2(0.0, 37.0), ui::vec2(width, 22.0)),
        &outcome,
        ui::Color32::RED,
    );
    ui.ctx().accesskit_node_builder(heading.id, |node| {
        node.set_label(accessible);
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    // The compact report separately projects accepted health/accounting rows.
}
