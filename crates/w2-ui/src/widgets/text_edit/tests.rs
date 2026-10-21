use super::*;
use crate::test_input::*;

fn edit_state(context: &Context, id: Id) -> EditState {
    context
        .data(|data| data.get_temp::<EditState>(id.with("edit-state")))
        .unwrap()
}

#[test]
fn programmatic_select_all_preserves_unicode_until_the_focused_editor_is_replaced() {
    let context = Context::default();
    let id = Id::new("next-name");
    let other = Id::new("other-name");
    let mut text = "Wörm 🐛".to_owned();
    let mut untouched = "Retain".to_owned();
    TextEdit::select_all(&context, id);
    {
        let mut draw = |events| {
            context.run_ui(raw(events), |ui| {
                ui.add(TextEdit::singleline(&mut text).id(id));
                ui.add(TextEdit::singleline(&mut untouched).id(other));
            })
        };
        draw(vec![]);
        assert_eq!(context.memory(|memory| memory.focused()), None);
        assert_eq!(edit_state(&context, id).selection(), 0.."Wörm 🐛".len());
        context.memory_mut(|memory| memory.request_focus(id));
        draw(vec![Event::Text("Next".to_owned())]);
    }
    assert_eq!(text, "Next");
    assert_eq!(untouched, "Retain");
    // A retained editor can be selected again without rewriting its value.
    TextEdit::select_all(&context, id);
    context.run_ui(raw(vec![]), |ui| {
        ui.add(TextEdit::singleline(&mut text).id(id));
    });
    assert_eq!(text, "Next");
    assert_eq!(edit_state(&context, id).selection(), 0..4);
}

#[test]
fn partial_unicode_selection_recolors_only_paint_and_keeps_rich_wrapped_layout_and_copy() {
    const SOURCE: &str = "RED Wé iii BLACK\nCC 日é BLUE";
    fn frame(
        context: &Context,
        source: &mut &str,
        events: Vec<Event>,
    ) -> (FullOutput, Arc<Galley>) {
        let mut measured = None;
        let output = context.run_ui(raw(events), |ui| {
            ui.visuals_mut().selection.bg_fill = Color32::from_rgb(0, 0, 128);
            ui.visuals_mut().selection.stroke = Stroke::new(1.0, Color32::WHITE);
            let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, width: f32| {
                let source = buffer.as_str();
                let middle = "RED Wé ".len();
                let suffix = source.rfind("BLUE").unwrap();
                let mut job = LayoutJob::default();
                job.wrap.max_width = width;
                job.append(
                    &source[..middle],
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(18.0),
                        color: Color32::RED,
                        ..TextFormat::default()
                    },
                );
                job.append(
                    &source[middle..suffix],
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(24.0),
                        color: Color32::BLACK,
                        background: Color32::YELLOW,
                        underline: Stroke::new(1.5, Color32::GREEN),
                        ..TextFormat::default()
                    },
                );
                job.append(
                    &source[suffix..],
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(16.0),
                        color: Color32::BLUE,
                        ..TextFormat::default()
                    },
                );
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                measured = Some(galley.clone());
                galley
            };
            assert!(
                !ui.add(
                    TextEdit::multiline(source)
                        .id(Id::new("selection-colors"))
                        .desired_width(132.0)
                        .desired_rows(1)
                        .layouter(&mut layouter)
                )
                .changed()
            );
        });
        (output, measured.unwrap())
    }
    let context = Context::default();
    context.enable_accesskit();
    let id = Id::new("selection-colors");
    let mut source = SOURCE;
    let (initial, original) = frame(&context, &mut source, vec![]);
    assert!(initial.shapes.iter().any(|shape| matches!(&shape.shape,
        Shape::Text(text) if text.galley.text() == SOURCE && text.foreground_override.is_none())));
    let bytes = SOURCE.find('é').unwrap()..SOURCE.rfind('é').unwrap() + 'é'.len_utf8();
    let characters = SOURCE[..bytes.start].chars().count()..SOURCE[..bytes.end].chars().count();
    context.memory_mut(|memory| memory.request_focus(id));
    let request = action(
        id.accesskit_id(),
        accesskit::Action::SetTextSelection,
        Some(accesskit::ActionData::SetTextSelection(
            accesskit::TextSelection {
                anchor: accessible_position(SOURCE, id, bytes.start),
                focus: accessible_position(SOURCE, id, bytes.end),
            },
        )),
    );
    let (selected, measured) = frame(&context, &mut source, vec![request, Event::Copy]);
    let painted = text_shape(&selected, SOURCE).1;
    assert!(Arc::ptr_eq(&painted.galley, &measured));
    assert_eq!(
        painted.foreground_override,
        Some(TextColorOverride {
            characters: characters.clone(),
            color: Color32::WHITE,
        })
    );
    assert_eq!(painted.galley.layout_identity, original.layout_identity);
    assert_eq!(painted.galley.job.text, SOURCE);
    assert_eq!(painted.galley.job.sections[0].format.color, Color32::RED);
    assert_eq!(painted.galley.job.sections[1].format.color, Color32::BLACK);
    assert_eq!(
        painted.galley.job.sections[1].format.background,
        Color32::YELLOW
    );
    assert_eq!(painted.galley.job.sections[2].format.color, Color32::BLUE);
    assert_eq!(
        painted.galley.cursor_rect(characters.end),
        original.cursor_rect(characters.end)
    );
    let ranges = measured.selection_rects(characters.clone());
    assert!(
        ranges.len() > 2,
        "selection crosses both soft wrapping and an explicit newline"
    );
    assert_eq!(
        filled_rects(&selected, Color32::from_rgb(0, 0, 128)),
        ranges
            .iter()
            .map(|rect| rect.translate(painted.pos.to_vec2()))
            .collect::<Vec<_>>()
    );
    assert_eq!(selected.platform_output.copied_text, SOURCE[bytes.clone()]);
    let state = edit_state(&context, id);
    assert_eq!(state.selection(), bytes);
    assert_eq!(
        node(&selected, id).text_selection().unwrap().focus,
        accessible_position(SOURCE, id, state.cursor)
    );
    let (copied, _) = frame(
        &context,
        &mut source,
        vec![key(Key::A, Modifiers::CTRL), Event::Copy],
    );
    assert_eq!(copied.platform_output.copied_text, SOURCE);
    assert_eq!(source.as_bytes(), SOURCE.as_bytes());
    context.memory_mut(|memory| memory.surrender_focus(id));
    let (unfocused, _) = frame(&context, &mut source, vec![]);
    assert!(unfocused.shapes.iter().all(|shape| !matches!(&shape.shape,
        Shape::Text(text) if text.foreground_override.is_some())));
}

