use super::*;
use crate::test_input::*;

/// Classic 12-point body/button fonts with the frontend's tight padding.
fn classic_style(ui: &mut Ui) {
    for style in [TextStyle::Body, TextStyle::Button] {
        ui.style_mut()
            .text_styles
            .insert(style, FontId::proportional(12.0));
    }
    ui.spacing_mut().button_padding = vec2(4.0, 2.0);
    ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
}

/// A child confined and clipped to `rect`.
fn fixed_row(ui: &mut Ui, id: Id, rect: Rect) -> Ui {
    let mut row = ui.new_child(UiBuilder::new().id(id).max_rect(rect));
    row.set_clip_rect(rect);
    row
}

#[test]
fn command_buttons_have_no_toggle_state_while_explicit_selectable_buttons_retain_it() {
    let context = Context::default();
    context.enable_accesskit();
    let mut clicks = 0;
    let mut draw = |events| {
        context.run_ui(raw(events), |ui| {
            clicks += usize::from(ui.add(Button::new("Apply CD order")).clicked());
            ui.add(Button::selectable(false, "Unselected track"));
            ui.add(Button::selectable(true, "Selected track"));
            ui.add(Button::new("Explicit false").selected(false));
        })
    };
    let output = draw(vec![]);
    for (label, selected) in [
        ("Apply CD order", None),
        ("Unselected track", Some(false)),
        ("Selected track", Some(true)),
        ("Explicit false", Some(false)),
    ] {
        let node = labeled(&output, label).1;
        assert_eq!(node.role(), accesskit::Role::Button);
        assert_eq!(node.is_selected(), None);
        assert_eq!(node.toggled(), selected.map(toggled));
        assert!(node.supports_action(accesskit::Action::Click));
    }
    let command = labeled(&output, "Apply CD order").0;
    draw(vec![action(command, accesskit::Action::Click, None)]);
    assert_eq!(clicks, 1);
}

#[test]
fn check_and_radio_indicators_use_classic_sunken_white_glyphs() {
    let context = Context::default();
    let mut checked = true;
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.add(Checkbox::new(&mut checked, "Loop samples"));
        ui.add(RadioButton::new(true, "Gradient sky."));
    });
    let white_box = filled_rects(&output, Color32::WHITE)
        .iter()
        .any(|rect| rect.size() == vec2(13.0, 13.0));
    assert!(white_box);
    let ticks = output
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(&clipped.shape,
        Shape::LineSegment { stroke, .. } if stroke.color == Color32::BLACK && stroke.width == 2.0)
        })
        .count();
    assert_eq!(ticks, 2);
    let circle = |fill, radius| {
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape,
            Shape::Circle(circle) if circle.fill == fill && circle.radius == radius)
        })
    };
    assert!(circle(Color32::WHITE, 6.0) && circle(Color32::BLACK, 2.0));
}

#[test]
fn slider_paints_a_narrow_sunken_channel_and_raised_white_thumb_at_its_value() {
    let context = Context::default();
    let mut value = 50;
    let mut slider = Rect::NOTHING;
    let output = context.run_ui(RawInput::default(), |ui| {
        ui.spacing_mut().slider_width = 111.0;
        slider = ui.add(Slider::new(&mut value, 0..=100)).rect;
    });
    let channel = filled_rects(&output, Color32::from_gray(174))[0];
    assert_eq!(channel.height(), 4.0);
    assert_eq!(channel.center(), slider.center());
    let thumb = *filled_rects(&output, Color32::WHITE)
        .iter()
        .find(|rect| rect.width() == 11.0)
        .expect("thumb");
    // Half of the 100-pixel travel from the slider's left edge.
    assert_eq!(thumb.min.x, slider.min.x + 50.0);
    assert!(thumb.height() <= slider.height());
}

