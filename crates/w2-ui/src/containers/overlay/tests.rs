use super::*;
use crate::test_input::*;

#[test]
fn pointer_opener_release_keeps_new_modal_open_but_fresh_outside_click_and_escape_close_it() {
    for separate_frames in [false, true] {
        for repeated_pass in [false, true] {
            for escape in [false, true] {
                let context = Context::default();
                let mut open = false;
                let mut opener = Id::NULL;
                let opener_snapshot = std::cell::Cell::new(Id::NULL);
                let mut opener_rect = Rect::NOTHING;
                let mut modal_action = Id::NULL;
                let mut opening_passes = 0;
                let mut opening_frame = None;
                let mut opens = 0;
                let mut draw = |ui: &mut Ui| {
                    let entry = ui.button("More setup options");
                    opener = entry.id;
                    opener_snapshot.set(entry.id);
                    opener_rect = entry.rect;
                    if !open && entry.clicked() {
                        open = true;
                        opens += 1;
                        opening_frame = Some(ui.ctx().cumulative_frame_nr());
                    }
                    if open {
                        let response =
                            Modal::new(Id::new("pointer-advanced-setup")).show(ui.ctx(), |ui| {
                                let action = ui.button("Keep advanced setup");
                                modal_action = action.id;
                                action.request_focus();
                            });
                        if opening_frame == Some(ui.ctx().cumulative_frame_nr()) {
                            opening_passes += 1;
                            assert!(
                                !response.should_close(),
                                "opening release closed the modal: split={separate_frames}, repeated={repeated_pass}"
                            );
                            assert!(
                                !response
                                    .response
                                    .rect
                                    .expand(12.0)
                                    .contains(opener_rect.center())
                            );
                            if repeated_pass && opening_passes == 1 {
                                ui.ctx().request_discard("repeat the opener frame layout");
                            }
                        }
                        if response.should_close() {
                            open = false;
                        }
                    }
                };
                let input = |events| raw_sized(vec2(800.0, 600.0), events);
                context.run_ui(input(vec![]), &mut draw);
                let opener_id = opener_snapshot.get();
                let point = context.read_response(opener_id).unwrap().rect.center();
                if separate_frames {
                    context.run_ui(input(vec![button(point, true)]), &mut draw);
                    context.run_ui(input(vec![button(point, false)]), &mut draw);
                } else {
                    context.run_ui(
                        input(vec![button(point, true), button(point, false)]),
                        &mut draw,
                    );
                }
                let live = context.memory(|memory| memory.focused()).unwrap();
                assert_eq!(
                    context.read_response(live).unwrap().layer_id.id,
                    Id::new("pointer-advanced-setup")
                );
                // The very next gesture may close; there is no extra-frame
                // grace period that would discard a fresh outside click.
                let close = if escape {
                    vec![press(Key::Escape)]
                } else {
                    vec![button(point, true), button(point, false)]
                };
                context.run_ui(input(close), &mut draw);
                context.run_ui(input(vec![]), &mut draw);
                assert!(!open, "a later fresh close gesture remains active");
                assert_eq!(opens, 1, "outside click must not reopen the background");
                assert_eq!(context.memory(|memory| memory.focused()), Some(opener));
                assert_eq!(opener, opener_id);
                assert_ne!(modal_action, opener);
                assert_eq!(opening_passes, if repeated_pass { 2 } else { 1 });
            }
        }
    }
}

#[test]
fn escape_still_closes_a_modal_on_its_opening_frame() {
    let context = Context::default();
    let mut close = false;
    context.run_ui(raw(vec![press(Key::Escape)]), |ui| {
        close = Modal::new(Id::new("opening-escape"))
            .show(ui.ctx(), |ui| {
                ui.button("Keep draft");
            })
            .should_close();
    });
    assert!(close);
}