#[test]
fn readonly_rich_document_reveals_keyboard_caret_in_nested_viewports_and_preserves_wheel_scroll() {
    struct View {
        outer: Rect,
        inner: Rect,
        offset: Vec2,
    }
    fn frame(context: &Context, source: &mut &str, events: Vec<Event>) -> (FullOutput, View) {
        let mut view = None;
        let output = context.run_ui(raw(events), |ui| {
            let outer = ScrollArea::vertical()
                .id_salt("document-outer")
                .max_height(120.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label("Document");
                    ScrollArea::vertical()
                        .id_salt("document-inner")
                        .max_width(220.0)
                        .max_height(90.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
                                let split = text.as_str().rfind("Final").unwrap();
                                let mut job = LayoutJob::default();
                                job.wrap.max_width = width;
                                job.append(
                                    &text.as_str()[..split],
                                    0.0,
                                    TextFormat {
                                        font_id: FontId::proportional(14.0),
                                        color: Color32::WHITE,
                                        ..TextFormat::default()
                                    },
                                );
                                job.append(
                                    &text.as_str()[split..],
                                    0.0,
                                    TextFormat {
                                        font_id: FontId::proportional(32.0),
                                        color: Color32::WHITE,
                                        ..TextFormat::default()
                                    },
                                );
                                ui.fonts_mut(|fonts| fonts.layout_job(job))
                            };
                            ui.add(
                                TextEdit::multiline(source)
                                    .id(Id::new("readonly-scroll-document"))
                                    .desired_width(220.0)
                                    .desired_rows(1)
                                    .layouter(&mut layouter),
                            );
                        })
                });
            view = Some(View {
                outer: outer.inner_rect,
                inner: outer.inner.inner_rect,
                offset: outer.inner.state.offset,
            });
        });
        (output, view.unwrap())
    }
    fn settle(context: &Context, source: &mut &str) -> (FullOutput, View) {
        let mut current = frame(context, source, vec![]);
        for _ in 0..3 {
            current = frame(context, source, vec![]);
        }
        current
    }
    fn text(output: &FullOutput) -> &TextShape {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text().contains("Final 日é") => Some(text),
                _ => None,
            })
            .unwrap()
    }
    fn caret(output: &FullOutput, source: &str, state: &EditState) -> Rect {
        let text = text(output);
        text.galley
            .cursor_rect(source[..state.cursor].chars().count())
            .translate(text.pos.to_vec2())
    }
    fn visible(output: &FullOutput, view: &View, source: &str, state: &EditState) {
        let caret = caret(output, source, state);
        assert!(
            view.inner.expand(0.01).contains_rect(caret),
            "inner={:?}, caret={caret:?}",
            view.inner
        );
        assert!(
            view.outer.expand(0.01).contains_rect(caret),
            "outer={:?}, caret={caret:?}",
            view.outer
        );
    }
    let context = Context::default();
    let id = Id::new("readonly-scroll-document");
    let original = format!(
        "{}Final 日é",
        (0..24)
            .map(|row| format!("WWW iii é 日 row {row}\n"))
            .collect::<String>()
    );
    let mut source = original.as_str();
    frame(&context, &mut source, vec![]);
    context.memory_mut(|memory| memory.request_focus(id));
    let (output, view) = settle(&context, &mut source);
    let state = edit_state(&context, id);
    assert_eq!(
        state.cursor, 0,
        "new readonly keyboard focus starts at the first row"
    );
    assert_eq!(view.offset.y, 0.0);
    visible(&output, &view, source, &state);
    let first_row_height = caret(&output, source, &state).height();
    context.memory_mut(|memory| memory.surrender_focus(id));
    let point = caret(&output, source, &state).left_center() + vec2(0.1, 0.0);
    frame(&context, &mut source, click(point));
    assert_eq!(
        settle(&context, &mut source).1.offset.y,
        0.0,
        "mouse first-row focus must not reveal the huge response"
    );
    frame(&context, &mut source, vec![key(Key::End, Modifiers::CTRL)]);
    let (output, view) = settle(&context, &mut source);
    let state = edit_state(&context, id);
    assert_eq!(state.cursor, original.len());
    assert!(view.offset.y > 0.0);
    assert!(
        caret(&output, source, &state).height() > first_row_height * 1.5,
        "last-row reveal uses the actual larger rich-text row height"
    );
    visible(&output, &view, source, &state);
    frame(&context, &mut source, vec![press(Key::Home)]);
    assert_eq!(
        edit_state(&context, id).cursor,
        original.rfind('\n').unwrap() + 1,
        "plain Home retains line semantics"
    );
    frame(&context, &mut source, vec![key(Key::Home, Modifiers::CTRL)]);
    settle(&context, &mut source);
    frame(
        &context,
        &mut source,
        vec![key(Key::End, Modifiers::CTRL | Modifiers::SHIFT)],
    );
    let (output, view) = settle(&context, &mut source);
    let state = edit_state(&context, id);
    assert_eq!(state.selection(), 0..original.len());
    visible(&output, &view, source, &state);
    frame(&context, &mut source, vec![key(Key::Home, Modifiers::CTRL)]);
    let (output, view) = settle(&context, &mut source);
    let measured = &text(&output).galley;
    let start = measured.cursor_rect(0);
    let expected = measured.cursor_from_pos(pos2(
        start.min.x,
        start.center().y + view.inner.intersect(view.outer).height(),
    ));
    frame(&context, &mut source, vec![press(Key::PageDown)]);
    let (output, view) = settle(&context, &mut source);
    let state = edit_state(&context, id);
    assert_eq!(state.cursor, char_byte(&original, expected));
    assert!(state.cursor > 0 && state.cursor < original.len());
    visible(&output, &view, source, &state);
    let anchor = state.cursor;
    frame(
        &context,
        &mut source,
        vec![key(Key::PageUp, Modifiers::SHIFT)],
    );
    let (output, view) = settle(&context, &mut source);
    let state = edit_state(&context, id);
    assert_eq!(state.anchor, Some(anchor));
    assert!(state.cursor < anchor);
    visible(&output, &view, source, &state);
    frame(&context, &mut source, vec![key(Key::End, Modifiers::CTRL)]);
    settle(&context, &mut source);
    frame(&context, &mut source, vec![key(Key::Home, Modifiers::CTRL)]);
    let (_, view) = settle(&context, &mut source);
    frame(&context, &mut source, wheel_at(view.inner.center(), -40.0));
    let (_, view) = settle(&context, &mut source);
    assert!(view.offset.y >= 39.0);
    let offset = view.offset;
    assert_eq!(
        settle(&context, &mut source).1.offset,
        offset,
        "unchanged focus must preserve wheel position"
    );
    assert_eq!(edit_state(&context, id).cursor, 0);
    assert_eq!(context.memory(|memory| memory.focused()), Some(id));
    assert_eq!(source, original);
}

