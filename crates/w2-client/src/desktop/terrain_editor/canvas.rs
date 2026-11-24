use super::*;

impl DesktopShell {
    pub(super) fn terrain_canvas(&mut self, ui: &mut ui::Ui) {
        ui.heading("Edit terrain drawing");
        ui.label("White = solid terrain · black = empty space. Drag to draw. Keyboard: focus the drawing, move with arrows, press Enter or Space. Controller: adjust the labelled X/Y controls and activate Use brush at cursor.");
        ui.horizontal_wrapped(|ui| {
            for axis in 0..2 {
                let label = ui.label(if axis == 0 {
                    "Drawing cursor X"
                } else {
                    "Drawing cursor Y"
                });
                let bound = if axis == 0 {
                    WIDTH as i32 - 1
                } else {
                    HEIGHT as i32 - 1
                };
                terrain_scroll(
                    &ui.add(
                        ui::DragValue::new(&mut self.terrain_panel.cursor[axis]).range(0..=bound),
                    )
                    .labelled_by(label.id),
                );
            }
            if terrain_button(
                ui,
                "Use brush at cursor",
                self.terrain_panel.editor.document().is_some(),
            )
            .clicked()
            {
                let point = self.terrain_panel.cursor;
                self.paint_terrain_segment(point, point, true);
            }
        });
        self.terrain_drawing_surface(ui);
    }