#[test]
fn nested_pointer_opening_does_not_close_parent_or_child_and_later_close_restores_parent_focus() {
    let context = Context::default();
    let parent = Id::new("pointer-parent-modal");
    let child = Id::new("pointer-child-modal");
    let mut parent_open = false;
    let mut child_open = false;
    let mut entry_id = Id::NULL;
    let entry_snapshot = std::cell::Cell::new(Id::NULL);
    let mut child_entry_id = Id::NULL;
    let mut child_entry_rect = Rect::NOTHING;
    let mut draw = |ui: &mut Ui| {
        let entry = ui.button("Open parent");
        entry_id = entry.id;
        entry_snapshot.set(entry.id);
        if entry.clicked() {
            parent_open = true;
        }
        if parent_open {
            let response = Modal::new(parent).show(ui.ctx(), |ui| {
                let entry = ui.button("Open child");
                child_entry_id = entry.id;
                child_entry_rect = entry.rect;
                if !child_open {
                    entry.request_focus();
                }
                if entry.clicked() {
                    child_open = true;
                }
                if child_open {
                    let mut modal = Modal::new(child);
                    modal.preferred_rect =
                        Some(Rect::from_min_size(pos2(450.0, 350.0), vec2(200.0, 120.0)));
                    let response = modal.show(ui.ctx(), |ui| {
                        ui.button("Keep child").request_focus();
                    });
                    if response.should_close() {
                        child_open = false;
                    }
                }
            });
            if response.should_close() {
                parent_open = false;
            }
        }
    };
    let input = |events| raw_sized(vec2(800.0, 600.0), events);
    context.run_ui(input(vec![]), &mut draw);
    let root_entry = entry_snapshot.get();
    let point = context.read_response(root_entry).unwrap().rect.center();
    context.run_ui(
        input(vec![button(point, true), button(point, false)]),
        &mut draw,
    );
    context.run_ui(input(vec![]), &mut draw);
    let focused_parent = context.memory(|memory| memory.focused()).unwrap();
    let child_point = context.read_response(focused_parent).unwrap().rect.center();
    context.run_ui(
        input(vec![button(child_point, true), button(child_point, false)]),
        &mut draw,
    );
    let focused_child = context.memory(|memory| memory.focused()).unwrap();
    assert_eq!(
        context.read_response(focused_child).unwrap().layer_id.id,
        child
    );
    // A later click inside the parent but outside the child closes only
    // the captured child. Parent focus policy returns to its child opener.
    context.run_ui(
        input(vec![button(child_point, true), button(child_point, false)]),
        &mut draw,
    );
    context.run_ui(input(vec![]), &mut draw);
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(focused_parent)
    );
    context.run_ui(input(vec![press(Key::Escape)]), &mut draw);
    context.run_ui(input(vec![]), &mut draw);
    assert!(!parent_open && !child_open);
    assert_eq!(entry_id, root_entry);
    assert_eq!(child_entry_id, focused_parent);
    assert!(child_entry_rect.is_positive());
    assert_eq!(context.memory(|memory| memory.focused()), Some(entry_id));
}

#[test]
fn modal_default_frame_uses_local_content_visuals_but_explicit_frames_keep_their_colors() {
    let light = Visuals::light();
    let dark = Visuals::dark();
    let custom = Frame::new()
        .fill(Color32::from_rgb(20, 90, 120))
        .stroke(Stroke::new(3.0, Color32::RED))
        .inner_margin(17.0_f32);
    for (classic, explicit, expected_fill, expected_stroke) in [
        (
            false,
            None,
            dark.window_fill,
            dark.widgets.inactive.bg_stroke,
        ),
        (
            true,
            None,
            light.window_fill,
            light.widgets.inactive.bg_stroke,
        ),
        (true, Some(custom), custom.fill, custom.stroke),
        (
            true,
            Some(Frame::NONE),
            Frame::NONE.fill,
            Frame::NONE.stroke,
        ),
    ] {
        let context = Context::default();
        context.set_visuals(dark.clone());
        let id = Id::new("local-classic-modal");
        let mut action = Id::NULL;
        let output = context.run_ui(raw(vec![]), |ui| {
            let modal = if let Some(frame) = explicit {
                Modal::new(id).frame(frame)
            } else {
                Modal::new(id)
            };
            modal.show(ui.ctx(), |ui| {
                if classic {
                    ui.visuals_mut().clone_from(&light);
                    ui.visuals_mut().override_text_color = Some(Color32::BLACK);
                    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_gray(192);
                }
                ui.label("Advanced setup body");
                let button = ui.button("Keep advanced setup");
                action = button.id;
                button.request_focus();
            });
        });
        let painted = context.memory(|memory| memory.area_rect(id)).unwrap();
        // The existing modal background slot contains its fitted frame.
        let (background_index, background) = rect_index(&output, painted);
        assert_eq!(background.fill, expected_fill);
        assert_eq!(background.stroke, expected_stroke);
        let body_index = output.shapes.iter().position(|clipped| {
            matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == "Advanced setup body")
        }).unwrap();
        assert!(
            background_index < body_index,
            "frame stays behind its content"
        );
        assert_eq!(
            context.style().visuals.window_fill,
            dark.window_fill,
            "local style must not alter the global theme"
        );
        assert_eq!(context.memory(|memory| memory.focused()), Some(action));
        assert!(context.read_response(action).unwrap().enabled());
    }
}