#[test]
fn readonly_multiline_editor_allocates_the_full_styled_galley_and_hits_its_last_row() {
    let context = Context::default();
    let raw = |events| raw_sized(vec2(400.0, 800.0), events);
    let id = Id::new("styled-guide");
    let original = "Wide WWW iii text wraps across the viewport.\né日 Unicode belongs to the same measured text.\nFinal 日é row.";
    let mut readonly = original;
    let mut response = None;
    let mut styled = single_format(TextFormat {
        font_id: FontId::proportional(22.0),
        color: Color32::WHITE,
        underline: Stroke::new(1.0, Color32::WHITE),
        ..TextFormat::default()
    });
    let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, width: f32| {
        assert!(width.is_finite() && width > 0.0 && width <= ui.ctx().content_rect().width());
        styled(ui, buffer, width)
    };
    let draw = |ui: &mut Ui,
                readonly: &mut &str,
                layouter: &mut dyn FnMut(&Ui, &dyn TextBuffer, f32) -> Arc<Galley>,
                response: &mut Option<Response>| {
        *response = Some(
            ui.add(
                TextEdit::multiline(readonly)
                    .id(id)
                    .desired_rows(1)
                    .desired_width(180.0)
                    .layouter(layouter),
            ),
        );
    };
    let output = context.run_ui(raw(vec![]), |ui| {
        draw(ui, &mut readonly, &mut layouter, &mut response)
    });
    let response = response.unwrap();
    let painted = text_shape(&output, original);
    assert!(painted.1.galley.size().y > painted.1.galley.line_height() * 2.0);
    assert!(
        response.rect.height()
            >= painted.1.galley.size().y + context.style().spacing.button_padding.y * 2.0
    );
    assert!(
        response
            .rect
            .contains_rect(painted.1.visual_bounding_rect())
    );
    assert!(
        painted
            .0
            .clip_rect
            .contains_rect(painted.1.visual_bounding_rect()),
        "complete styled guide: response={:?}, clip={:?}, galley={:?}, ink={:?}, origin={:?}",
        response.rect,
        painted.0.clip_rect,
        painted.1.galley.rect,
        painted.1.galley.ink_rect,
        painted.1.pos
    );
    let character = original[..original.rfind('é').unwrap()].chars().count();
    let point = painted.1.pos
        + painted.1.galley.cursor_position(character).to_vec2()
        + vec2(0.1, painted.1.galley.line_height() * 0.5);
    let mut next_response = None;
    context.run_ui(raw(click(point)), |ui| {
        draw(ui, &mut readonly, &mut layouter, &mut next_response)
    });
    let state = edit_state(&context, id);
    assert_eq!(state.cursor, char_byte(original, character));
    assert_eq!(readonly, original);
    assert!(!next_response.unwrap().changed());
    let mut selection_response = None;
    let selected = context.run_ui(raw(vec![key(Key::ArrowRight, Modifiers::SHIFT)]), |ui| {
        draw(ui, &mut readonly, &mut layouter, &mut selection_response)
    });
    let state = edit_state(&context, id);
    assert_eq!(&original[state.selection()], "é");
    let expected = painted.1.galley.selection_rects(character..character + 1)[0]
        .translate(painted.1.pos.to_vec2());
    assert!(
        selected
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, Shape::Rect(rect)
        if rect.fill == context.style().visuals.selection.bg_fill && rect.rect == expected)),
        "Unicode selection uses the same styled last-row geometry"
    );
    assert_eq!(readonly, original);
    assert!(!selection_response.unwrap().changed());
}

