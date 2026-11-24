use super::*;

#[test]
fn salted_scope_identity_uses_its_parent_and_survives_diagnostic_siblings() {
    let context = Context::default();
    let mut baseline = Vec::new();
    let draw = |ui: &mut Ui, diagnostic: bool, controls: &mut Vec<Id>| {
        controls.clear();
        if diagnostic {
            ui.label("Optional world diagnostic");
        }
        for panel in ["weapons", "actions"] {
            ui.push_id(panel, |ui| {
                if diagnostic {
                    ui.label("Optional row diagnostic");
                }
                let mut child = ui.new_child(UiBuilder::new().id_salt("entry"));
                controls.push(child.button(panel).id);
            });
        }
    };
    context.run_ui(RawInput::default(), |ui| draw(ui, false, &mut baseline));
    assert_ne!(
        baseline[0], baseline[1],
        "same local salt belongs to distinct parent scopes"
    );
    context.memory_mut(|memory| memory.request_focus(baseline[0]));
    for diagnostic in [true, false, true] {
        let mut current = Vec::new();
        context.run_ui(RawInput::default(), |ui| draw(ui, diagnostic, &mut current));
        assert_eq!(current, baseline);
        assert_eq!(context.memory(|memory| memory.focused()), Some(baseline[0]));
        assert!(context.read_response(baseline[0]).unwrap().has_focus());
    }
    for expected in [baseline[1], baseline[0]] {
        context.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..RawInput::default()
            },
            |ui| {
                draw(ui, true, &mut Vec::new());
            },
        );
        assert_eq!(context.memory(|memory| memory.focused()), Some(expected));
    }
}

#[test]
fn retained_painter_tracks_child_layer_and_clip_without_changing_parent() {
    let context = Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 240.0));
    let child_clip = Rect::from_min_size(pos2(20.0, 30.0), vec2(80.0, 60.0));
    let output = context.run_ui(
        RawInput {
            screen_rect: Some(viewport),
            ..RawInput::default()
        },
        |ui| {
            let mut child = ui.new_child(
                UiBuilder::new()
                    .layer_id(LayerId::new(Order::Foreground, Id::new("child")))
                    .max_rect(viewport),
            );
            child.set_clip_rect(child_clip);
            assert_eq!(child.painter().clip_rect(), child_clip);
            assert_eq!(ui.painter().clip_rect(), viewport);
            child
                .painter()
                .rect_filled(viewport, CornerRadius::ZERO, Color32::RED);
        },
    );
    assert_eq!(output.shapes[0].clip_rect, child_clip);
}

#[test]
fn scoped_semantic_container_keeps_its_actual_widget_children() {
    let context = Context::default();
    context.enable_accesskit();
    let mut container = Id::NULL;
    let mut child = Id::NULL;
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.push_id("team-list", |ui| {
            container = ui.id();
            child = ui.button("First team").id;
            ui.ctx().accesskit_node_builder(container, |node| {
                node.set_role(accesskit::Role::ListBox);
                node.set_label("Teams");
            });
        });
    });
    let tree = output.platform_output.accesskit_update.unwrap();
    let parent = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == container.accesskit_id())
        .unwrap();
    assert_eq!(parent.1.role(), accesskit::Role::ListBox);
    assert!(parent.1.children().contains(&child.accesskit_id()));
    let references = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.children().contains(&child.accesskit_id()))
        .count();
    assert_eq!(references, 1);
}

#[test]
fn editor_without_hint_resolves_explicit_label_and_keeps_current_text() {
    let context = Context::default();
    context.enable_accesskit();
    let mut value = "Teams/Local.st1".to_owned();
    let mut editor = Id::NULL;
    let mut label = Id::NULL;
    let output = context.run_ui(RawInput::default(), |ui| {
        let caption = ui.label("Team pool filename");
        label = caption.id;
        editor = ui
            .add(TextEdit::singleline(&mut value))
            .labelled_by(caption.id)
            .id;
    });
    let tree = output.platform_output.accesskit_update.unwrap();
    let field = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == editor.accesskit_id())
        .unwrap()
        .1;
    assert_eq!(field.label(), None);
    assert_eq!(field.value(), Some("Teams/Local.st1"));
    assert_eq!(field.labelled_by(), [label.accesskit_id()]);
    let caption = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == field.labelled_by()[0])
        .unwrap()
        .1;
    assert_eq!(caption.value(), Some("Team pool filename"));
    assert_eq!(value, "Teams/Local.st1");
    assert_eq!(
        WidgetInfo::text_edit(true, "", "", "Search teams")
            .label
            .as_deref(),
        Some("Search teams")
    );
}