#[test]
fn ordinary_window_frame_and_title_use_local_content_visuals_with_or_without_scrolling() {
    let light = Visuals::light();
    let dark = Visuals::dark();
    for scroll in [false, true] {
        let mut measured = Vec::new();
        for classic in [false, true] {
            let context = Context::default();
            context.set_visuals(dark.clone());
            let id = Id::new("local-classic-window");
            let mut action = Id::NULL;
            let mut window_rect = Rect::NOTHING;
            let output = context.run_ui(raw(vec![]), |ui| {
                window_rect = Window::new("Retained bank controls")
                    .id(id)
                    .vscroll(scroll)
                    .show(ui.ctx(), |ui| {
                        if classic {
                            ui.visuals_mut().clone_from(&light);
                            ui.visuals_mut().override_text_color = Some(Color32::BLACK);
                            ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_gray(192);
                        }
                        ui.label("Original bank content");
                        let button = ui.button("Keep bank draft");
                        action = button.id;
                        button.request_focus();
                    })
                    .unwrap()
                    .response
                    .rect;
            });
            let expected = if classic { &light } else { &dark };
            let (background_index, background) = rect_index(&output, window_rect);
            assert_eq!(background.fill, expected.window_fill);
            assert_eq!(background.stroke, expected.widgets.inactive.bg_stroke);
            let (title_index, title) = output
                .shapes
                .iter()
                .enumerate()
                .find_map(|(index, clipped)| {
                    if let Shape::Text(text) = &clipped.shape
                        && text.galley.text() == "Retained bank controls"
                    {
                        Some((index, text))
                    } else {
                        None
                    }
                })
                .unwrap();
            assert!(background_index < title_index);
            let expected_ink = if classic {
                Color32::BLACK
            } else {
                dark.text_color()
            };
            assert_eq!(title.fallback_color, expected_ink);
            assert_eq!(title.galley.job.sections[0].format.color, expected_ink);
            assert_eq!(context.style().visuals.window_fill, dark.window_fill);
            assert_eq!(context.memory(|memory| memory.focused()), Some(action));
            measured.push((
                window_rect,
                title.pos,
                context.read_response(action).unwrap().rect,
            ));
        }
        assert_eq!(
            measured[0], measured[1],
            "local colors do not change window or input geometry"
        );
    }
}

#[test]
fn centered_modal_pointer_targets_settle_at_fractional_display_scale() {
    let context = Context::default();
    context.set_pixels_per_point(1.25);
    let mut previous = Rect::NOTHING;
    for frame in 0..40 {
        context.run_ui(
            raw_sized(
                vec2(1024.0, 768.0),
                (frame > 0)
                    .then(|| Event::PointerMoved(previous.center()))
                    .into_iter()
                    .collect(),
            ),
            |ui| {
                Modal::new(Id::new("stable-match-menu")).show(ui.ctx(), |ui| {
                    ui.set_max_width(420.0);
                    ui.heading("Match menu");
                    ui.label(
                        "Round victories remain with the current match and its original teams.",
                    );
                    let target = ui.button("Force sudden death").interact_rect;
                    if frame > 3 {
                        assert_eq!(target, previous, "pointer hit target moved after fitting");
                    }
                    previous = target;
                });
            },
        );
    }
}

#[test]
fn modal_captures_background_activation_and_keeps_its_own_button_live() {
    let context = Context::default();
    let mut modal_button = Id::NULL;
    context.run_ui(raw(vec![]), |ui| {
        ui.button("Background");
        Modal::new(Id::new("confirmation")).show(ui.ctx(), |ui| {
            modal_button = ui.button("Keep existing").id;
        });
    });
    context.memory_mut(|m| m.request_focus(modal_button));
    let mut foreground = false;
    context.run_ui(raw(vec![press(Key::Enter)]), |ui| {
        let background = ui.button("Background");
        assert!(!background.enabled());
        assert!(!background.clicked());
        Modal::new(Id::new("confirmation")).show(ui.ctx(), |ui| {
            foreground = ui.button("Keep existing").clicked();
        });
    });
    assert!(foreground);
}