#[test]
fn readonly_document_preserves_long_words_and_exposes_their_full_extent_to_a_scroll_viewport() {
    let context = Context::default();
    let id = Id::new("overflowing-guide");
    let original = format!("{}\nFinal 日é row", "W".repeat(48));
    let mut readonly = original.as_str();
    let mut field = None;
    let mut content = Vec2::ZERO;
    let mut viewport = Rect::NOTHING;
    let mut layouter = single_format(TextFormat {
        font_id: FontId::proportional(22.0),
        color: Color32::WHITE,
        ..TextFormat::default()
    });
    let draw = |ui: &mut Ui,
                readonly: &mut &str,
                layouter: &mut dyn FnMut(&Ui, &dyn TextBuffer, f32) -> Arc<Galley>,
                field: &mut Option<Response>,
                content: &mut Vec2,
                viewport: &mut Rect| {
        let area = ScrollArea::both()
            .id_salt("guide-scroll")
            .max_width(180.0)
            .max_height(100.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                *field = Some(
                    ui.add(
                        TextEdit::multiline(readonly)
                            .id(id)
                            .desired_width(160.0)
                            .desired_rows(1)
                            .layouter(layouter),
                    ),
                );
            });
        *content = area.content_size;
        *viewport = area.inner_rect;
    };
    let output = context.run_ui(raw(vec![]), |ui| {
        draw(
            ui,
            &mut readonly,
            &mut layouter,
            &mut field,
            &mut content,
            &mut viewport,
        )
    });
    let field = field.unwrap();
    let painted = text_shape(&output, &original);
    assert!(
        !painted.1.galley.job.wrap.break_anywhere,
        "document words retain the provider's normal reflow contract"
    );
    assert_eq!(painted.1.galley.text(), original);
    assert!(content.x >= field.rect.width() && content.x > viewport.width());
    assert!(field.rect.contains_rect(painted.1.visual_bounding_rect()));
    assert!(
        !painted
            .0
            .clip_rect
            .contains_rect(painted.1.visual_bounding_rect()),
        "the viewport clips a naturally overflowing document"
    );
    let character = original
        .chars()
        .position(|character| character == '日')
        .unwrap();
    let point = painted.1.pos
        + painted.1.galley.cursor_position(character).to_vec2()
        + vec2(0.1, painted.1.galley.line_height() * 0.5);
    assert!(
        painted.0.clip_rect.contains(point),
        "last-row Unicode hit target remains visible"
    );
    let mut next = None;
    context.run_ui(raw(click(point)), |ui| {
        draw(
            ui,
            &mut readonly,
            &mut layouter,
            &mut next,
            &mut content,
            &mut viewport,
        )
    });
    let state = edit_state(&context, id);
    assert_eq!(state.cursor, char_byte(&original, character));
    assert_eq!(readonly, original);
    assert!(!next.unwrap().changed());
}

