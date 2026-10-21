use super::*;
use crate::test_input::*;

#[test]
fn scroll_wheel_moves_content_inside_the_retained_viewport() {
    let context = Context::default();
    let mut before = 0.0;
    let mut after = 0.0;
    let draw = |ui: &mut Ui, top: &mut f32| {
        ScrollArea::vertical()
            .id_salt("list")
            .max_height(80.0)
            .show(ui, |ui| {
                *top = ui.label("First").rect.min.y;
                for row in 0..30 {
                    ui.label(format!("Row {row}"));
                }
            });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut before));
    context.run_ui(raw(wheel_at(pos2(20.0, 20.0), -40.0)), |ui| {
        draw(ui, &mut after)
    });
    assert_eq!(before - after, 40.0);
}

#[test]
fn scrollbars_keep_pointer_interaction_without_entering_tab_order() {
    let context = Context::default();
    let mut controls = Vec::new();
    let mut scroll = Id::NULL;
    let draw = |ui: &mut Ui, controls: &mut Vec<Id>, scroll: &mut Id| {
        controls.clear();
        let output = ScrollArea::both()
            .id_salt("keyboard-controls")
            .max_width(100.0)
            .max_height(70.0)
            .show(ui, |ui| {
                for row in 0..3 {
                    controls.push(ui.button(format!("Choice {row}")).id);
                }
                ui.allocate_space(vec2(300.0, 80.0));
            });
        *scroll = output.id;
        controls.push(ui.button("After list").id);
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut controls, &mut scroll));
    for suffix in ["v-bar", "h-bar"] {
        let response = context.read_response(scroll.with(suffix)).unwrap();
        assert!(response.sense.click && response.sense.drag);
        assert!(!response.sense.focusable);
    }
    context.memory_mut(|memory| memory.request_focus(controls[0]));
    for expected in controls
        .iter()
        .copied()
        .skip(1)
        .chain(std::iter::once(controls[0]))
    {
        context.run_ui(raw(vec![press(Key::Tab)]), |ui| {
            let mut frame_controls = Vec::new();
            let mut frame_scroll = Id::NULL;
            draw(ui, &mut frame_controls, &mut frame_scroll);
        });
        assert_eq!(context.memory(|memory| memory.focused()), Some(expected));
    }
}

#[test]
fn source_sized_editor_scrollbar_changes_paint_and_pointer_track_together_only() {
    for requested in [None, Some(16.0)] {
        let context = Context::default();
        let mut scroll = Id::NULL;
        let mut output = context.run_ui(raw(vec![]), |ui| {
            let area = ScrollArea::both()
                .id_salt("source-editor-list")
                .max_width(185.0)
                .max_height(240.0);
            let area = if let Some(width) = requested {
                area.scroll_bar_width(width)
            } else {
                area
            };
            scroll = area
                .show(ui, |ui| {
                    ui.allocate_space(vec2(300.0, 500.0));
                })
                .id;
        });
        let width = requested.unwrap_or(8.0);
        let vertical = context.read_response(scroll.with("v-bar")).unwrap();
        let horizontal = context.read_response(scroll.with("h-bar")).unwrap();
        assert_eq!(vertical.rect.width(), width);
        assert_eq!(horizontal.rect.height(), width);
        assert!(vertical.sense.click && vertical.sense.drag && !vertical.sense.focusable);
        assert!(horizontal.sense.click && horizontal.sense.drag && !horizontal.sense.focusable);
        assert!(
            output.shapes.iter().any(
                |shape| matches!(&shape.shape, Shape::Rect(rect) if rect.rect == vertical.rect)
            )
        );
        assert!(output.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Rect(rect) if rect.rect == horizontal.rect)
        ));
        output.textures_delta.clear();
    }
}