    pub(super) fn refresh_terrain_drawing_texture(&mut self, ctx: &ui::Context) -> bool {
        let Some(document) = self.terrain_panel.editor.document() else {
            return false;
        };
        if ctx.input(|input| input.max_texture_side) < WIDTH {
            return false;
        }
        let revision = self.terrain_panel.editor.revision();
        if self.terrain_panel.mask_revision != Some(revision) {
            let mut rgba = Vec::with_capacity(WIDTH * HEIGHT * 4);
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let value = if document.bit(x, y) { 240 } else { 20 };
                    rgba.extend_from_slice(&[value, value, value, 255]);
                }
            }
            let image = ui::ColorImage::from_rgba_unmultiplied([WIDTH, HEIGHT], &rgba);
            match &mut self.terrain_panel.mask_texture {
                Some(texture) => texture.set(image, ui::TextureOptions::NEAREST),
                None => {
                    self.terrain_panel.mask_texture = Some(ctx.load_texture(
                        "terrain-editor-mask",
                        image,
                        ui::TextureOptions::NEAREST,
                    ))
                }
            }
            self.terrain_panel.mask_revision = Some(revision);
        }
        true
    }

    pub(super) fn terrain_drawing_surface(&mut self, ui: &mut ui::Ui) {
        if self.terrain_panel.editor.document().is_none() {
            ui.label("Load terrain, create an empty drawing or generate a complete landscape to begin painting.");
            return;
        }
        if ui.ctx().input(|input| input.max_texture_side) < WIDTH {
            ui.label("This display cannot show the full terrain drawing. The checked terrain is retained; Apply also checks the display limit.");
            return;
        }
        self.refresh_terrain_drawing_texture(ui.ctx());
        // Leave room for the scroll area's item spacing and pixel rounding on
        // both sides. The content's available width may exceed its viewport.
        let viewport = ui.clip_rect();
        let visible_height = (viewport.height() - 2.0 * ui.spacing().item_spacing.y).max(1.0);
        let height_limited_width = visible_height * WIDTH as f32 / HEIGHT as f32;
        let width = ui
            .available_width()
            .min(viewport.width())
            .min(height_limited_width)
            .clamp(1.0, WIDTH as f32);
        let size = ui::vec2(width, width * HEIGHT as f32 / WIDTH as f32);
        let (id, allocated) = ui.allocate_space(size);
        // A justified layout can enlarge allocate_exact_size's Response while
        // keeping its painted rect small. Interact with the exact drawing only.
        let rect = ui::Rect::from_min_size(allocated.min, size);
        let response = ui.interact(rect, id, ui::Sense::click_and_drag());
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            ui::WidgetInfo::labeled(
                ui::WidgetType::Image,
                enabled,
                "Terrain drawing. Arrow keys move; Enter or Space uses the selected brush.",
            )
        });
        if let Some(texture) = &self.terrain_panel.mask_texture {
            ui.painter().image(
                texture.id(),
                rect,
                ui::Rect::from_min_max(ui::pos2(0.0, 0.0), ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
        let cursor = self.terrain_panel.cursor;
        let center = ui::pos2(
            rect.left() + (cursor[0] as f32 + 0.5) * rect.width() / WIDTH as f32,
            rect.top() + (cursor[1] as f32 + 0.5) * rect.height() / HEIGHT as f32,
        );
        for (width, color) in [(3.0, ui::Color32::BLACK), (1.0, ui::Color32::WHITE)] {
            ui.painter().line_segment(
                [center - ui::vec2(6.0, 0.0), center + ui::vec2(6.0, 0.0)],
                ui::Stroke::new(width, color),
            );
            ui.painter().line_segment(
                [center - ui::vec2(0.0, 6.0), center + ui::vec2(0.0, 6.0)],
                ui::Stroke::new(width, color),
            );
        }
        if enabled && (response.drag_started() || response.clicked()) {
            response.request_focus();
            self.terrain_panel.previous_pointer = None;
        }
        if enabled
            && (response.dragged() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let point = canvas_point(rect, pointer);
            let previous = self.terrain_panel.previous_pointer.unwrap_or(point);
            self.paint_terrain_segment(previous, point, false);
            self.terrain_panel.previous_pointer = Some(point);
            self.terrain_panel.cursor = point;
        }
        if response.drag_stopped() || response.clicked() {
            self.terrain_panel.editor.end_stroke();
            self.terrain_panel.previous_pointer = None;
        }
        if enabled && response.has_focus() {
            // The drawing owns both arrow axes. Keep w2-ui's focus navigation
            //from consuming the next cursor key, including shifted steps.
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    ui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            terrain_scroll(&response);
            let (x, y, paint, undo, redo) = ui.input(|input| {
                let step = if input.modifiers.shift { 8 } else { 1 };
                let x = step
                    * (i32::from(input.key_pressed(ui::Key::ArrowRight))
                        - i32::from(input.key_pressed(ui::Key::ArrowLeft)));
                let y = step
                    * (i32::from(input.key_pressed(ui::Key::ArrowDown))
                        - i32::from(input.key_pressed(ui::Key::ArrowUp)));
                (
                    x,
                    y,
                    input.key_pressed(ui::Key::Enter) || input.key_pressed(ui::Key::Space),
                    input.modifiers.command
                        && input.key_pressed(ui::Key::Z)
                        && !input.modifiers.shift,
                    input.modifiers.command
                        && (input.key_pressed(ui::Key::Y)
                            || (input.key_pressed(ui::Key::Z) && input.modifiers.shift)),
                )
            });
            self.terrain_panel.cursor[0] =
                (self.terrain_panel.cursor[0] + x).clamp(0, WIDTH as i32 - 1);
            self.terrain_panel.cursor[1] =
                (self.terrain_panel.cursor[1] + y).clamp(0, HEIGHT as i32 - 1);
            if undo {
                self.terrain_panel.editor.undo();
                self.terrain_panel.sync_settings();
            }
            if redo {
                self.terrain_panel.editor.redo();
                self.terrain_panel.sync_settings();
            }
            if paint {
                let point = self.terrain_panel.cursor;
                self.paint_terrain_segment(point, point, true);
            }
        }
    }

    pub(super) fn paint_terrain_segment(&mut self, from: [i32; 2], to: [i32; 2], finish: bool) {
        let revision = self.terrain_panel.editor.revision();
        let result = self.terrain_panel.editor.stroke(
            from,
            to,
            self.terrain_panel.radius,
            self.terrain_panel.brush,
        );
        if finish {
            self.terrain_panel.editor.end_stroke();
        }
        match result {
            Ok(()) => {
                if let Some(document) = self.terrain_panel.editor.document() {
                    self.terrain_panel.settings.use_drawing = document.settings().use_drawing;
                }
                self.terrain_panel.sync_family_center();
                self.terrain_panel.message=if revision==self.terrain_panel.editor.revision() {"Brush left the drawing unchanged."}else{"Drawing edited. Undo/Redo changes the drawing; Apply prepares complete terrain first."}.to_owned();
            }
            Err(error) => self.terrain_panel.message = error,
        }
    }
}

pub(super) fn canvas_point(rect: ui::Rect, point: ui::Pos2) -> [i32; 2] {
    [
        (((point.x - rect.left()) / rect.width() * WIDTH as f32).floor() as i32)
            .clamp(0, WIDTH as i32 - 1),
        (((point.y - rect.top()) / rect.height() * HEIGHT as f32).floor() as i32)
            .clamp(0, HEIGHT as i32 - 1),
    ]
}