#[test]
fn ordinary_window_keeps_outside_canvas_and_step_live_without_pointer_clickthrough() {
    #[derive(Default)]
    struct Scene {
        open: bool,
        path: String,
        step: Id,
        editor: Rect,
        editor_id: Id,
        action: Id,
        canvas_clicks: usize,
        steps: usize,
    }
    let canvas = Id::new("scene-canvas");
    let draw = |ui: &mut Ui, scene: &mut Scene| {
        let response = ui.interact(
            Rect::from_min_size(Pos2::ZERO, vec2(800.0, 540.0)),
            canvas,
            Sense::click_and_drag(),
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, "Scene canvas"));
        scene.canvas_clicks += usize::from(response.clicked());
        let response = ui.put(
            Rect::from_min_size(pos2(20.0, 560.0), vec2(100.0, 28.0)),
            Button::new("Step"),
        );
        scene.step = response.id;
        scene.steps += usize::from(response.clicked());
        Window::new("Scene source")
            .id(Id::new("source-window"))
            .open(&mut scene.open)
            .default_width(260.0)
            .show(ui.ctx(), |ui| {
                let response = ui.add(
                    TextEdit::singleline(&mut scene.path)
                        .id(Id::new("source-path"))
                        .desired_width(200.0),
                );
                scene.editor = response.rect;
                scene.editor_id = response.id;
                scene.action = ui.button("Inspect source").id;
            });
    };
    let context = Context::default();
    let mut scene = Scene {
        open: true,
        path: "level.lnd".into(),
        ..Scene::default()
    };
    let frame = |events, scene: &mut Scene| {
        context.run_ui(raw_sized(vec2(800.0, 600.0), events), |ui| draw(ui, scene));
    };
    frame(vec![], &mut scene);
    assert!(context.memory(|memory| memory.top_modal_layer()).is_none());
    frame(click(pos2(20.0, 100.0)), &mut scene);
    assert_eq!(context.memory(|memory| memory.focused()), Some(canvas));
    frame(click(pos2(70.0, 574.0)), &mut scene);
    frame(vec![press(Key::Enter)], &mut scene);
    assert_eq!((scene.canvas_clicks, scene.steps), (1, 2));
    assert!(context.read_response(canvas).unwrap().enabled());
    assert!(context.read_response(scene.step).unwrap().enabled());
    let editor_point = scene.editor.center();
    let mut events = click(editor_point);
    events.push(Event::Text("x".into()));
    frame(events, &mut scene);
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(scene.editor_id)
    );
    frame(vec![press(Key::Escape)], &mut scene);
    assert!(
        scene.open,
        "ordinary floating windows do not use modal Escape dismissal"
    );
    assert!(scene.path.contains('x'));
    frame(vec![press(Key::Tab)], &mut scene);
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(scene.action)
    );
    frame(vec![press(Key::Tab)], &mut scene);
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(canvas),
        "Tab can leave a nonmodal window"
    );
    scene.open = false;
    frame(vec![], &mut scene);
    frame(click(editor_point), &mut scene);
    assert_eq!(
        scene.canvas_clicks, 2,
        "closed window bounds expire after a completed layout"
    );
    assert_eq!(context.memory(|memory| memory.focused()), Some(canvas));
}

#[test]
fn registered_titlebar_free_palette_blocks_only_covered_pointer_actions_and_expires() {
    let context = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0));
    let panel = Rect::from_min_size(pos2(480.0, 175.0), vec2(151.0, 283.0));
    let palette = Id::new("original-weapon-palette");
    let layer = LayerId::new(Order::Foreground, palette);
    let raw = |events| raw_sized(screen.size(), events);
    let click = |pos| {
        [true, false]
            .into_iter()
            .map(|pressed| button(pos, pressed))
            .collect()
    };
    let mut canvas_clicks = 0;
    let mut palette_clicks = 0;
    {
        let mut draw = |ui: &mut Ui, open: bool| {
            // World is declared first, just as the real normal renderer does.
            if ui
                .interact(screen, Id::new("normal-canvas"), Sense::click())
                .clicked()
            {
                canvas_clicks += 1;
            }
            if open {
                context.register_floating_area(layer, panel);
                let foreground = Ui::new(
                    context.clone(),
                    palette,
                    UiBuilder::new().max_rect(panel).layer_id(layer),
                );
                if foreground
                    .interact(panel, palette.with("cell"), Sense::click())
                    .clicked()
                {
                    palette_clicks += 1;
                }
            }
        };
        context.run_ui(raw(vec![]), |ui| draw(ui, true));
        context.run_ui(raw(click(panel.center())), |ui| draw(ui, true));
        context.run_ui(raw(click(pos2(50.0, 50.0))), |ui| draw(ui, true));
        context.run_ui(raw(vec![]), |ui| draw(ui, false));
        context.run_ui(raw(click(panel.center())), |ui| draw(ui, false));
    }
    assert_eq!(palette_clicks, 1);
    assert_eq!(
        canvas_clicks, 2,
        "covered clicks never reach the world; closed bounds expire"
    );
    assert!(context.memory(|memory| memory.modal).is_none());
}

