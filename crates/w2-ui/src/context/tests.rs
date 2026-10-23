use super::*;
#[test]
fn actual_disclosure_keeps_its_name_expanded_state_and_semantic_activation() {
    let context = Context::default();
    context.enable_accesskit();
    let draw = |events| {
        context.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                crate::CollapsingHeader::new("Additional retained fields").show(ui, |ui| {
                    ui.label("Retained field value");
                });
            },
        )
    };
    let initial = draw(vec![]);
    let tree = initial.platform_output.accesskit_update.unwrap();
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Additional retained fields"))
        .unwrap();
    assert_eq!(node.role(), accesskit::Role::Button);
    assert_eq!(node.is_expanded(), Some(false));
    assert_eq!(node.toggled(), None);
    assert!(node.supports_action(accesskit::Action::Click));
    assert!(node.supports_action(accesskit::Action::Focus));
    let opened = draw(vec![Event::AccessKitActionRequest(
        accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: *id,
            data: None,
        },
    )]);
    let tree = opened.platform_output.accesskit_update.unwrap();
    let node = &tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Additional retained fields"))
        .unwrap()
        .1;
    assert_eq!(node.role(), accesskit::Role::Button);
    assert_eq!(node.is_expanded(), Some(true));
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.role() == accesskit::Role::Label
                && node.value() == Some("Retained field value"))
    );
}