#[test]
fn narrow_two_times_grid_scopes_wrap_buttons_inside_their_actual_cells() {
    let context = Context::default();
    context.set_zoom_factor(2.0);
    let viewport = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 240.0));
    let captions = [
        "Bazooka",
        "Homing Missile",
        "Super Banana Bomb",
        "Select next worm",
    ];
    let mut buttons = Vec::new();
    let output = context.run_ui(
        RawInput {
            screen_rect: Some(viewport),
            ..RawInput::default()
        },
        |ui| {
            buttons.clear();
            Grid::new("weapon-cells").show(ui, |ui| {
                for caption in captions {
                    ui.vertical(|ui| {
                        assert_eq!(ui.available_width(), 46.0);
                        buttons.push(ui.add(Button::new(caption)));
                        ui.label("Stock: unlimited");
                    });
                }
            });
        },
    );
    assert_eq!(buttons.len(), 4);
    for (index, button) in buttons.iter().enumerate() {
        assert_eq!(button.rect.min.x, (index % 2) as f32 * 54.0);
        assert!(button.rect.width() <= 46.0);
        assert!(viewport.contains_rect(button.rect));
        let caption = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == captions[index] => {
                    assert!(
                        text.galley.job.wrap.break_anywhere,
                        "a word wider than this cell requires emergency caption wrapping"
                    );
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap();
        assert!(button.rect.contains_rect(caption));
    }
}

#[test]
fn wrapped_control_rows_move_whole_buttons_and_keep_ids_on_resize() {
    let context = Context::default();
    let mut width = 150.0;
    let mut buttons = Vec::new();
    let draw = |ui: &mut Ui, width: f32, buttons: &mut Vec<Response>| {
        buttons.clear();
        let mut child = ui.new_child(
            UiBuilder::new()
                .id(Id::new("reflow-controls"))
                .max_rect(Rect::from_min_size(Pos2::ZERO, vec2(width, 160.0))),
        );
        child.horizontal_wrapped(|ui| {
            buttons.push(ui.button("Move left"));
            buttons.push(ui.button("Change fuse"));
        });
    };
    context.run_ui(RawInput::default(), |ui| draw(ui, width, &mut buttons));
    let ids: Vec<_> = buttons.iter().map(|button| button.id).collect();
    assert!(buttons[1].rect.min.y >= buttons[0].rect.max.y);
    assert_eq!(buttons[1].rect.min.x, 0.0);
    assert_eq!(buttons[0].rect.height(), buttons[1].rect.height());
    width = 320.0;
    context.run_ui(RawInput::default(), |ui| draw(ui, width, &mut buttons));
    assert_eq!(
        buttons.iter().map(|button| button.id).collect::<Vec<_>>(),
        ids
    );
    assert_eq!(buttons[0].rect.min.y, buttons[1].rect.min.y);
}

#[test]
fn scroll_to_me_does_not_reuse_stale_scroll_ancestors_after_leaving_scroll_area() {
    let context = Context::default();
    let shared_id = Id::new("relocated-widget");
    let viewport = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 80.0));

    context.run_ui(
        RawInput {
            screen_rect: Some(viewport),
            ..RawInput::default()
        },
        |ui| {
            ScrollArea::vertical()
                .id_salt("relocated-scroll-area")
                .max_height(80.0)
                .show(ui, |ui| {
                    let response = ui.interact(
                        Rect::from_min_size(pos2(0.0, 200.0), vec2(40.0, 20.0)),
                        shared_id,
                        Sense::click(),
                    );
                    response.scroll_to_me(None);
                });
        },
    );
    let actual_scroll_id = context
        .scroll_ancestors(shared_id)
        .expect("inside scroll area on frame 1")[0]
        .id;
    assert!(
        context
            .data(|data| data.get_temp::<ScrollRequest>(actual_scroll_id.with("scroll-request")))
            .is_some()
    );
    context.data_mut(|data| {
        data.remove::<ScrollRequest>(actual_scroll_id.with("scroll-request"));
    });

    context.run_ui(
        RawInput {
            screen_rect: Some(viewport),
            ..RawInput::default()
        },
        |ui| {
            let response = ui.interact(
                Rect::from_min_size(pos2(0.0, 200.0), vec2(40.0, 20.0)),
                shared_id,
                Sense::click(),
            );
            response.scroll_to_me(None);
        },
    );
    assert!(context.scroll_ancestors(shared_id).is_none());
    assert!(
        context
            .data(|data| data.get_temp::<ScrollRequest>(actual_scroll_id.with("scroll-request")))
            .is_none(),
        "widget outside any scroll area must not queue a stale scroll request"
    );
}