#[test]
fn ordinary_window_retains_drag_resize_and_close_without_a_backdrop() {
    let context = Context::default();
    let id = Id::new("floating-tools");
    let mut open = true;
    let raw = |events| raw_sized(vec2(800.0, 600.0), events);
    let draw = |ui: &mut Ui, open: &mut bool| {
        Window::new("Tools")
            .id(id)
            .open(open)
            .default_width(240.0)
            .show(ui.ctx(), |ui| {
                ui.button("Inspect");
            });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut open));
    let before = context.memory(|memory| memory.area_rect(id)).unwrap();
    let title = before.min + vec2(50.0, 26.0);
    context.run_ui(
        raw(vec![Event::PointerMoved(title), button(title, true)]),
        |ui| draw(ui, &mut open),
    );
    let moved = title + vec2(20.0, 15.0);
    context.run_ui(raw(vec![Event::PointerMoved(moved)]), |ui| {
        draw(ui, &mut open)
    });
    context.run_ui(raw(vec![button(moved, false)]), |ui| draw(ui, &mut open));
    let dragged = context.memory(|memory| memory.area_rect(id)).unwrap();
    assert_eq!(dragged.min - before.min, vec2(20.0, 15.0));
    let resize = dragged.max - vec2(8.0, 8.0);
    context.run_ui(
        raw(vec![Event::PointerMoved(resize), button(resize, true)]),
        |ui| draw(ui, &mut open),
    );
    let resized_point = resize + vec2(30.0, 20.0);
    context.run_ui(raw(vec![Event::PointerMoved(resized_point)]), |ui| {
        draw(ui, &mut open)
    });
    context.run_ui(raw(vec![button(resized_point, false)]), |ui| {
        draw(ui, &mut open)
    });
    let resized = context.memory(|memory| memory.area_rect(id)).unwrap();
    assert_eq!(resized.size() - dragged.size(), vec2(30.0, 20.0));
    let close = pos2(resized.max.x - 24.0, resized.min.y + 24.0);
    context.run_ui(raw(click(close)), |ui| draw(ui, &mut open));
    assert!(!open);
    assert!(context.memory(|memory| memory.top_modal_layer()).is_none());
    assert!(context.read_response(id.with("backdrop")).is_none());
}

#[test]
fn window_tab_traversal_visits_controls_without_chrome() {
    let context = Context::default();
    let window = Id::new("tab-window");
    let mut continue_id = Id::NULL;
    let draw = |ui: &mut Ui, continue_id: &mut Id| {
        Window::new("Choose weapon")
            .id(window)
            .show(ui.ctx(), |ui| {
                *continue_id = ui.button("Continue").id;
            });
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut continue_id));
    for _ in 0..4 {
        context.run_ui(raw(vec![press(Key::Tab)]), |ui| draw(ui, &mut continue_id));
        let focused = context.memory(|memory| memory.focused()).unwrap();
        assert_ne!(focused, window.with("backdrop"));
        assert_ne!(focused, window.with("title-drag"));
        assert_ne!(focused, window.with("resize"));
        assert!(context.read_response(focused).unwrap().sense.focusable);
    }
}

#[test]
fn disabled_previous_response_can_restore_focus_after_modal_closes() {
    let context = Context::default();
    let mut previous = None;
    for _ in 0..2 {
        context.run_ui(raw(vec![]), |ui| {
            previous = Some(ui.button("Caller"));
            Modal::new(Id::new("temporary-modal")).show(ui.ctx(), |ui| {
                ui.button("Keep").request_focus();
            });
        });
    }
    let previous = previous.unwrap();
    assert!(!previous.enabled());
    previous.request_focus();
    assert_eq!(context.memory(|memory| memory.focused()), Some(previous.id));
    for _ in 0..2 {
        context.run_ui(raw(vec![]), |ui| {
            let caller = ui.button("Caller");
            assert!(caller.has_focus());
        });
    }
    assert!(context.read_response(previous.id).unwrap().enabled());
}