#[test]
fn wide_scrollbars_paint_native_arrows_and_step_one_line_per_arrow_click() {
    let context = Context::default();
    let mut scroll = Id::NULL;
    let mut offset = 0.0;
    let draw = |events: Vec<Event>, scroll: &mut Id, offset: &mut f32| {
        context.run_ui(raw(events), |ui| {
            let output = ScrollArea::vertical()
                .id_salt("classic-list")
                .max_height(160.0)
                .scroll_bar_width(16.0)
                .show(ui, |ui| {
                    ui.allocate_space(vec2(100.0, 640.0));
                });
            *scroll = output.id;
            *offset = output.state.offset.y;
        })
    };
    let output = draw(vec![], &mut scroll, &mut offset);
    let track = context.read_response(scroll.with("v-bar")).unwrap().rect;
    let faces = filled_rects(&output, Color32::from_gray(245));
    let up = Rect::from_min_size(track.min, vec2(16.0, 16.0));
    let down = Rect::from_min_size(pos2(track.min.x, track.max.y - 16.0), vec2(16.0, 16.0));
    assert!(faces.contains(&up) && faces.contains(&down), "{faces:?}");
    let thumb = faces
        .iter()
        .find(|rect| **rect != up && **rect != down)
        .unwrap();
    assert!(thumb.min.y >= up.max.y && thumb.max.y <= down.min.y);
    draw(click(down.center()), &mut scroll, &mut offset);
    draw(vec![], &mut scroll, &mut offset);
    assert_eq!(offset, 16.0);
    draw(click(up.center()), &mut scroll, &mut offset);
    draw(vec![], &mut scroll, &mut offset);
    assert_eq!(offset, 0.0);
}

#[test]
fn explicit_focus_reveals_an_offscreen_control_in_its_own_scroll_area() {
    let context = Context::default();
    let mut target = None;
    let draw = |ui: &mut Ui, target: &mut Option<Response>| {
        ScrollArea::vertical()
            .id_salt("focus-list")
            .max_height(80.0)
            .show(ui, |ui| {
                for row in 0..15 {
                    let response = ui.button(format!("Choice {row}"));
                    if row == 14 {
                        *target = Some(response);
                    }
                }
            });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut target));
    assert!(
        !target
            .as_ref()
            .unwrap()
            .interact_rect
            .contains_rect(target.as_ref().unwrap().rect)
    );
    target.as_ref().unwrap().request_focus();
    for _ in 0..3 {
        context.run_ui(raw(vec![]), |ui| draw(ui, &mut target));
    }
    let target = target.unwrap();
    assert!(target.has_focus());
    assert!(target.interact_rect.expand(0.5).contains_rect(target.rect));
    assert!(target.rect.max.y <= 80.5);
}

#[test]
fn keyboard_traversal_reveals_each_focused_row_beyond_the_viewport() {
    let context = Context::default();
    let mut first = Id::NULL;
    let mut rows = Vec::new();
    let draw = |ui: &mut Ui, first: &mut Id, rows: &mut Vec<Response>| {
        rows.clear();
        ScrollArea::vertical()
            .id_salt("keyboard-list")
            .max_height(80.0)
            .show(ui, |ui| {
                for row in 0..15 {
                    let response = ui.button(format!("Choice {row}"));
                    if row == 0 {
                        *first = response.id;
                    }
                    rows.push(response);
                }
            });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut first, &mut rows));
    context.memory_mut(|memory| memory.request_focus(first));
    for index in 1..15 {
        context.run_ui(raw(vec![press(Key::Tab)]), |ui| {
            draw(ui, &mut first, &mut rows)
        });
        context.run_ui(raw(vec![]), |ui| draw(ui, &mut first, &mut rows));
        let focused = &rows[index];
        assert!(focused.has_focus());
        assert!(
            focused
                .interact_rect
                .expand(0.5)
                .contains_rect(focused.rect)
        );
    }
}

#[test]
fn nested_focus_reveal_uses_inner_viewport_and_leaves_sibling_scroll_unchanged() {
    let context = Context::default();
    let mut target = None;
    let mut sibling_y = 0.0;
    let draw = |ui: &mut Ui, target: &mut Option<Response>, sibling_y: &mut f32| {
        ui.columns(2, |columns| {
            ScrollArea::vertical()
                .id_salt("outer")
                .max_height(120.0)
                .show(&mut columns[0], |ui| {
                    for row in 0..8 {
                        ui.button(format!("Outer {row}"));
                    }
                    ScrollArea::vertical()
                        .id_salt("inner")
                        .max_height(70.0)
                        .show(ui, |ui| {
                            for row in 0..15 {
                                let response = ui.button(format!("Inner {row}"));
                                assert!(
                                    response.interact_rect.width() >= 0.0
                                        && response.interact_rect.height() >= 0.0
                                );
                                if row == 14 {
                                    *target = Some(response);
                                }
                            }
                        });
                });
            ScrollArea::vertical()
                .id_salt("sibling")
                .max_height(120.0)
                .show(&mut columns[1], |ui| {
                    *sibling_y = ui.label("Sibling first").rect.min.y;
                    for row in 0..20 {
                        ui.label(format!("Sibling {row}"));
                    }
                });
        });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut target, &mut sibling_y));
    let original_sibling_y = sibling_y;
    target.as_ref().unwrap().request_focus();
    for _ in 0..3 {
        context.run_ui(raw(vec![]), |ui| draw(ui, &mut target, &mut sibling_y));
    }
    let target = target.unwrap();
    assert!(target.has_focus());
    assert!(target.interact_rect.expand(0.5).contains_rect(target.rect));
    assert!(target.rect.min.y >= 0.0 && target.rect.max.y <= 120.5);
    assert_eq!(sibling_y, original_sibling_y);
}