#[test]
fn explicit_id_undo_redo_buttons_wrap_whole_and_keep_focus_across_transient_controls() {
    let context = Context::default();
    let undo = Id::new("terrain-undo-scope").with(0_u64);
    let redo = Id::new("terrain-redo-scope").with(0_u64);
    let input = |events| raw_sized(vec2(180.0, 240.0), events);
    let draw = |ui: &mut Ui, transient: bool, undo_enabled: bool, responses: &mut Vec<Response>| {
        responses.clear();
        ui.horizontal_wrapped(|ui| {
            if transient {
                ui.add_enabled(false, Button::new("Working…"));
            }
            responses.push(ui.add_enabled(
                undo_enabled,
                Button::new("Undo terrain change").id(undo).wrap(),
            ));
            responses.push(ui.add(Button::new("Redo terrain change").id(redo).wrap()));
        });
    };
    let mut responses = Vec::new();
    context.run_ui(input(vec![]), |ui| draw(ui, false, true, &mut responses));
    assert!(
        responses[1].rect.min.y >= responses[0].rect.max.y,
        "complete Undo and Redo buttons reflow to separate rows before painting"
    );
    context.memory_mut(|memory| memory.request_focus(redo));
    for (transient, undo_enabled) in [(true, false), (true, true), (false, true)] {
        let output = context.run_ui(input(vec![]), |ui| {
            draw(ui, transient, undo_enabled, &mut responses)
        });
        assert_eq!(
            responses
                .iter()
                .map(|response| response.id)
                .collect::<Vec<_>>(),
            [undo, redo]
        );
        assert_eq!(context.memory(|memory| memory.focused()), Some(redo));
        assert!(context.memory(|memory| memory.focusable.contains(&redo)));
        assert_eq!(
            context.memory(|memory| memory.focusable.contains(&undo)),
            undo_enabled
        );
        for (response, caption) in responses
            .iter()
            .zip(["Undo terrain change", "Redo terrain change"])
        {
            assert!(context.content_rect().contains_rect(response.rect));
            assert!(response.interact_rect.contains_rect(response.rect));
            let text = text_shape(&output, caption).1;
            assert!(response.rect.contains_rect(text.visual_bounding_rect()));
        }
    }
    context.run_ui(input(vec![press(Key::Tab)]), |ui| {
        draw(ui, false, true, &mut responses)
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(undo));
}

#[test]
fn heading_button_resolves_current_semantic_style_before_explicit_size() {
    let context = Context::default();
    let input = || raw_sized(vec2(1200.0, 400.0), vec![]);
    let mut original = None;
    context.run_ui(input(), |ui| {
        original = Some(ui.button(RichText::new("Play").heading()));
    });
    let original = original.unwrap();
    let mut heading = None;
    let mut explicit = Vec::new();
    let output = context.run_ui(input(), |ui| {
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(64.0));
        heading = Some(ui.button(RichText::new("Play").heading()));
        explicit.push(ui.button(RichText::new("Sized heading").size(18.0).heading()));
        explicit.push(ui.button(RichText::new("Sized heading").heading().size(18.0)));
    });
    let heading = heading.unwrap();
    assert_eq!(heading.id, original.id);
    assert!(heading.rect.width() > original.rect.width() * 2.0);
    assert!(heading.rect.height() > original.rect.height() * 2.0);
    let captions = texts(&output);
    assert_eq!(captions.len(), 3);
    let sized = |caption: &TextShape, size| {
        caption
            .galley
            .job
            .sections
            .iter()
            .all(|section| section.format.font_id.size == size)
    };
    assert!(sized(captions[0], 64.0));
    assert!(
        heading
            .rect
            .contains_rect(captions[0].visual_bounding_rect())
    );
    for (response, caption) in explicit.iter().zip(&captions[1..]) {
        assert!(sized(caption, 18.0));
        assert!(response.rect.contains_rect(caption.visual_bounding_rect()));
    }
    // The two builder orders reach the same size by different float steps.
    let difference = explicit[0].rect.size() - explicit[1].rect.size();
    assert!(
        difference.x.abs() < 0.001 && difference.y.abs() < 0.001,
        "explicit size wins in either builder order: {:?} {:?}",
        explicit[0].rect.size(),
        explicit[1].rect.size()
    );
}

#[test]
fn fixed_size_button_wraps_caption_before_reserving_its_rectangle() {
    let context = Context::default();
    let labels = ["Back to setup", "WWW iii WWW iii"];
    let mut buttons = Vec::new();
    let mut natural = Rect::NOTHING;
    let output = context.run_ui(raw_sized(vec2(1250.0, 300.0), vec![]), |ui| {
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.0));
        ui.spacing_mut().button_padding = vec2(4.0, 0.0);
        for caption in labels {
            buttons.push(ui.add_sized([100.0, 36.0], Button::new(caption)));
        }
        natural = ui.button(labels[1]).rect;
    });
    let captions = texts(&output);
    for (index, button) in buttons.iter().enumerate() {
        assert_eq!(button.rect.size(), vec2(100.0, 36.0));
        assert_eq!(captions[index].galley.text(), labels[index]);
        assert!(
            button
                .rect
                .contains_rect(captions[index].visual_bounding_rect())
        );
    }
    assert!(captions[1].galley.size().y > captions[1].galley.line_height());
    assert!(
        natural.width() > 100.0,
        "ordinary buttons retain their natural width"
    );
    assert!(natural.contains_rect(captions[2].visual_bounding_rect()));
}