#[test]
fn focused_editor_replaces_selection_and_deletes_whole_unicode_characters() {
    let context = Context::default();
    let id = Id::new("name");
    let mut value = "Original".to_owned();
    context.memory_mut(|m| m.request_focus(id));
    context.run_ui(
        raw(vec![
            key(Key::A, Modifiers::CTRL),
            Event::Text("é日x".to_owned()),
        ]),
        |ui| {
            ui.add(TextEdit::singleline(&mut value).id(id).char_limit(2));
        },
    );
    assert_eq!(value, "é日");
    assert!(context.text_edit_focused());
    context.run_ui(raw(vec![press(Key::Backspace)]), |ui| {
        ui.add(TextEdit::singleline(&mut value).id(id).char_limit(2));
    });
    assert_eq!(value, "é");
}

#[test]
fn negative_bearing_path_text_keeps_ink_pointer_and_caret_inside_the_editor() {
    let font = FontId::proportional(14.0);
    if crate::font::font_for(&font, false).is_none() {
        return;
    }
    let (sample, measured) = ["Teams/Local.st1", "jTeams/Local.st1", "JTeams/Local.st1"]
        .into_iter()
        .find_map(|sample| {
            let galley = Fonts.layout_no_wrap(sample.to_owned(), font.clone(), Color32::WHITE);
            (galley.ink_rect.left() < 0.0).then_some((sample, galley))
        })
        .expect("available system font must exercise a negative first-glyph bearing");
    fn painted(output: &FullOutput, value: &str) -> (Rect, TextShape) {
        let (shape, text) = text_shape(output, value);
        (shape.clip_rect, text.clone())
    }
    for scale in [1.0, 2.0] {
        for width in [280.0, 70.0] {
            let context = Context::default();
            context.set_pixels_per_point(scale);
            let id = Id::new("negative-bearing-path");
            let mut value = sample.to_owned();
            context.memory_mut(|memory| memory.request_focus(id));
            let draw = |ui: &mut Ui, value: &mut String| {
                ui.style_mut().override_font_id = Some(font.clone());
                CentralPanel::default().show(ui, |ui| {
                    ui.add(TextEdit::singleline(value).id(id).desired_width(width));
                });
            };
            let home = context.run_ui(raw(vec![press(Key::Home)]), |ui| draw(ui, &mut value));
            let (clip, text) = painted(&home, &value);
            let bounds = text.visual_bounding_rect();
            assert!(bounds.left() >= clip.left() - 0.001);
            if width == 280.0 {
                assert!(clip.expand(0.001).contains_rect(bounds));
            }
            assert_eq!(text.galley.cursor_position(1), measured.cursor_position(1));
            let point = text.pos
                + text.galley.cursor_position(1).to_vec2()
                + vec2(0.0, text.galley.line_height() * 0.5);
            let click = context.run_ui(raw(click(point)), |ui| draw(ui, &mut value));
            let state = edit_state(&context, id);
            assert_eq!(state.cursor, char_byte(&value, 1));
            let (_, text) = painted(&click, &value);
            let expected = text.pos + text.galley.cursor_position(1).to_vec2();
            let actual = caret_top(&click);
            assert!((actual.x - expected.x).abs() < 0.001 && (actual.y - expected.y).abs() < 0.001);
            let end = context.run_ui(raw(vec![press(Key::End)]), |ui| draw(ui, &mut value));
            let (clip, text) = painted(&end, &value);
            let end_caret = text.pos + text.galley.cursor_position(value.chars().count()).to_vec2();
            assert!(end_caret.x >= clip.left() && end_caret.x <= clip.right());
            let home = context.run_ui(raw(vec![press(Key::Home)]), |ui| draw(ui, &mut value));
            let (clip, text) = painted(&home, &value);
            assert!(text.visual_bounding_rect().left() >= clip.left() - 0.001);
            assert_eq!(edit_state(&context, id).scroll_x, 0.0);
            assert_eq!(value, sample);
        }
    }
}

