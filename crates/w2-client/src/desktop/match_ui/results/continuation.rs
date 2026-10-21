//! Original295 between-round roster and landscape page, borrowing one result owner.
use super::{
    ResultsCommand, ResultsOwner, ResultsRequest,
    controls::{ResultsView, disabled_reason},
    state::{Focus, Phase, State},
};
use crate::desktop::frontend_ui::{MenuPanel, controls, dialog_geometry};
use w2_app::TeamId;
use w2_ui as ui;

#[derive(Clone, Copy)]
pub(in crate::desktop) struct BetweenRoundView<'a> {
    pub terrain: Option<&'a ui::TextureHandle>,
    pub cpu_words: [Option<(TeamId, i32)>; 6],
}
const CUE_KEY: &str = "original295-control-cue";
pub(in crate::desktop) fn take_cue(ctx: &ui::Context, owner: ResultsOwner) -> Option<u32> {
    ctx.data_mut(|data| {
        let key = ui::Id::new(CUE_KEY);
        let cue = data.get_temp::<(ResultsOwner, u32)>(key);
        data.remove::<(ResultsOwner, u32)>(key);
        cue.filter(|(scope, _)| *scope == owner)
            .map(|(_, event)| event)
    })
}

pub(super) fn show(
    ui: &mut ui::Ui,
    panel: &MenuPanel,
    view: &ResultsView<'_>,
    state: &mut State,
) -> Option<ResultsRequest> {
    let presentation = view
        .continuation
        .as_ref()
        .expect("checked original295 projection");
    let mut request = None;
    let reason = disabled_reason(view, state);
    let enabled = reason.is_none() && !matches!(state.phase, Phase::Completed);
    let extent = ui
        .available_size()
        .min(ui.clip_rect().size())
        .max(ui::vec2(636.0, 431.0));
    ui::ScrollArea::both()
        .id_salt(("original295", view.owner.session, view.owner.report))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            controls::classic_style(ui);
            let size = ui::vec2(636.0, 431.0);
            let (space, _) = ui.allocate_exact_size(extent, ui::Sense::hover());
            let origin = (space.center() - size / 2.0).floor();
            let canvas = ui::Rect::from_min_size(origin, size);
            let page = ui.interact(canvas, ui.id().with("original295-page"), ui::Sense::hover());
            page.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::Image, true, "Between-round page")
            });
            ui.ctx().accesskit_node_builder(page.id, |node| {
                node.remove_action(ui::accesskit::Action::Focus);
                node.remove_action(ui::accesskit::Action::Click);
            });
            let layout = dialog_geometry::Layout::new(panel, 295, origin + ui::vec2(3.0, 25.0));
            layout.apply_font(ui);
            let painter = ui
                .painter()
                .with_clip_rect(canvas.intersect(ui.clip_rect()));
            painter.rect_filled(space, 0.0, ui::Color32::BLACK);
            panel.paint_background(&painter, 227, origin);
            if let Some(texture) = panel.original_texture(248) {
                //477f4e crops twenty source pixels before the page client.
                painter.image(
                    texture.id(),
                    ui::Rect::from_min_size(origin + ui::vec2(3.0, 25.0), ui::vec2(630.0, 340.0)),
                    ui::Rect::from_min_max(ui::pos2(0.0, 20.0 / 360.0), ui::pos2(1.0, 1.0)),
                    ui::Color32::WHITE,
                );
            } else {
                painter.rect_filled(canvas, 0.0, controls::GRAY);
            }
            let title = panel.original_string(100).unwrap_or("Between rounds");
            controls::label(
                ui,
                ui::Rect::from_min_size(origin + ui::vec2(4.0, 3.0), ui::vec2(220.0, 20.0)),
                title,
            );
            let statistics = controls::button(
                ui,
                ui::Rect::from_min_size(origin + ui::vec2(226.0, 2.0), ui::vec2(290.0, 22.0)),
                "original295-statistics",
                "Statistics and rematch options",
                !state.preparing(),
                false,
            );
            if statistics.clicked() {
                state.between_round = false;
                state.focus = None;
            }
            let back_bounds =
                ui::Rect::from_min_size(origin + ui::vec2(552.0, 0.0), ui::vec2(80.0, 25.0));
            let back = if panel.original_texture(451).is_some() {
                controls::bitmap_button(
                    ui,
                    panel,
                    back_bounds,
                    [451, 452, 451],
                    "Back to setup",
                    !state.preparing(),
                    false,
                )
            } else {
                controls::button(
                    ui,
                    back_bounds,
                    "original295-back",
                    "Back to setup",
                    !state.preparing(),
                    false,
                )
            };
            if back.clicked() {
                request =
                    state.request(ResultsCommand::BackToSetup, ui.ctx().cumulative_frame_nr());
            }
            let preview = layout.control(1207, [59, 23, 285, 103]);
            controls::bevel(
                ui.painter(),
                preview,
                true,
                Some(ui::Color32::from_rgb(0, 160, 240)),
            );
            if let Some(texture) = presentation.terrain {
                painter
                    .with_clip_rect(preview.intersect(ui.clip_rect()))
                    .image(
                        texture.id(),
                        preview.translate(ui::vec2(3.0, 3.0)),
                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                        ui::Color32::WHITE,
                    );
            }
            let preview_response = ui.interact(
                preview,
                ui.id().with("original295-landscape"),
                ui::Sense::hover(),
            );
            preview_response.widget_info(|| {
                ui::WidgetInfo::labeled(
                    ui::WidgetType::Image,
                    true,
                    if presentation.terrain.is_some() {
                        "Next round landscape"
                    } else {
                        "Next round landscape preview unavailable"
                    },
                )
            });
            ui.ctx()
                .accesskit_node_builder(preview_response.id, |node| {
                    node.remove_action(ui::accesskit::Action::Focus);
                    node.remove_action(ui::accesskit::Action::Click);
                });
            let roster = layout.control(1250, [26, 141, 287, 55]);
            controls::bevel(ui.painter(), roster, true, Some(ui::Color32::WHITE));
            controls::at(ui, roster.shrink(2.0), "original295-roster", |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let width = ui.available_width();
                let split = (width * 2.0 / 3.0).floor();
                let (header, _) = ui.allocate_exact_size(ui::vec2(width, 18.0), ui::Sense::hover());
                ui.painter().rect_filled(header, 0.0, controls::GRAY);
                controls::label(
                    ui,
                    ui::Rect::from_min_size(header.min, ui::vec2(split, 18.0)),
                    panel.original_string(150).unwrap_or("Team"),
                );
                controls::label(
                    ui,
                    ui::Rect::from_min_size(
                        header.min + ui::vec2(split, 0.0),
                        ui::vec2(width - split, 18.0),
                    ),
                    panel.original_string(296).unwrap_or("Victories"),
                );
                ui::ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
                    let mut rows = Vec::new();
                    for team in &view.hud.teams {
                        let wins = view
                            .series
                            .and_then(|s| s.progress())
                            .and_then(|p| p.iter().find(|r| r.team == team.id))
                            .map(|r| r.wins);
                        let value = wins
                            .map(|w| w.to_string())
                            .unwrap_or_else(|| "Unavailable".to_owned());
                        let (bounds, _) = ui.allocate_exact_size(
                            ui::vec2(ui.available_width(), 17.0),
                            ui::Sense::hover(),
                        );
                        let response =
                            ui.interact(bounds, ui.id().with(team.id), ui::Sense::click());
                        let selected = state.continuation_team == Some(team.id);
                        let palette = controls::classic_selection(ui);
                        if selected {
                            ui.painter().rect_filled(bounds, 0.0, palette.bg_fill);
                        }
                        let ink = if selected {
                            palette.stroke.color
                        } else {
                            ui::Color32::BLACK
                        };
                        let mut name_x = bounds.left() + 3.0;
                        if let Some((texture, frame)) = presentation
                            .cpu_words
                            .iter()
                            .flatten()
                            .find(|(id, _)| *id == team.id)
                            .and_then(|(_, cpu)| {
                                crate::desktop::team_editor::rankings::controller_icon(*cpu)
                            })
                            .and_then(|frame| {
                                panel
                                    .original_icon_texture(244)
                                    .map(|texture| (texture, frame))
                            })
                        {
                            ui.painter().image(
                                texture.id(),
                                ui::Rect::from_min_size(bounds.min, ui::vec2(32.0, 16.0)),
                                ui::Rect::from_min_max(
                                    ui::pos2(f32::from(frame) / 5.0, 0.0),
                                    ui::pos2(f32::from(frame + 1) / 5.0, 1.0),
                                ),
                                ui::Color32::WHITE,
                            );
                            name_x += 32.0;
                        }
                        let font = controls::font_roles::font_id();
                        let row_painter = ui
                            .painter()
                            .with_clip_rect(bounds.intersect(ui.clip_rect()));
                        row_painter.text(
                            ui::pos2(name_x, bounds.top()),
                            ui::Align2::LEFT_TOP,
                            &team.name,
                            font.clone(),
                            ink,
                        );
                        row_painter.text(
                            bounds.min + ui::vec2(split, 0.0),
                            ui::Align2::LEFT_TOP,
                            &value,
                            font,
                            ink,
                        );
                        response.widget_info(|| {
                            controls::selected_info(&team.name, &response, selected)
                        });
                        controls::selection_semantics(ui, &response, selected, false);
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_value(format!("Round victories: {value}"))
                        });
                        controls::focus(ui, &response);
                        layout.track(1250, &response);
                        if response.clicked() {
                            state.continuation_team = Some(team.id);
                        }
                        rows.push(response);
                    }
                    let _ = controls::list_navigation(ui, &rows);
                    controls::list_semantics(ui, "Between-round teams", &rows, false);
                });
            });
            let restore = matches!(
                state.focus,
                Some(Focus::Same | Focus::Original | Focus::Retry)
            );
            let go_bounds = layout.control(1066, [331, 141, 47, 55]);
            let go = if panel.original_texture(235).is_some() {
                controls::bitmap_button_with_ink(
                    ui,
                    panel,
                    (
                        go_bounds,
                        ui::Rect::from_min_size(go_bounds.min, ui::vec2(70.0, 88.0)),
                    ),
                    [235, 237, 236],
                    "Start next round",
                    enabled && request.is_none(),
                    restore,
                )
            } else {
                controls::button(
                    ui,
                    go_bounds,
                    "original295-go",
                    "Start next round",
                    enabled && request.is_none(),
                    restore,
                )
            };
            layout.track(1066, &go);
            layout.finish(ui);
            if restore && enabled {
                state.focus = None;
            }
            if let Some(event) = controls::control_press_cue(ui, &go, 1066) {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(ui::Id::new(CUE_KEY), (view.owner, event)));
            }
            controls::resource_hint(ui, &go, panel.original_string(267));
            if go.clicked() {
                request = state.request(
                    ResultsCommand::ContinueOriginal,
                    ui.ctx().cumulative_frame_nr(),
                );
            }
            let message = if let Phase::Failed { message, .. } | Phase::FailedOriginal { message } =
                &state.phase
            {
                message.as_str()
            } else {
                reason.unwrap_or(view.message)
            };
            let fallback = if message.is_empty() {
                panel.original_string(267).unwrap_or(
                    "Continue the retained series with the original next-round seed policy.",
                )
            } else {
                message
            };
            controls::hint_status_at(
                ui,
                ui::Rect::from_min_size(origin + ui::vec2(119.0, 376.0), ui::vec2(487.0, 46.0)),
                "original295-status",
                fallback,
                ui::FontId::proportional(13.0),
            );
        });
    request
}