#[test]
fn combo_keyboard_name_comes_from_its_label_and_keeps_selection_as_value() {
    let context = Context::default();
    context.enable_accesskit();
    let editor = Id::new("proposed-bank-name");
    let mut proposed = "Proposed third".to_owned();
    let mut choice = "Choose a user bank".to_owned();
    let mut anchor = Id::NULL;
    let mut named = Id::NULL;
    let draw =
        |ui: &mut Ui, proposed: &mut String, choice: &str, anchor: &mut Id, named: &mut Id| {
            ui.add(TextEdit::singleline(proposed).id(editor));
            let label = ui.label("User bank to edit");
            *anchor = ComboBox::from_id_salt("remaining-banks")
                .selected_text(choice)
                .show_ui(ui, |ui| {
                    ui.selectable_label(false, "Second");
                })
                .response
                .labelled_by(label.id)
                .id;
            *named = ComboBox::from_label("Explicit picker name")
                .selected_text("Current value")
                .show_ui(ui, |_| {})
                .response
                .id;
        };
    context.run_ui(raw(vec![]), |ui| {
        draw(ui, &mut proposed, &choice, &mut anchor, &mut named)
    });
    context.memory_mut(|memory| memory.request_focus(editor));
    for selected in ["Choose a user bank", "Second"] {
        choice = selected.to_owned();
        let events = if selected == "Choose a user bank" {
            vec![press(Key::Tab)]
        } else {
            vec![]
        };
        let output = context.run_ui(raw(events), |ui| {
            draw(ui, &mut proposed, &choice, &mut anchor, &mut named)
        });
        assert_eq!(context.memory(|memory| memory.focused()), Some(anchor));
        let tree = output.platform_output.accesskit_update.unwrap();
        let node = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == anchor.accesskit_id())
            .unwrap();
        assert_eq!(node.1.role(), accesskit::Role::ComboBox);
        assert_eq!(node.1.label(), None);
        assert_eq!(node.1.value(), Some(selected));
        let keyboard_name = node.1.label().or_else(|| {
            node.1.labelled_by().iter().find_map(|label| {
                tree.nodes
                    .iter()
                    .find(|(id, _)| id == label)
                    .and_then(|(_, label)| label.value())
            })
        });
        assert_eq!(keyboard_name, Some("User bank to edit"));
        let explicit = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == named.accesskit_id())
            .unwrap();
        assert_eq!(explicit.1.label(), Some("Explicit picker name"));
        assert_eq!(explicit.1.value(), Some("Current value"));
        assert_eq!(proposed, "Proposed third");
    }
}

#[test]
fn combo_opens_selects_with_keyboard_and_returns_focus_to_anchor() {
    let context = Context::default();
    let mut selected = 0;
    let mut anchor = Id::NULL;
    let draw = |ui: &mut Ui, selected: &mut i32, anchor: &mut Id| {
        *anchor = ComboBox::from_id_salt("choice")
            .selected_text(selected.to_string())
            .show_ui(ui, |ui| {
                for value in 0..3 {
                    ui.selectable_value(selected, value, value.to_string());
                }
            })
            .response
            .id;
    };
    context.run_ui(raw(vec![]), |ui| draw(ui, &mut selected, &mut anchor));
    context.memory_mut(|m| m.request_focus(anchor));
    context.run_ui(raw(vec![press(Key::Enter)]), |ui| {
        draw(ui, &mut selected, &mut anchor)
    });
    assert!(Popup::is_any_open(&context));
    context.run_ui(raw(vec![press(Key::ArrowDown)]), |ui| {
        draw(ui, &mut selected, &mut anchor)
    });
    context.run_ui(raw(vec![press(Key::Enter)]), |ui| {
        draw(ui, &mut selected, &mut anchor)
    });
    assert_eq!(selected, 1);
    assert!(!Popup::is_any_open(&context));
    assert_eq!(context.memory(|m| m.focused()), Some(anchor));
}

