use super::*;

#[test]
fn palette_changes_and_sampler_repairs_keep_the_immutable_plane() {
    let ctx = Context::default();
    let pixels = IndexedPixels::from_u8([64, 64], &[1; 4096]).unwrap();
    let palette = vec![Color32::TRANSPARENT, Color32::WHITE];
    let image = IndexedImage::new(pixels.clone(), palette).unwrap();
    let mut texture = ctx.load_texture("synthetic palette", image, TextureOptions::NEAREST);
    ctx.tex_manager().write().take_delta();
    for value in 0..50 {
        let image = IndexedImage::new(
            pixels.clone(),
            vec![Color32::TRANSPARENT, Color32::from_rgb(value, 31, 63)],
        )
        .unwrap();
        texture.set(image, TextureOptions::NEAREST);
        let delta = ctx.tex_manager().write().take_delta();
        let patches = &delta.set[&texture.id()];
        assert_eq!(patches.len(), 1);
        let ImageData::Indexed(image) = &patches[0].image else {
            panic!("palette update expanded its pixel plane")
        };
        assert!(Arc::ptr_eq(image.pixels(), &pixels));
        assert_eq!(image.palette().len() * 4, 8);
        texture.set_partial(
            [0, 0],
            ColorImage::filled([1, 1], image.first_pixel()),
            TextureOptions::LINEAR,
        );
        let delta = ctx.tex_manager().write().take_delta();
        let ImageData::Indexed(image) = &delta.set[&texture.id()][0].image else {
            panic!("sampler update expanded its pixel plane")
        };
        assert!(Arc::ptr_eq(image.pixels(), &pixels));
    }
    let readback = ctx.texture(texture.id()).unwrap();
    assert_eq!(readback.pixels[4095], Color32::from_rgb(49, 31, 63));
}

fn template_ordered_commands(ui: &mut Ui) -> [Id; 3] {
    let painted_first = ui.button("Painted first, resource last").id;
    let unrelated = ui.button("Unrelated command").id;
    let painted_last = ui.button("Painted last, resource first").id;
    ui.ctx().order_focus_group(&[painted_last, painted_first]);
    [painted_last, unrelated, painted_first]
}

fn tab_input(backwards: bool) -> RawInput {
    let modifiers = if backwards {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    RawInput {
        events: vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

#[test]
fn actual_tab_and_shift_tab_follow_resource_order_without_moving_unrelated_stops() {
    let context = Context::default();
    let mut ordered = [Id::NULL; 3];
    context.run_ui(RawInput::default(), |ui| {
        ordered = template_ordered_commands(ui);
        assert_eq!(ui.ctx().declared_focus_ids(), ordered);
        ui.ctx()
            .memory_mut(|memory| memory.request_focus(ordered[0]));
    });
    for (backwards, expected) in [
        (false, ordered[1]),
        (false, ordered[2]),
        (true, ordered[1]),
        (true, ordered[0]),
    ] {
        context.run_ui(tab_input(backwards), |ui| {
            assert_eq!(template_ordered_commands(ui), ordered);
        });
        assert_eq!(context.memory(|memory| memory.focused()), Some(expected));
    }
    context.run_ui(tab_input(true), |ui| {
        template_ordered_commands(ui);
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(ordered[2]));
}

#[test]
fn discarded_pass_rebuilds_the_resource_focus_group_without_stale_or_disabled_ids() {
    let context = Context::default();
    context.options_mut(|options| options.max_passes = NonZeroUsize::new(2).unwrap());
    let mut passes = 0;
    let mut obsolete = Id::NULL;
    let mut disabled = Id::NULL;
    let mut ordered = [Id::NULL; 3];
    context.run_ui(RawInput::default(), |ui| {
        passes += 1;
        if passes == 1 {
            obsolete = ui.button("Discarded command").id;
            ui.ctx()
                .request_discard("Rebuild resource control declarations");
        }
        disabled = ui
            .add_enabled(false, Button::new("Disabled resource control"))
            .id;
        ordered = template_ordered_commands(ui);
        ui.ctx()
            .order_focus_group(&[Id::new("Never declared"), disabled, ordered[0], ordered[2]]);
        ui.ctx()
            .memory_mut(|memory| memory.request_focus(ordered[0]));
    });
    assert_eq!(passes, 2);
    assert_eq!(context.declared_focus_ids(), ordered);
    assert!(!context.declared_focus_ids().contains(&obsolete));
    assert!(!context.declared_focus_ids().contains(&disabled));
    context.run_ui(tab_input(false), |ui| {
        ui.add_enabled(false, Button::new("Disabled resource control"));
        template_ordered_commands(ui);
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(ordered[1]));
}

#[test]
fn resource_focus_order_respects_modal_capture_and_restores_the_parent_group_on_teardown() {
    let context = Context::default();
    let mut parent = [Id::NULL; 3];
    let mut modal = [Id::NULL; 2];
    context.run_ui(RawInput::default(), |ui| {
        parent = template_ordered_commands(ui);
        ui.ctx()
            .memory_mut(|memory| memory.request_focus(parent[0]));
    });
    context.run_ui(RawInput::default(), |ui| {
        template_ordered_commands(ui);
        Modal::new(Id::new("Template-ordered modal")).show(ui.ctx(), |ui| {
            let okay = ui.button("Modal default").id;
            let cancel = ui.button("Modal cancel").id;
            modal = [cancel, okay];
            ui.ctx().order_focus_group(&modal);
            ui.ctx().memory_mut(|memory| memory.request_focus(cancel));
        });
    });
    assert_eq!(context.memory(|memory| memory.focusable.clone()), modal);
    context.run_ui(tab_input(false), |ui| {
        template_ordered_commands(ui);
        Modal::new(Id::new("Template-ordered modal")).show(ui.ctx(), |ui| {
            let okay = ui.button("Modal default").id;
            let cancel = ui.button("Modal cancel").id;
            ui.ctx().order_focus_group(&[cancel, okay]);
        });
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(modal[1]));
    assert_eq!(context.memory(|memory| memory.focusable.clone()), modal);
    context.run_ui(RawInput::default(), |ui| {
        template_ordered_commands(ui);
    });
    assert!(context.memory(|memory| memory.top_modal_layer()).is_none());
    assert_eq!(context.declared_focus_ids(), parent);
    assert_eq!(context.memory(|memory| memory.focusable.clone()), parent);
    assert_eq!(context.memory(|memory| memory.focused()), Some(parent[0]));
    context.run_ui(tab_input(false), |ui| {
        template_ordered_commands(ui);
    });
    assert_eq!(context.memory(|memory| memory.focused()), Some(parent[1]));
}
