//!45acf2 overview and45f9cb/45fade/46011c source-pixel viewport contract.
use super::*;

#[derive(Default)]
pub(super) struct PreviewViewport {
    pub(super) origin: [i32; 2],
    drag: Option<[i32; 2]>,
    overview_drag: Option<[i32; 2]>,
}

impl PreviewViewport {
    fn clamp(&mut self, image: [i32; 2], visible: [i32; 2]) {
        for axis in 0..2 {
            self.origin[axis] = self.origin[axis].clamp(0, (image[axis] - visible[axis]).max(0));
        }
    }
    fn pan(&mut self, delta: [i32; 2], image: [i32; 2], visible: [i32; 2]) {
        for (axis, delta) in delta.into_iter().enumerate() {
            self.origin[axis] = self.origin[axis].saturating_sub(delta);
        }
        self.clamp(image, visible);
    }
    fn center(&mut self, point: [i32; 2], image: [i32; 2], visible: [i32; 2], overview: [i32; 2]) {
        for axis in 0..2 {
            self.origin[axis] = (i64::from(point[axis]) * i64::from(image[axis])
                / i64::from(overview[axis].max(1))) as i32
                - visible[axis] / 2;
        }
        self.clamp(image, visible);
    }
    fn keyboard(
        &mut self,
        ui: &ui::Ui,
        response: &ui::Response,
        image: [i32; 2],
        visible: [i32; 2],
    ) {
        if !response.has_focus() {
            return;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                ui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let delta = ui.input(|i| {
            [
                10 * (i32::from(i.key_pressed(ui::Key::ArrowLeft))
                    - i32::from(i.key_pressed(ui::Key::ArrowRight))),
                10 * (i32::from(i.key_pressed(ui::Key::ArrowUp))
                    - i32::from(i.key_pressed(ui::Key::ArrowDown)))
                    + visible[1]
                        * (i32::from(i.key_pressed(ui::Key::PageUp))
                            - i32::from(i.key_pressed(ui::Key::PageDown))),
            ]
        });
        self.pan(delta, image, visible);
        if ui.input(|i| i.key_pressed(ui::Key::Home)) {
            self.origin = [0; 2];
        }
        if ui.input(|i| i.key_pressed(ui::Key::End)) {
            self.origin = image;
            self.clamp(image, visible);
        }
    }
}

impl DesktopShell {
    pub(super) fn original_terrain_viewport(
        &mut self,
        ui: &mut ui::Ui,
        outer: ui::Rect,
        overview: ui::Rect,
        layout: &Layout,
    ) {
        let edited = self
            .terrain_panel
            .editor
            .document()
            .is_some_and(|d| d.needs_render() && d.settings().use_drawing)
            && self.terrain_panel.preview_revision != self.terrain_panel.editor.revision();
        let texture = if edited {
            self.terrain_panel.mask_texture.as_ref()
        } else {
            self.terrain_panel.color_texture.as_ref()
        }
        .cloned();
        let Some(texture) = texture else {
            return;
        };
        let image = texture.size().map(|v| v as i32);
        let body = ui::Rect::from_min_max(outer.min, outer.max - ui::vec2(15.0, 15.0));
        let visible = [
            body.width().floor().max(1.0) as i32,
            body.height().floor().max(1.0) as i32,
        ];
        let enabled = ui.is_enabled() && !self.worker.busy();
        let response = ui.interact(
            body,
            ui.id().with("original-full-landscape-viewport"),
            ui::Sense::click_and_drag(),
        );
        response.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Image, enabled, "Landscape viewport")
        });
        layout.track(1042, &response);
        let state = &mut self.terrain_panel.frontend.preview;
        state.clamp(image, visible);
        let pressed = ui.input(|i| i.pointer.button_pressed(ui::PointerButton::Primary));
        let pointer_live = enabled && ui.input(|i| i.focused);
        if pointer_live && response.is_pointer_button_down_on() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let point = [pointer.x.floor() as i32, pointer.y.floor() as i32];
                if pressed {
                    response.request_focus();
                    state.drag = Some(point);
                } else if let Some(previous) = state.drag {
                    state.pan(
                        [point[0] - previous[0], point[1] - previous[1]],
                        image,
                        visible,
                    );
                    state.drag = Some(point);
                }
                ui.ctx().set_hover_cursor(response.id, ui::CursorIcon::Move);
            }
        } else {
            state.drag = None;
        }
        if enabled && response.clicked() {
            response.request_focus();
        }
        if enabled {
            state.keyboard(ui, &response, image, visible);
        }
        if enabled && response.hovered() {
            let delta = ui.input(|i| i.raw_scroll_delta);
            if delta != ui::Vec2::ZERO {
                state.pan(
                    [delta.x.round() as i32, delta.y.round() as i32],
                    image,
                    visible,
                );
                ui.input_mut(|i| {
                    i.raw_scroll_delta = ui::Vec2::ZERO;
                    i.smooth_scroll_delta = ui::Vec2::ZERO;
                });
            }
        }
        let ratio = texture.size_vec2();
        let size = ratio * (overview.width() / ratio.x).min(overview.height() / ratio.y);
        let overview = ui::Rect::from_center_size(overview.center(), size);
        let overview_size = [
            size.x.round().max(1.0) as i32,
            size.y.round().max(1.0) as i32,
        ];
        let selection = |origin: [i32; 2]| {
            ui::Rect::from_min_size(
                overview.min
                    + ui::vec2(
                        (origin[0] * overview_size[0] / image[0]) as f32,
                        (origin[1] * overview_size[1] / image[1]) as f32,
                    ),
                ui::vec2(
                    (visible[0] * overview_size[0] / image[0]).max(1) as f32,
                    (visible[1] * overview_size[1] / image[1]).max(1) as f32,
                ),
            )
        };
        let small = ui.interact(
            overview,
            ui.id().with("original-landscape-overview"),
            ui::Sense::click_and_drag(),
        );
        layout.track(1043, &small);
        small.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Image, enabled, "Landscape overview")
        });
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(
            "Landscape image. Arrow keys pan; Page Up and Page Down move one view; Home and End reach the image edges."));
        ui.ctx().accesskit_node_builder(small.id, |node| node.set_description(
            "Landscape overview. Click a point to center it; arrow keys pan, Home and End reach the edges. Activation centers the image."));
        if enabled {
            state.keyboard(ui, &small, image, visible);
        }
        if pointer_live && small.is_pointer_button_down_on() {
            if let Some(pointer) = small.interact_pointer_pos() {
                let point = [
                    (pointer.x - overview.left()).floor() as i32,
                    (pointer.y - overview.top()).floor() as i32,
                ];
                if pressed {
                    small.request_focus();
                    //45b021 recenters on press outside the visible rectangle.
                    if !selection(state.origin).contains(pointer) {
                        state.center(point, image, visible, overview_size);
                    }
                } else if let Some(previous) = state.overview_drag {
                    state.pan(
                        [
                            (previous[0] - point[0]) * image[0] / overview_size[0],
                            (previous[1] - point[1]) * image[1] / overview_size[1],
                        ],
                        image,
                        visible,
                    );
                }
                state.overview_drag = Some(point);
                ui.ctx().set_hover_cursor(small.id, ui::CursorIcon::Move);
            }
        } else {
            state.overview_drag = None;
            //Keyboard and semantic activation center the image, independent of
            //a stale OS pointer. A mouse release only ends capture.
            if enabled && small.clicked() && !small.drag_stopped() {
                small.request_focus();
                state.origin = [
                    (image[0] - visible[0]).max(0) / 2,
                    (image[1] - visible[1]).max(0) / 2,
                ];
            }
        }
        controls::bevel(
            ui.painter(),
            outer.expand(1.0),
            true,
            Some(ui::Color32::BLACK),
        );
        let origin = state.origin;
        ui.painter()
            .with_clip_rect(body.intersect(ui.clip_rect()))
            .image(
                texture.id(),
                ui::Rect::from_min_size(
                    body.min - ui::vec2(origin[0] as f32, origin[1] as f32),
                    ratio,
                ),
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        ui.painter().rect_stroke(
            selection(origin),
            0.0,
            ui::Stroke::new(1.0, ui::Color32::WHITE),
            ui::StrokeKind::Inside,
        );
        for axis in 0..2 {
            let area = if axis == 0 {
                ui::Rect::from_min_max(
                    ui::pos2(body.left(), body.bottom()),
                    ui::pos2(body.right(), outer.bottom()),
                )
            } else {
                ui::Rect::from_min_max(
                    ui::pos2(body.right(), body.top()),
                    ui::pos2(outer.right(), body.bottom()),
                )
            };
            controls::at(ui, area, ("landscape-scrollbar", axis), |ui| {
                let maximum = (image[axis] - visible[axis]).max(0);
                let response = if axis == 0 {
                    ui.add_enabled(
                        enabled,
                        ui::Slider::new(&mut state.origin[axis], 0..=maximum).show_value(false),
                    )
                } else {
                    vertical_scrollbar(ui, area, &mut state.origin[axis], maximum, enabled)
                };
                response.widget_info(|| {
                    ui::WidgetInfo::slider(
                        enabled,
                        f64::from(state.origin[axis]),
                        if axis == 0 {
                            "Landscape horizontal position"
                        } else {
                            "Landscape vertical position"
                        },
                    )
                });
                if axis == 1 {
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_min_numeric_value(0.0);
                        node.set_max_numeric_value(f64::from(maximum));
                        node.set_numeric_value_step(10.0);
                        node.add_action(ui::accesskit::Action::Increment);
                        node.add_action(ui::accesskit::Action::Decrement);
                        node.add_action(ui::accesskit::Action::SetValue);
                    });
                }
                layout.track(1042, &response);
                controls::focus(ui, &response);
            });
        }
        controls::picture_focus(ui, &response);
        controls::picture_focus(ui, &small);
    }
}