#[test]
fn proportional_editor_pointer_caret_and_unicode_selection_follow_real_glyph_edges() {
    let context = Context::default();
    let id = Id::new("proportional-editor");
    let mut value = "Wié日W".to_owned();
    let draw = |ui: &mut Ui, value: &mut String| {
        ui.style_mut().override_font_id = Some(FontId::proportional(20.0));
        ui.add(TextEdit::singleline(value).id(id).desired_width(300.0));
    };
    let initial = context.run_ui(raw(vec![]), |ui| draw(ui, &mut value));
    let (origin, galley) = {
        let text = text_shape(&initial, &value).1;
        (text.pos, text.galley.clone())
    };
    let wide = galley.cursor_position(1).x - galley.cursor_position(0).x;
    let narrow = galley.cursor_position(2).x - galley.cursor_position(1).x;
    assert!(
        wide > narrow * 2.0,
        "test needs actual proportional W/i advances"
    );
    let cursor = galley.cursor_position(3);
    let point = origin + cursor.to_vec2() + vec2(0.0, galley.line_height() / 2.0);
    let click = click(point);
    context.run_ui(raw(click), |ui| draw(ui, &mut value));
    let state = edit_state(&context, id);
    assert_eq!(state.cursor, "Wié".len());
    let selected = context.run_ui(raw(vec![key(Key::ArrowRight, Modifiers::SHIFT)]), |ui| {
        draw(ui, &mut value)
    });
    let state = edit_state(&context, id);
    assert_eq!(&value[state.selection()], "日");
    assert_eq!(value, "Wié日W");
    let fill = context.style().visuals.selection.bg_fill;
    let actual = filled_rects(&selected, fill)[0];
    let expected = galley.selection_rects(3..4)[0].translate(origin.to_vec2());
    assert!((actual.min.x - expected.min.x).abs() < 0.001);
    assert!((actual.width() - expected.width()).abs() < 0.001);
    let caret = caret_top(&selected);
    let expected = origin + galley.cursor_position(4).to_vec2();
    assert!((caret.x - expected.x).abs() < 0.001);
    assert!((caret.y - expected.y).abs() < 0.001);
}