#[test]
fn focus_events_describe_only_the_final_live_control_in_a_dynamic_layout() {
    let context = Context::default();
    let mut first = Id::NULL;
    let mut second = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        ui.push_id("commands", |ui| {
            let start = ui.button("Start charge");
            first = start.id;
            second = ui.button("Fire").id;
            start.request_focus();
        });
    });
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.push_id("commands", |ui| {
            let start = ui.button("Start charge");
            // A transient request is superseded after this widget's
            // WidgetInfo has already been registered.
            ui.ctx().memory_mut(|memory| memory.request_focus(second));
            ui.button("Fire");
            start.request_focus();
        });
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(first));
    assert!(
        !output
            .platform_output
            .events
            .iter()
            .any(|event| matches!(event, OutputEvent::FocusGained(_)))
    );
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.push_id("commands", |ui| {
            ui.button("Start charge");
            ui.button("Fire").request_focus();
        });
    });
    let gained: Vec<_> = output
        .platform_output
        .events
        .iter()
        .filter_map(|event| match event {
            OutputEvent::FocusGained(info) => info.label.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(gained, ["Fire"]);
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.push_id("commands", |ui| {
            ui.button("Start charge");
        });
    });
    assert_eq!(context.memory(|memory| memory.focused()), None);
    assert!(
        !output
            .platform_output
            .events
            .iter()
            .any(|event| matches!(event, OutputEvent::FocusGained(_)))
    );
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
            ui.push_id("commands", |ui| {
                ui.button("Start charge");
            });
        },
    );
    assert_eq!(context.memory(|memory| memory.focused()), Some(first));
    context.run_ui(RawInput::default(), |ui| {
        ui.push_id("commands", |ui| {
            ui.add_enabled(false, Button::new("Start charge"));
        });
    });
    assert_eq!(context.memory(|memory| memory.focused()), None);
}
#[test]
fn focused_drawing_canvas_retains_its_own_space_gesture() {
    let context = Context::default();
    let mut id = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        let (_, response) = ui.allocate_exact_size(vec2(100.0, 100.0), Sense::click_and_drag());
        id = response.id;
        response.request_focus();
    });
    let mut painted = false;
    context.run_ui(
        RawInput {
            events: vec![Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        },
        |ui| {
            let (_, response) = ui.allocate_exact_size(vec2(100.0, 100.0), Sense::click_and_drag());
            assert_eq!(response.id, id);
            assert!(response.has_focus());
            assert!(!response.clicked());
            painted = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
        },
    );
    assert!(painted);
}
#[test]
fn keyboard_ownership_includes_focused_buttons_and_expires_with_the_control() {
    let context = Context::default();
    context.run_ui(RawInput::default(), |ui| {
        ui.button("Return to live match").request_focus();
    });
    assert!(context.wants_keyboard_input());
    assert!(!context.text_edit_focused());
    context.run_ui(RawInput::default(), |ui| {
        ui.label("No interactive controls");
    });
    assert!(!context.wants_keyboard_input());
}
#[test]
fn response_records_and_cached_textures_do_not_retain_their_parent_context() {
    let context = Context::default();
    let weak = Arc::downgrade(&context.0);
    let mut output = context.run_ui(RawInput::default(), |ui| {
        ui.button("Focus");
        let texture = ui.ctx().load_texture(
            "owned",
            ColorImage::filled([2, 2], Color32::RED),
            TextureOptions::NEAREST,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new("cached texture"), texture));
    });
    output.textures_delta.clear();
    drop(output);
    drop(context);
    assert!(weak.upgrade().is_none());
}
#[test]
fn texture_last_handle_releases_registry_and_partial_patches_preserve_other_pixels() {
    let context = Context::default();
    let mut texture = context.load_texture(
        "owned",
        ColorImage::filled([2, 2], Color32::RED),
        TextureOptions::NEAREST,
    );
    let id = texture.id();
    let retained = texture.clone();
    texture.set_partial(
        [1, 0],
        ColorImage::filled([1, 1], Color32::BLUE),
        TextureOptions::NEAREST,
    );
    assert_eq!(
        context.texture(id).unwrap().pixels,
        vec![Color32::RED, Color32::BLUE, Color32::RED, Color32::RED]
    );
    drop(texture);
    assert!(context.texture(id).is_some());
    drop(retained);
    assert!(context.texture(id).is_none());
    assert!(
        context
            .tex_manager()
            .write()
            .take_delta()
            .free
            .contains(&id)
    );
}
#[test]
fn canceling_deferred_focus_does_not_move_the_selected_control() {
    let mut memory = Memory {
        previous_focusable: vec![Id::new(1), Id::new(2)],
        ..Memory::default()
    };
    memory.request_focus(Id::new(1));
    memory.move_focus(FocusDirection::None);
    assert_eq!(memory.focused(), Some(Id::new(1)));
}
#[test]
fn semantic_list_retains_its_children_and_logical_bounds_at_zoom() {
    let context = Context::default();
    context.enable_accesskit();
    context.set_zoom_factor(2.0);
    let mut item = Id::NULL;
    let mut list = Id::NULL;
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.scope(|ui| {
            item = ui.button("Selected weapon").id;
            list = ui.response().id;
            ui.ctx().accesskit_node_builder(list, |node| {
                node.set_role(accesskit::Role::ListBox);
                node.set_label("Weapons");
            });
        });
    });
    let update = output.platform_output.accesskit_update.unwrap();
    let node = |id: Id| {
        &update
            .nodes
            .iter()
            .find(|(key, _)| *key == id.accesskit_id())
            .unwrap()
            .1
    };
    assert!(node(list).children().contains(&item.accesskit_id()));
    let response = context.read_response(item).unwrap();
    let bounds = node(item).bounds().unwrap();
    assert!((bounds.width() - f64::from(response.rect.width())).abs() < 0.0001);
    assert!((bounds.height() - f64::from(response.rect.height())).abs() < 0.0001);
}
#[test]
fn widget_added_again_from_a_child_ui_has_one_semantic_parent() {
    let context = Context::default();
    context.enable_accesskit();
    let id = Id::new("folder-field");
    let mut text = String::from("C:\\Games\\Worms 2");
    let output = context.run_ui(RawInput::default(), |ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 24.0));
        ui.interact(rect, id, Sense::click());
        let mut child = ui.new_child(crate::UiBuilder::new().max_rect(rect).id_salt(id));
        child.add(crate::TextEdit::singleline(&mut text).id(id));
    });
    let update = output.platform_output.accesskit_update.unwrap();
    let parents = update
        .nodes
        .iter()
        .filter(|(_, node)| node.children().contains(&id.accesskit_id()))
        .count();
    // AccessKit's Windows adapter panics on a child listed by two parents.
    assert_eq!(parents, 1);
}
#[test]
fn closing_modal_allows_guarded_caller_focus_restoration() {
    let context = Context::default();
    let mut caller = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        caller = ui.button("Open dialog").id;
        Modal::new(Id::new("dialog")).show(ui.ctx(), |ui| {
            ui.button("Dialog action").request_focus();
        });
    });
    context.run_ui(RawInput::default(), |ui| {
        let response = ui.button("Open dialog");
        if response.enabled() {
            response.request_focus();
        }
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(caller));
    assert!(context.memory(|memory| memory.top_modal_layer()).is_none());
}
#[test]
fn modal_teardown_restores_guarded_focus_without_replaying_activation() {
    let context = Context::default();
    let mut caller = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        caller = ui.button("Caller").id;
        Modal::new(Id::new("teardown-dialog")).show(ui.ctx(), |ui| {
            ui.button("Dialog action").request_focus();
        });
    });
    let mut passes = 0;
    let mut activations = 0;
    context.run_ui(
        RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        },
        |ui| {
            passes += 1;
            let response = ui.button("Caller");
            if response.enabled() {
                response.request_focus();
            }
            activations += usize::from(response.clicked());
        },
    );
    assert_eq!(passes, 2);
    assert_eq!(activations, 0);
    assert_eq!(context.memory(|memory| memory.focused()), Some(caller));
    assert!(context.read_response(caller).unwrap().enabled());
}
#[test]
fn modal_return_focus_survives_a_consumed_enabled_guard_in_one_or_two_passes() {
    for max_passes in [1, 2] {
        let context = Context::default();
        context.options_mut(|options| options.max_passes = NonZeroUsize::new(max_passes).unwrap());
        let mut caller = Id::NULL;
        let mut opened = false;
        context.run_ui(RawInput::default(), |ui| {
            let response = ui.button("Open sound selection");
            caller = response.id;
            if !opened {
                response.request_focus();
                opened = true;
                ui.ctx()
                    .request_discard("opening layout needs another pass");
            }
            Modal::new(Id::new("sound-selection")).show(ui.ctx(), |ui| {
                ui.button("Cancel sound selection").request_focus();
            });
        });
        let mut restore = true;
        let mut guarded_requests = 0;
        let mut activations = 0;
        let output = context.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..RawInput::default()
            },
            |ui| {
                let response = ui.button("Open sound selection");
                // The real frontend consumes its restoration flag before
                // checking the response's modal-captured enabled state.
                if std::mem::take(&mut restore) && response.enabled() {
                    guarded_requests += 1;
                    response.request_focus();
                }
                activations += usize::from(response.clicked());
            },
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
            "restored focus event uses final enabled state"
        );
        assert!(!restore);
        assert_eq!(guarded_requests, 0);
        assert_eq!(activations, 0);
        assert_eq!(context.memory(|memory| memory.focused()), Some(caller));
        assert!(context.read_response(caller).unwrap().enabled());
        assert!(context.memory(|memory| memory.top_modal_layer()).is_none());
        // Recovered Tab order must also work after a one-pass teardown.
        assert_eq!(
            context.memory(|memory| memory.focusable.clone()),
            vec![caller]
        );
    }
}
#[test]
fn modal_return_focus_preserves_an_explicit_choice_and_waits_for_disabled_callers() {
    for explicit_choice in [false, true] {
        let context = Context::default();
        context.options_mut(|options| options.max_passes = NonZeroUsize::new(1).unwrap());
        let mut origin = Id::NULL;
        let mut other = Id::NULL;
        context.run_ui(RawInput::default(), |ui| {
            let caller = ui.button("Open metadata");
            origin = caller.id;
            caller.request_focus();
            other = ui.button("Other action").id;
            Modal::new(Id::new("metadata")).show(ui.ctx(), |ui| {
                ui.button("Cancel metadata").request_focus();
            });
        });
        context.run_ui(RawInput::default(), |ui| {
            ui.add_enabled(false, Button::new("Open metadata"));
            let response = ui.button("Other action");
            if explicit_choice {
                assert!(
                    !response.enabled(),
                    "previous modal still captures this layout"
                );
                response.request_focus();
            }
        });
        if explicit_choice {
            assert_eq!(context.memory(|memory| memory.focused()), Some(other));
        } else {
            assert_ne!(context.memory(|memory| memory.focused()), Some(origin));
        }
        context.run_ui(RawInput::default(), |ui| {
            ui.button("Open metadata");
            ui.button("Other action");
        });
        assert_eq!(
            context.memory(|memory| memory.focused()),
            Some(if explicit_choice { other } else { origin })
        );
    }
}
#[test]
fn replacement_and_nested_modals_restore_the_original_caller_only_after_the_last_modal() {
    let context = Context::default();
    let mut origin = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        let caller = ui.button("Bank library and metadata");
        origin = caller.id;
        caller.request_focus();
        Modal::new(Id::new("bank-files")).show(ui.ctx(), |ui| {
            ui.button("Edit bank metadata").request_focus();
        });
    });
    context.run_ui(RawInput::default(), |ui| {
        ui.button("Bank library and metadata");
        // The files dialog is replaced by the metadata form, so its
        // disappearing action is not a valid final return target.
        Modal::new(Id::new("bank-metadata")).show(ui.ctx(), |ui| {
            ui.button("Cancel metadata").request_focus();
            Modal::new(Id::new("confirm-metadata")).show(ui.ctx(), |ui| {
                ui.button("Keep existing metadata").request_focus();
            });
        });
    });
    let mut conservative = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        ui.button("Bank library and metadata");
        Modal::new(Id::new("bank-metadata")).show(ui.ctx(), |ui| {
            let cancel = ui.button("Cancel metadata");
            conservative = cancel.id;
            cancel.request_focus();
        });
    });
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(conservative)
    );
    context.run_ui(RawInput::default(), |ui| {
        ui.button("Bank library and metadata");
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(origin));
}
#[test]
fn one_enter_cannot_activate_a_second_control_after_focus_changes() {
    let context = Context::default();
    let mut first = Id::NULL;
    context.run_ui(RawInput::default(), |ui| {
        first = ui.button("First").id;
        ui.button("Second");
    });
    context.memory_mut(|memory| memory.request_focus(first));
    let mut clicked = [false; 2];
    context.run_ui(
        RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            clicked[0] = ui.button("First").clicked();
            if clicked[0] {
                ui.ctx()
                    .memory_mut(|memory| memory.request_focus(ui.next_auto_id()));
            }
            clicked[1] = ui.button("Second").clicked();
        },
    );
    assert_eq!(clicked, [true, false]);
}
#[test]
fn modal_tab_order_contains_only_its_controls_after_entry() {
    let context = Context::default();
    context.enable_accesskit();
    let mut background = Id::NULL;
    let mut first = Id::NULL;
    let mut second = Id::NULL;
    let mut draw = |ui: &mut Ui| {
        background = ui.button("Background action").id;
        Modal::new(Id::new("focus-modal")).show(ui.ctx(), |ui| {
            first = ui.button("First action").id;
            second = ui.button("Second action").id;
        });
    };
    let mut output = context.run_ui(RawInput::default(), &mut draw);
    output.textures_delta.clear();
    context.memory_mut(|memory| memory.request_focus(first));
    for expected in [second, first, second] {
        let mut output = context.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                ui.button("Background action");
                Modal::new(Id::new("focus-modal")).show(ui.ctx(), |ui| {
                    ui.button("First action");
                    ui.button("Second action");
                });
            },
        );
        output.textures_delta.clear();
        assert_eq!(context.memory(|memory| memory.focused()), Some(expected));
        assert_ne!(expected, background);
        assert!(
            output
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes
                .iter()
                .any(|(id, node)| { *id == background.accesskit_id() && node.is_disabled() })
        );
    }
}
#[test]
fn discarded_layout_passes_have_distinct_identity_inside_the_same_frame() {
    let context = Context::default();
    context.options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(2).unwrap());
    let mut seen = Vec::new();
    context.run_ui(RawInput::default(), |ui| {
        seen.push((context.cumulative_frame_nr(), context.cumulative_pass_nr()));
        ui.label("A real layout declaration");
        if seen.len() == 1 {
            context.request_discard("Exercise second layout pass");
        }
    });
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, seen[1].0);
    assert_eq!(seen[0].1 + 1, seen[1].1);
    let next = context.run_ui(RawInput::default(), |ui| {
        ui.label("Next frame");
    });
    assert!(!next.shapes.is_empty());
    assert_eq!(context.cumulative_frame_nr(), seen[1].0 + 1);
    assert_eq!(context.cumulative_pass_nr(), seen[1].1 + 1);
}