fn vertical_scrollbar(
    ui: &mut ui::Ui,
    area: ui::Rect,
    value: &mut i32,
    maximum: i32,
    enabled: bool,
) -> ui::Response {
    let response = ui.interact(
        area,
        ui.id().with("vertical-landscape-scrollbar"),
        ui::Sense::click_and_drag(),
    );
    if enabled {
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    ui::EventFilter {
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
        }
        if (response.clicked() || response.dragged() || response.is_pointer_button_down_on())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            *value = (((pointer.y - area.top()) / area.height().max(1.0)).clamp(0.0, 1.0)
                * maximum as f32)
                .round() as i32;
            response.request_focus();
        }
        ui.input_mut(|input| {
            input.consume_accesskit_action_requests(response.id, |request| {
                match request.action {
                    ui::accesskit::Action::Increment => *value = value.saturating_add(10),
                    ui::accesskit::Action::Decrement => *value = value.saturating_sub(10),
                    ui::accesskit::Action::SetValue => {
                        if let Some(ui::accesskit::ActionData::NumericValue(number)) =
                            request.data.as_ref()
                            && number.is_finite()
                        {
                            *value = number.round() as i32;
                        }
                    }
                    _ => return false,
                }
                true
            });
            if response.has_focus() {
                if input.consume_key(ui::Modifiers::NONE, ui::Key::ArrowUp) {
                    *value = value.saturating_sub(10);
                }
                if input.consume_key(ui::Modifiers::NONE, ui::Key::ArrowDown) {
                    *value = value.saturating_add(10);
                }
                if input.consume_key(ui::Modifiers::NONE, ui::Key::Home) {
                    *value = 0;
                }
                if input.consume_key(ui::Modifiers::NONE, ui::Key::End) {
                    *value = maximum;
                }
            }
        });
        *value = (*value).clamp(0, maximum);
    }
    controls::bevel(ui.painter(), area, true, Some(controls::GRAY));
    let position = if maximum == 0 {
        0.0
    } else {
        *value as f32 / maximum as f32
    };
    let thumb = ui::Rect::from_min_size(
        ui::pos2(
            area.left() + 2.0,
            area.top() + position * (area.height() - 12.0).max(0.0),
        ),
        ui::vec2((area.width() - 4.0).max(1.0), 12.0),
    );
    controls::bevel(ui.painter(), thumb, false, Some(controls::GRAY));
    response
}
