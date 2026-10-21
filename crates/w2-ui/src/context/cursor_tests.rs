use super::*;

fn pointer_at(point: Pos2) -> RawInput {
    RawInput {
        events: vec![Event::PointerMoved(point)],
        ..RawInput::default()
    }
}
fn edit(ui: &mut Ui, enabled: bool, interactive: bool) -> Rect {
    let mut text = String::from("Team name");
    ui.add_enabled(
        enabled,
        TextEdit::singleline(&mut text)
            .id(Id::new("synthetic-field"))
            .interactive(interactive),
    )
    .rect
}
fn cursor(context: &Context, input: RawInput, ui: impl FnMut(&mut Ui)) -> CursorIcon {
    context.run_ui(input, ui).platform_output.cursor_icon
}

#[test]
fn hovered_editable_text_uses_the_ibeam_and_leaving_restores_the_arrow() {
    let context = Context::default();
    let mut rect = Rect::NOTHING;
    let none = cursor(&context, RawInput::default(), |ui| {
        rect = edit(ui, true, true)
    });
    assert_eq!(none, CursorIcon::Default);
    let over = cursor(&context, pointer_at(rect.center()), |ui| {
        edit(ui, true, true);
    });
    assert_eq!(over, CursorIcon::Text);
    let outside = rect.right_bottom() + vec2(40.0, 40.0);
    let away = cursor(&context, pointer_at(outside), |ui| {
        edit(ui, true, true);
    });
    assert_eq!(away, CursorIcon::Default);
}

#[test]
fn disabled_or_non_interactive_text_keeps_the_arrow() {
    let context = Context::default();
    let mut rect = Rect::NOTHING;
    context.run_ui(RawInput::default(), |ui| rect = edit(ui, true, true));
    let disabled = cursor(&context, pointer_at(rect.center()), |ui| {
        edit(ui, false, true);
    });
    assert_eq!(disabled, CursorIcon::Default);
    let display = cursor(&context, pointer_at(rect.center()), |ui| {
        edit(ui, true, false);
    });
    assert_eq!(display, CursorIcon::Default);
}

#[test]
fn busy_pass_shows_wait_over_text_and_expires_with_that_pass() {
    let context = Context::default();
    let mut rect = Rect::NOTHING;
    context.run_ui(RawInput::default(), |ui| rect = edit(ui, true, true));
    let busy = cursor(&context, pointer_at(rect.center()), |ui| {
        edit(ui, true, true);
        ui.ctx().set_cursor_wait();
    });
    assert_eq!(busy, CursorIcon::Wait);
    let idle = cursor(&context, pointer_at(rect.center()), |ui| {
        edit(ui, true, true);
    });
    assert_eq!(idle, CursorIcon::Text);
}

#[test]
fn modal_cover_drops_a_background_role_and_its_own_field_keeps_the_ibeam() {
    let context = Context::default();
    let mut rect = Rect::NOTHING;
    context.run_ui(RawInput::default(), |ui| rect = edit(ui, true, true));
    let world = Id::new("synthetic-world");
    let hidden = cursor(&context, pointer_at(rect.center()), |ui| {
        ui.interact(ui.max_rect(), world, Sense::hover())
            .on_hover_cursor(CursorIcon::Hidden);
    });
    assert_eq!(hidden, CursorIcon::Hidden);
    let covered = cursor(&context, pointer_at(rect.center()), |ui| {
        ui.interact(ui.max_rect(), world, Sense::hover())
            .on_hover_cursor(CursorIcon::Hidden);
        Modal::new(Id::new("synthetic-dialog")).show(ui.ctx(), |ui| {
            ui.label("Confirm");
        });
    });
    assert_eq!(covered, CursorIcon::Default);
    let mut field = Rect::NOTHING;
    context.run_ui(pointer_at(rect.center()), |ui| {
        Modal::new(Id::new("synthetic-dialog")).show(ui.ctx(), |ui| {
            field = edit(ui, true, true);
        });
    });
    let inside = cursor(&context, pointer_at(field.center()), |ui| {
        Modal::new(Id::new("synthetic-dialog")).show(ui.ctx(), |ui| {
            edit(ui, true, true);
        });
    });
    assert_eq!(inside, CursorIcon::Text);
}