#[test]
fn pointer_activation_obeys_disabled_control_and_uses_one_response() {
    let context = Context::default();
    let mut bounds = Rect::NOTHING;
    context.run_ui(raw(vec![]), |ui| {
        bounds = ui.button("Start match").rect;
    });
    let events = click(bounds.center());
    let mut clicks = 0;
    context.run_ui(raw(events.clone()), |ui| {
        clicks += usize::from(ui.button("Start match").clicked());
    });
    assert_eq!(clicks, 1);
    context.run_ui(raw(events), |ui| {
        assert!(!ui.add_enabled(false, Button::new("Start match")).clicked());
    });
}

#[test]
fn control_indicators_leave_caption_galleys_undecorated() {
    let context = Context::default();
    let mut checked = true;
    let output = context.run_ui(raw(vec![]), |ui| {
        ui.checkbox(&mut checked, "Smooth motion");
        ui.add(RadioButton::new(true, "Human"));
        ui.collapsing("Teams and schemes", |_| {});
    });
    let captions: Vec<_> = texts(&output)
        .iter()
        .map(|text| text.galley.text())
        .collect();
    assert_eq!(captions, ["Smooth motion", "Human", "Teams and schemes"]);
    let painted = |circle: bool| {
        output.shapes.iter().any(|clipped| match clipped.shape {
            Shape::Circle(_) => circle,
            Shape::Path(_) => !circle,
            _ => false,
        })
    };
    assert!(painted(true) && painted(false));
}

#[test]
fn classic_font_and_padding_fit_editor_and_selector_content_inside_24_pixel_rows() {
    let context = Context::default();
    let mut text = "Classic field".to_owned();
    let mut number = 12_i32;
    let mut checked = true;
    let output = context.run_ui(raw(vec![]), |ui| {
        classic_style(ui);
        for row in 0..4 {
            let rect = Rect::from_min_size(pos2(10.0, 10.0 + row as f32 * 32.0), vec2(300.0, 24.0));
            let mut child = fixed_row(ui, ui.id().with(("classic-row", row)), rect);
            let response = match row {
                0 => child.add(TextEdit::singleline(&mut text)),
                1 => child.add(DragValue::new(&mut number)),
                2 => {
                    ComboBox::from_id_salt("classic-combo")
                        .selected_text("Classic selection")
                        .show_ui(&mut child, |_| {})
                        .response
                }
                _ => child.checkbox(&mut checked, "Classic checkbox"),
            };
            assert!(rect.contains_rect(response.rect));
            assert!(response.interact_rect.contains_rect(response.rect));
            let measured = child
                .painter()
                .layout_no_wrap(
                    "M".to_owned(),
                    FontId::proportional(12.0),
                    child.visuals().text_color(),
                )
                .size()
                .y;
            let expected = if row == 3 {
                measured.max(child.spacing().icon_width)
            } else {
                measured + child.spacing().button_padding.y * 2.0
            }
            .max(child.spacing().interact_size.y);
            assert_eq!(response.rect.height(), expected);
        }
    });
    for shape in output.shapes {
        if let Shape::Text(text) = shape.shape {
            assert!(shape.clip_rect.contains_rect(text.visual_bounding_rect()));
            assert!(
                text.galley
                    .job
                    .sections
                    .iter()
                    .all(|section| section.format.font_id.size == 12.0)
            );
        }
    }
    assert_eq!(
        (text.as_str(), number, checked),
        ("Classic field", 12, true)
    );
}