#[test]
fn nested_focus_respects_an_explicitly_bounded_child_viewport() {
    for prefix in [0.0, 80.0, 200.0] {
        let context = Context::default();
        let mut target = None;
        let mut inner_height = 0.0;
        let mut local_bounds = Rect::NOTHING;
        let draw = |ui: &mut Ui,
                    target: &mut Option<Response>,
                    inner_height: &mut f32,
                    local_bounds: &mut Rect| {
            ScrollArea::vertical()
                .id_salt("bounded-outer")
                .max_height(120.0)
                .show(ui, |ui| {
                    ui.add_space(prefix);
                    let bounds = Rect::from_min_size(ui.cursor, vec2(180.0, 40.0));
                    *local_bounds = bounds;
                    let mut child = ui.new_child(UiBuilder::new().max_rect(bounds));
                    child.set_clip_rect(bounds.intersect(ui.clip_rect()));
                    child.scope(|ui| {
                        let inner = ScrollArea::vertical()
                            .id_salt("bounded-inner")
                            .max_height(100.0)
                            .show(ui, |ui| {
                                for row in 0..8 {
                                    let response = ui.button(format!("Bounded choice {row}"));
                                    if row == 7 {
                                        *target = Some(response);
                                    }
                                }
                            });
                        *inner_height = inner.inner_rect.height();
                    });
                    ui.advance_cursor_after_rect(bounds);
                });
        };
        context.run_ui(raw(vec![]), |ui| {
            draw(ui, &mut target, &mut inner_height, &mut local_bounds)
        });
        assert_eq!(inner_height, 40.0, "prefix {prefix}");
        target.as_ref().unwrap().request_focus();
        for _ in 0..5 {
            context.run_ui(raw(vec![]), |ui| {
                draw(ui, &mut target, &mut inner_height, &mut local_bounds)
            });
        }
        let target = target.unwrap();
        assert!(target.has_focus());
        assert!(
            target.interact_rect.expand(0.5).contains_rect(target.rect),
            "prefix {prefix}: {target:?}"
        );
        assert!(local_bounds.expand(0.5).contains_rect(target.rect));
        assert!(target.rect.top() >= -0.5 && target.rect.bottom() <= 120.5);
    }
}

#[test]
fn inherited_nested_content_keeps_its_viewport_near_and_below_the_parent_boundary() {
    for prefix in [80.0, 200.0] {
        let context = Context::default();
        let mut target = None;
        let mut inner_height = 0.0;
        let draw = |ui: &mut Ui, target: &mut Option<Response>, inner_height: &mut f32| {
            ScrollArea::vertical()
                .id_salt("inherited-outer")
                .max_height(120.0)
                .show(ui, |ui| {
                    ui.add_space(prefix);
                    ui.scope(|ui| {
                        let inner =
                            ScrollArea::vertical()
                                .id_salt("inherited-inner")
                                .show(ui, |ui| {
                                    for row in 0..8 {
                                        let response = ui.button(format!("Inherited choice {row}"));
                                        if row == 7 {
                                            *target = Some(response);
                                        }
                                    }
                                });
                        *inner_height = inner.inner_rect.height();
                    });
                });
        };
        context.run_ui(raw(vec![]), |ui| draw(ui, &mut target, &mut inner_height));
        assert_eq!(inner_height, 120.0, "prefix {prefix}");
        target.as_ref().unwrap().request_focus();
        for _ in 0..5 {
            context.run_ui(raw(vec![]), |ui| draw(ui, &mut target, &mut inner_height));
        }
        let target = target.unwrap();
        assert!(target.has_focus());
        assert!(
            target.interact_rect.expand(0.5).contains_rect(target.rect),
            "prefix {prefix}: {target:?}"
        );
        assert!(target.rect.top() >= -0.5 && target.rect.bottom() <= 120.5);
    }
}