#[test]
fn closing_combo_releases_only_its_layer_and_preserves_parent_focus_and_capture() {
    for nested in [false, true] {
        for escape in [false, true] {
            let context = Context::default();
            context.enable_accesskit();
            context.options_mut(|options| {
                options.max_passes = std::num::NonZeroUsize::new(1).unwrap()
            });
            let parent = Id::new("chooser-parent");
            #[derive(Default)]
            struct Chooser {
                selected: usize,
                anchor: Id,
                next: Id,
                background: Id,
                activations: usize,
            }
            let body = |ui: &mut Ui, state: &mut Chooser| {
                state.anchor = ComboBox::from_id_salt("selection")
                    .selected_text(format!("Choice {}", state.selected))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.selected, 0, "Choice zero");
                        ui.selectable_value(&mut state.selected, 1, "Choice one");
                    })
                    .response
                    .id;
                let response = ui.button("Parent action");
                state.next = response.id;
                state.activations += usize::from(response.clicked());
            };
            let draw = |events, state: &mut Chooser| {
                context.run_ui(raw(events), |ui| {
                    let response = ui.button("Background action");
                    state.background = response.id;
                    state.activations += usize::from(response.clicked());
                    if nested {
                        Modal::new(parent).show(ui.ctx(), |ui| body(ui, state));
                    } else {
                        body(ui, state);
                    }
                })
            };
            let mut state = Chooser::default();
            draw(vec![], &mut state);
            let next_id = state.next;
            context.memory_mut(|memory| memory.request_focus(state.anchor));
            draw(vec![press(Key::Enter)], &mut state);
            assert!(Popup::is_any_open(&context));
            assert_eq!(
                state.next, next_id,
                "sibling identity after opening: nested={nested}, escape={escape}"
            );
            draw(vec![press(Key::ArrowDown)], &mut state);
            let close = press(if escape { Key::Escape } else { Key::Enter });
            let output = draw(vec![close], &mut state);
            assert_eq!(state.selected, usize::from(!escape));
            assert_eq!(
                state.next, next_id,
                "sibling identity after closing: nested={nested}, escape={escape}"
            );
            assert_eq!(
                state.activations, 0,
                "closing gesture must not activate exposed controls"
            );
            assert!(!Popup::is_any_open(&context));
            assert_eq!(
                context.memory(|memory| memory.focused()),
                Some(state.anchor)
            );
            assert!(context.read_response(state.anchor).unwrap().enabled());
            assert_eq!(
                context.memory(|memory| memory.top_modal_layer()),
                nested.then_some(LayerId::new(Order::Foreground, parent))
            );
            assert_eq!(
                context.read_response(state.background).unwrap().enabled(),
                !nested
            );
            let gained: Vec<_> = output
                .platform_output
                .events
                .iter()
                .filter_map(|event| match event {
                    OutputEvent::FocusGained(info) => Some(info),
                    _ => None,
                })
                .collect();
            assert_eq!(gained.len(), 1);
            assert!(
                gained[0].enabled,
                "final event must use restored enabled state"
            );
            let anchor = node(&output, state.anchor);
            assert_eq!(anchor.is_expanded(), Some(false));
            assert!(!anchor.is_disabled());
            draw(vec![press(Key::Tab)], &mut state);
            assert_eq!(
                state.next, next_id,
                "sibling identity next layout: nested={nested}, escape={escape}"
            );
            assert_eq!(
                context.memory(|memory| memory.focused()),
                Some(state.next),
                "next Tab after closing: nested={nested}, escape={escape}"
            );
        }
    }
}

#[test]
fn modal_scroll_content_regrows_after_a_shorter_page() {
    let context = Context::default();
    let mut shown = (0.0, 0.0);
    for frame in 0..60 {
        let short = (10..20).contains(&frame);
        context.run_ui(raw_sized(vec2(1024.0, 768.0), Vec::new()), |ui| {
            Modal::new(Id::new("regrowing-match-menu")).show(ui.ctx(), |ui| {
                if short {
                    ui.heading("Quit game?");
                    return;
                }
                let output = ScrollArea::vertical().max_height(720.0).show(ui, |ui| {
                    for row in 0..14 {
                        let _ = ui.button(format!("Row {row}"));
                    }
                });
                shown = (output.inner_rect.height(), output.content_size.y);
            });
        });
    }
    assert!(shown.1 > 240.0, "the menu is taller than the default modal");
    assert_eq!(shown.0, shown.1, "the whole menu is visible again");
}