#[test]
fn wrapped_editor_selection_uses_the_measured_visual_rows() {
    let context = Context::default();
    let id = Id::new("wrapped-proportional-editor");
    let mut value = "WiWi WiWi WiWi".to_owned();
    context.memory_mut(|memory| memory.request_focus(id));
    let draw = |ui: &mut Ui, value: &mut String| {
        ui.style_mut().override_font_id = Some(FontId::proportional(20.0));
        ui.add(
            TextEdit::multiline(value)
                .id(id)
                .desired_width(80.0)
                .desired_rows(5),
        );
    };
    let initial = context.run_ui(raw(vec![]), |ui| draw(ui, &mut value));
    let (origin, galley) = {
        let text = text_shape(&initial, &value).1;
        (text.pos, text.galley.clone())
    };
    let expected = galley.selection_rects(0..value.chars().count());
    assert!(
        expected.len() > 1,
        "narrow editor must have multiple measured rows"
    );
    let output = context.run_ui(raw(vec![key(Key::A, Modifiers::CTRL)]), |ui| {
        draw(ui, &mut value)
    });
    let fill = context.style().visuals.selection.bg_fill;
    let actual = filled_rects(&output, fill);
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        let expected = expected.translate(origin.to_vec2());
        assert!((actual.min.x - expected.min.x).abs() < 0.001);
        assert!((actual.min.y - expected.min.y).abs() < 0.001);
        assert!((actual.width() - expected.width()).abs() < 0.001);
    }
    assert_eq!(value, "WiWi WiWi WiWi");
}

#[test]
fn copy_and_cut_publish_selected_text_and_read_only_text_stays_unchanged() {
    let context = Context::default();
    let id = Id::new("copy");
    let mut text = "aé日".to_owned();
    context.memory_mut(|m| m.request_focus(id));
    let copy = context.run_ui(raw(vec![key(Key::A, Modifiers::CTRL), Event::Copy]), |ui| {
        ui.add(TextEdit::singleline(&mut text).id(id));
    });
    assert_eq!(copy.platform_output.copied_text, "aé日");
    let cut = context.run_ui(raw(vec![Event::Cut]), |ui| {
        ui.add(TextEdit::singleline(&mut text).id(id));
    });
    assert_eq!(cut.platform_output.copied_text, "aé日");
    assert_eq!(text, "");
    let mut readonly = "Guide";
    context.run_ui(raw(vec![Event::Text("replacement".to_owned())]), |ui| {
        ui.add(TextEdit::multiline(&mut readonly).id(id));
    });
    assert_eq!(readonly, "Guide");
}

#[test]
fn text_run_bounds_use_logical_coordinates_at_enlarged_interface_scale() {
    let context = Context::default();
    context.enable_accesskit();
    context.set_zoom_factor(2.0);
    let mut value = "Logical text".to_owned();
    let id = Id::new("logical-editor");
    let output = context.run_ui(raw(vec![]), |ui| {
        ui.add(TextEdit::singleline(&mut value).id(id));
    });
    // Logical cursor extent, not ink: the galley rect also covers the last
    // glyph's pixel-rounded overhang, which depends on the installed font.
    let shape = text_shape(&output, &value).1;
    let start = shape.pos.x + shape.galley.cursor_position(0).x;
    let end = shape.pos.x + shape.galley.cursor_position(value.chars().count()).x;
    let bounds = node(&output, id.with(("text-run", 0_usize)))
        .bounds()
        .unwrap();
    assert!(
        (bounds.x0 - f64::from(start)).abs() < 0.5 && (bounds.x1 - f64::from(end)).abs() < 0.5,
        "text run {bounds:?}, painted text from x {start} to {end}"
    );
}

#[test]
fn ime_commit_is_bounded_by_editor_character_limit() {
    let context = Context::default();
    let id = Id::new("ime");
    let mut value = String::new();
    context.memory_mut(|m| m.request_focus(id));
    context.run_ui(
        raw(vec![Event::Ime(ImeEvent::Commit("日本語".to_owned()))]),
        |ui| {
            ui.add(TextEdit::singleline(&mut value).id(id).char_limit(2));
        },
    );
    assert_eq!(value, "日本");
}