#[test]
fn six_classic_video_radios_fit_fixed_rows_and_share_keyboard_and_semantic_selection() {
    let context = Context::default();
    context.enable_accesskit();
    context.set_zoom_factor(2.0);
    let labels = [
        "Level 1: no background, one water layer",
        "Level 2: no background, limited water",
        "Level 3: coloured background, more water",
        "Level 4: gradient background, more water",
        "Level 5: gradient background, wind direction",
        "Level 6: full detail, parallax background",
    ];
    let mut selected = 3_usize;
    let mut radios = Vec::new();
    let draw = |ui: &mut Ui, selected: &mut usize, radios: &mut Vec<Id>| {
        radios.clear();
        classic_style(ui);
        for (index, label) in labels.iter().enumerate() {
            let bounds =
                Rect::from_min_size(pos2(10.0, 5.0 + index as f32 * 36.0), vec2(266.0, 32.0));
            let mut row = fixed_row(ui, Id::new(("video-radio", index)), bounds);
            let response = row.radio_value(selected, index, *label);
            assert!(
                bounds.contains_rect(response.rect),
                "radio caption must determine a fitting intrinsic size"
            );
            assert!(response.interact_rect.contains_rect(response.rect));
            radios.push(response.id);
        }
    };
    let initial = context.run_ui(raw(vec![]), |ui| draw(ui, &mut selected, &mut radios));
    for shape in &initial.shapes {
        if let Shape::Text(text) = &shape.shape {
            assert!(shape.clip_rect.contains_rect(text.visual_bounding_rect()));
        }
    }
    for index in 0..6 {
        let id = radios[index];
        let event = if index % 2 == 0 {
            context.memory_mut(|memory| memory.request_focus(id));
            press(Key::Enter)
        } else {
            action(id.accesskit_id(), accesskit::Action::Click, None)
        };
        context.run_ui(raw(vec![event]), |ui| draw(ui, &mut selected, &mut radios));
        assert_eq!(selected, index);
        let settled = context.run_ui(raw(vec![]), |ui| draw(ui, &mut selected, &mut radios));
        for (other, label) in labels.iter().enumerate() {
            let node = labeled(&settled, label).1;
            assert_eq!(node.role(), accesskit::Role::RadioButton);
            assert!(!node.is_disabled());
            assert_eq!(node.toggled(), Some(toggled(other == index)));
        }
    }
}

#[test]
fn numeric_editor_keeps_incomplete_draft_until_it_is_a_number() {
    let context = Context::default();
    let draw = |events, value: &mut i32| {
        let mut id = Id::NULL;
        context.run_ui(raw(events), |ui| {
            id = ui.add(DragValue::new(value).range(-100..=100)).id;
        });
        id
    };
    let mut value = 7_i32;
    let editor = draw(vec![], &mut value);
    context.memory_mut(|m| m.request_focus(editor));
    let select_all = key(Key::A, Modifiers::CTRL);
    draw(vec![select_all, Event::Text("-".to_owned())], &mut value);
    assert_eq!(value, 7);
    draw(vec![Event::Text("2".to_owned())], &mut value);
    assert_eq!(value, -2);
}

#[test]
fn focused_slider_handles_keyboard_steps_and_bounds() {
    let context = Context::default();
    let mut value = 4_u8;
    let mut slider = Id::NULL;
    context.run_ui(raw(vec![]), |ui| {
        slider = ui.add(Slider::new(&mut value, 0..=5)).id;
    });
    context.memory_mut(|m| m.request_focus(slider));
    for changed in [true, false] {
        context.run_ui(raw(vec![press(Key::ArrowRight)]), |ui| {
            assert_eq!(ui.add(Slider::new(&mut value, 0..=5)).changed(), changed);
        });
        assert_eq!(value, 5);
    }
}

#[test]
fn imported_numeric_words_are_preserved_until_an_explicit_edit() {
    let context = Context::default();
    let draw = |events, (signed, word, count, drag): &mut (i32, u32, u8, i32)| {
        let mut slider = Id::NULL;
        context.run_ui(raw(events), |ui| {
            slider = ui
                .add(Slider::new(signed, 0..=100).clamping(SliderClamping::Edits))
                .id;
            ui.add(Slider::new(word, 0..=100));
            ui.add(Slider::new(count, 1..=3).clamping(SliderClamping::Edits));
            ui.add(DragValue::new(drag).range(0..=100));
        });
        slider
    };
    let mut values = (-80, 0xdead_beef, 4, 700);
    let mut slider = Id::NULL;
    for _ in 0..3 {
        slider = draw(vec![], &mut values);
    }
    assert_eq!(values, (-80, 0xdead_beef, 4, 700));
    context.memory_mut(|memory| memory.request_focus(slider));
    draw(vec![press(Key::ArrowRight)], &mut values);
    assert_eq!(values, (0, 0xdead_beef, 4, 700));
}