#[test]
fn ime_preedit_is_visible_without_mutating_text_and_uses_unicode_active_range() {
    let context = Context::default();
    context.enable_accesskit();
    let id = Id::new("composition");
    let mut value = "A".to_owned();
    context.memory_mut(|memory| memory.request_focus(id));
    let output = context.run_ui(
        raw(vec![Event::Ime(ImeEvent::Preedit {
            text: "日本語".to_owned(),
            active_range_chars: Some(1..2),
        })]),
        |ui| {
            assert!(
                !ui.add(TextEdit::singleline(&mut value).id(id).char_limit(3))
                    .changed()
            );
        },
    );
    assert_eq!(value, "A");
    let text = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "A日本語" => {
                Some((text.pos, text.galley.clone()))
            }
            _ => None,
        })
        .expect("transient composition must be drawn");
    let fill = context
        .style()
        .visuals
        .selection
        .bg_fill
        .gamma_multiply(0.35);
    let active = *filled_rects(&output, fill)
        .first()
        .expect("active composition range must be indicated");
    let expected = text.1.selection_rects(2..3)[0].translate(text.0.to_vec2());
    assert!((active.width() - expected.width()).abs() < 0.001);
    assert!((active.min.x - expected.min.x).abs() < 0.001);
    assert!(
        !output
            .platform_output
            .events
            .iter()
            .any(|event| matches!(event, OutputEvent::ValueChanged(_)))
    );
    let committed = context.run_ui(
        raw(vec![Event::Ime(ImeEvent::Commit("日本語".to_owned()))]),
        |ui| {
            assert!(
                ui.add(TextEdit::singleline(&mut value).id(id).char_limit(3))
                    .changed()
            );
        },
    );
    assert_eq!(value, "A日本");
    assert!(
        committed.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "A日本")
        )
    );
    assert!(filled_rects(&committed, fill).is_empty());
    assert!(edit_state(&context, id).composition.is_none());
}

#[test]
fn ime_disabled_or_focus_loss_discards_only_the_transient_composition() {
    let context = Context::default();
    let id = Id::new("composition-cancel");
    let mut value = "Base".to_owned();
    context.memory_mut(|memory| memory.request_focus(id));
    let preedit = || {
        Event::Ime(ImeEvent::Preedit {
            text: "段".to_owned(),
            active_range_chars: Some(0..1),
        })
    };
    context.run_ui(raw(vec![preedit()]), |ui| {
        ui.add(TextEdit::singleline(&mut value).id(id));
    });
    let disabled = context.run_ui(raw(vec![Event::Ime(ImeEvent::Disabled)]), |ui| {
        assert!(!ui.add(TextEdit::singleline(&mut value).id(id)).changed());
    });
    assert!(!disabled.shapes.iter().any(
        |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text().contains('段'))
    ));
    context.run_ui(raw(vec![preedit()]), |ui| {
        ui.add(TextEdit::singleline(&mut value).id(id));
    });
    let mut input = raw(vec![]);
    input.focused = false;
    let unfocused = context.run_ui(input, |ui| {
        assert!(!ui.add(TextEdit::singleline(&mut value).id(id)).changed());
    });
    assert!(!unfocused.shapes.iter().any(
        |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text().contains('段'))
    ));
    assert_eq!(value, "Base");
}

#[test]
fn accessible_selection_uses_line_text_runs_and_unicode_character_indices() {
    let context = Context::default();
    context.enable_accesskit();
    let id = Id::new("accessible-notes");
    let mut value = "aé\n日本".to_owned();
    context.memory_mut(|m| m.request_focus(id));
    let request = action(
        id.accesskit_id(),
        accesskit::Action::SetTextSelection,
        Some(accesskit::ActionData::SetTextSelection(
            accesskit::TextSelection {
                anchor: accesskit::TextPosition {
                    node: id.with(("text-run", 0_usize)).accesskit_id(),
                    character_index: 1,
                },
                focus: accesskit::TextPosition {
                    node: id.with(("text-run", 1_usize)).accesskit_id(),
                    character_index: 1,
                },
            },
        )),
    );
    let output = context.run_ui(raw(vec![request, Event::Copy]), |ui| {
        ui.add(TextEdit::multiline(&mut value).id(id));
    });
    assert_eq!(output.platform_output.copied_text, "é\n日");
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let editor = node(&output, id);
    assert_eq!(editor.children().len(), 2);
    for child in editor.children() {
        let run = tree.nodes.iter().find(|(node, _)| node == child).unwrap();
        assert_eq!(run.1.role(), accesskit::Role::TextRun);
        assert_eq!(
            run.1
                .character_lengths()
                .iter()
                .map(|&n| usize::from(n))
                .sum::<usize>(),
            run.1.value().unwrap().len()
        );
    }
}
