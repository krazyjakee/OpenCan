use super::*;

impl DesktopShell {
    pub(super) fn update_scene_texture(&mut self, ctx: &ui::Context, reset_camera: bool) {
        let Some(scene) = &self.scene else {
            return;
        };
        let image = scene.terrain_image();
        let size = [usize::from(image.width), usize::from(image.height)];
        let options = self
            .scene_camera
            .as_ref()
            .map(crate::viewer::presentation::texture_options)
            .unwrap_or_else(|| texture_options(self.scene_scaling_mode));
        let retained = !reset_camera
            && self.scene_texture.is_some()
            && self
                .scene_pixels
                .as_ref()
                .is_some_and(|pixels| pixels.size == size);
        if !retained {
            let pixels = Arc::new(ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba));
            if let Some(texture) = &mut self.scene_texture {
                texture.set(Arc::clone(&pixels), options);
            } else {
                self.scene_texture =
                    Some(ctx.load_texture("scene-preview", Arc::clone(&pixels), options));
            }
            self.scene_pixels = Some(pixels);
        }
        let same_resource = scene
            .resource_identity()
            .is_some_and(|identity| self.scene_atlas_identity.as_ref() == Some(identity));
        if self.scene_atlas_texture.is_none()
            || self.scene_atlas_pixels.is_none()
            || (reset_camera && !same_resource)
            || scene.resource_identity() != self.scene_atlas_identity.as_ref()
        {
            let atlas = scene.atlas().image();
            let atlas_pixels = Arc::new(ui::ColorImage::from_rgba_unmultiplied(
                [usize::from(atlas.width), usize::from(atlas.height)],
                &atlas.rgba,
            ));
            if let Some(texture) = &mut self.scene_atlas_texture {
                texture.set(Arc::clone(&atlas_pixels), options);
            } else {
                self.scene_atlas_texture =
                    Some(ctx.load_texture("scene-atlas", Arc::clone(&atlas_pixels), options));
            }
            self.scene_atlas_pixels = Some(atlas_pixels);
            self.scene_atlas_identity = scene.resource_identity().cloned();
        }
        if reset_camera || self.scene_camera.is_none() {
            self.scene_camera = Some(ViewerCamera::new(
                PixelSize::new(u32::from(image.width), u32::from(image.height))
                    .expect("validated scene dimensions"),
                Viewport::new(640.0, 320.0, f64::from(ctx.pixels_per_point()))
                    .expect("valid viewport"),
                self.scene_scaling_mode,
            ));
        }
    }

    pub(super) fn update_scene_anchor(&mut self, ctx: &ui::Context) {
        let Some(scene) = self.scene.as_mut() else {
            return;
        };
        if let Err(error) = scene.set_anchor(self.scene_anchor) {
            self.scene_anchor = scene.anchor();
            self.data_message = error.to_string();
            return;
        }
        self.update_scene_texture(ctx, false);
    }

    pub(super) fn texture_options(&self) -> ui::TextureOptions {
        self.camera
            .as_ref()
            .map(crate::viewer::presentation::texture_options)
            .unwrap_or_else(|| texture_options(self.scaling_mode))
    }

    pub(super) fn scene_preview(&mut self, ui: &mut ui::Ui) -> ScenePreviewFocus {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Terrain & worms");
            ui.weak("Movement preview");
            if ui.button("Scene sources").clicked() {
                self.scene_sources_open = !self.scene_sources_open;
            }
        });
        let walking = self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.walking_available())
            && !self.worker.busy();
        let falling = self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.airborne_active())
            && !self.worker.busy();
        let (left_button, right_button, fall_button, reset_button) = ui
            .horizontal(|ui| {
                let buttons = (
                    ui.add_enabled(walking, ui::Button::new("Step left")),
                    ui.add_enabled(walking, ui::Button::new("Step right")),
                    ui.add_enabled(falling, ui::Button::new("Step falling")),
                    ui.add_enabled(
                        self.scene
                            .as_ref()
                            .is_some_and(|scene| scene.airborne_preview().is_some())
                            && !self.worker.busy(),
                        ui::Button::new("Reset movement"),
                    ),
                );
                if ui
                    .add_enabled(self.scene.is_some(), ui::Button::new("Focus worm"))
                    .clicked()
                    && let Some(camera) = &mut self.scene_camera
                {
                    focus_scene_anchor(camera, self.scene_anchor);
                }
                buttons
            })
            .inner;
        if fall_button.clicked() {
            self.step_scene_airborne(ui.ctx());
        }
        if reset_button.clicked() {
            self.place_scene_anchor(ui.ctx(), self.scene_anchor);
        }
        let walk_left = left_button.clicked();
        let walk_right = right_button.clicked();
        ui.small(format!(
            "{} · Ctrl-click: place worm · Drag or arrow keys: pan",
            self.walk_keys.applied.hint()
        ));
        if walk_left || walk_right {
            let input = w2_sim::walk::WalkInput {
                left: walk_left,
                right: walk_right,
                sprite_id: 0x25,
            };
            self.step_scene_walk(ui.ctx(), input);
        }
        if let Some(preview) = self
            .scene
            .as_ref()
            .and_then(|scene| scene.airborne_preview())
        {
            ui.small(
                if preview.status() == crate::airborne_preview::AirborneStatus::Active {
                    "Manual falling preview: each click advances one update."
                } else {
                    "Falling preview stopped. Reset movement to continue."
                },
            );
        }
        ui.add(ui::Label::new(&self.data_message).truncate())
            .on_hover_text(&self.data_message);
        if self.worker.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Cancel loading").clicked() {
                    self.worker.cancel();
                }
            });
        }
        let mut image_id = None;
        let mut placement = None;
        if let (Some(camera), Some(texture), Some(pixels)) = (
            &mut self.scene_camera,
            &mut self.scene_texture,
            &self.scene_pixels,
        ) {
            let canvas = draw_scene_view(
                ui,
                &mut self.scene_scaling_mode,
                camera,
                texture,
                pixels,
                self.walk_keys.applied,
                self.scene_atlas_texture
                    .as_mut()
                    .zip(self.scene_atlas_pixels.as_ref())
                    .zip(self.scene.as_ref())
                    .map(|((texture, pixels), scene)| SceneSpriteLayer {
                        texture,
                        pixels,
                        batch: scene.sprite_batch(),
                    }),
            );
            image_id = Some(canvas.response.id);
            placement = canvas.placement;
            if let Some(scene) = &self.scene {
                draw_worm_marker(
                    ui,
                    &canvas,
                    camera.source_size(),
                    scene.visible_sprite_region(),
                );
            }
        }
        let placed = !self.worker.busy()
            && placement.is_some_and(|anchor| self.place_scene_anchor(ui.ctx(), anchor));
        if self.scene.is_none() && !self.worker.busy() {
            ui.label("Load your terrain and worm sprites through Scene sources.");
        }
        let editors = if self.scene_sources_open {
            let mut open = true;
            let window = ui::Window::new("Scene sources")
                .id(ui::Id::new("scene-source-window"))
                .open(&mut open)
                .default_width(480.0)
                .max_width(ui.available_width().max(220.0))
                .resizable(true)
                .vscroll(true)
                .show(ui.ctx(), |ui| self.scene_sources(ui));
            self.scene_sources_open &= open;
            window.and_then(|window| window.inner)
        } else {
            None
        };
        let focus = ScenePreviewFocus {
            walking: [Some(left_button.id), Some(right_button.id), image_id],
            editors,
        };
        // Source widgets must get their chance to claim focus before keys are routed.
        let editing = ui.ctx().memory(|memory| {
            memory.focused().is_some_and(|id| {
                focus
                    .editors
                    .as_ref()
                    .is_some_and(|editors| editors.contains(&id))
            })
        });
        if !placed
            && !walk_left
            && !walk_right
            && let Some(input) = manual_walk_key_input(
                ui.ctx(),
                walking && !editing,
                &focus.walking,
                self.walk_keys.applied,
            )
        {
            self.step_scene_walk(ui.ctx(), input);
            ui.ctx().request_repaint();
        }
        focus
    }

    pub(super) fn scene_sources(&mut self, ui: &mut ui::Ui) -> [ui::Id; 5] {
        if let Some(root) = &self.selected_root {
            ui.label(format!("Data folder: {}", root.display()));
        } else {
            ui.label("Choose a game-data folder in Settings first.");
        }
        ui.label("Terrain filename");
        let terrain = ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.scene_landscape_path).char_limit(MAX_PATH_CHARS),
        );
        ui.label("Worm archive filename");
        let archive = ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.scene_sprite_archive_path)
                .char_limit(MAX_PATH_CHARS),
        );
        ui.label("Worm archive entry");
        let entry = ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.scene_sprite_entry).char_limit(255),
        );
        let mut anchor_changed = false;
        let anchors = ui
            .horizontal(|ui| {
                ui.label("Preview anchor");
                let x = ui.add_enabled(
                    !self.worker.busy(),
                    ui::DragValue::new(&mut self.scene_anchor.x)
                        .prefix("X: ")
                        .range(i16::MIN..=i16::MAX),
                );
                let y = ui.add_enabled(
                    !self.worker.busy(),
                    ui::DragValue::new(&mut self.scene_anchor.y)
                        .prefix("Y: ")
                        .range(i16::MIN..=i16::MAX),
                );
                anchor_changed = x.changed() || y.changed();
                [x.id, y.id]
            })
            .inner;
        if anchor_changed {
            self.update_scene_anchor(ui.ctx());
        }
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Load terrain and worm"),
            )
            .clicked()
        {
            self.load_scene();
        }
        if !self.scene_summary.is_empty() {
            ui.small(&self.scene_summary);
        }
        [terrain.id, archive.id, entry.id, anchors[0], anchors[1]]
    }

    pub(super) fn step_scene_walk(&mut self, ctx: &ui::Context, input: w2_sim::walk::WalkInput) {
        if let Some(scene) = self.scene.as_mut() {
            self.data_message = match scene.step_walk(input) {
                Ok(_) if scene.airborne_preview().is_some() => {
                    "Manual airborne preview entered. Press Step falling to update once.".to_owned()
                }
                Ok(_) => "Walking preview advanced.".to_owned(),
                Err(error) => error.to_string(),
            };
            self.scene_anchor = scene.anchor();
            self.update_scene_texture(ctx, false);
        }
    }

    pub(super) fn step_scene_airborne(&mut self, ctx: &ui::Context) {
        if let Some(scene) = self.scene.as_mut() {
            self.data_message = match scene.step_airborne() {
                Ok(()) if scene.airborne_active() => {
                    "Manual airborne preview advanced once.".to_owned()
                }
                Ok(()) => "Manual airborne preview landed; reset movement to continue.".to_owned(),
                Err(error) => error.to_string(),
            };
            self.scene_anchor = scene.anchor();
            self.update_scene_texture(ctx, false);
        }
    }

    pub(super) fn place_scene_anchor(&mut self, ctx: &ui::Context, anchor: SceneAnchor) -> bool {
        let Some(scene) = self.scene.as_mut() else {
            return false;
        };
        match scene.set_anchor(anchor) {
            Ok(()) => {
                self.scene_anchor = scene.anchor();
                self.data_message = format!(
                    "Preview anchor moved. Press {} or {} to step.",
                    self.walk_keys.applied.left.name(),
                    self.walk_keys.applied.right.name()
                );
                self.update_scene_texture(ctx, false);
                ctx.request_repaint();
                true
            }
            Err(error) => {
                self.data_message = error.to_string();
                false
            }
        }
    }

    pub(super) fn resource_viewer(&mut self, ui: &mut ui::Ui) {
        ui.heading("Resource viewer");
        ui.label("Browse IMG, LND and SPR resources, or select an entry from a DIR archive in your game-data folder.");
        ui.label("SPR previews show the first frame using the palette stored in the resource. Clear SPR pixels reveal the background.");
        ui.label("Monochrome previews show stored rows and bits in diagnostic black and white.");
        if let Some(root) = &self.selected_root {
            ui.label(format!("Data folder: {}", root.display()));
        } else {
            ui.label("Choose a game-data folder in Settings first.");
        }
        ui.label("Relative filename");
        if ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.preview_file).char_limit(MAX_PATH_CHARS),
            )
            .changed()
        {
            self.archive_entry.clear();
            self.archive_entries.clear();
            self.archive_entry_count = 0;
            self.landscape_slot = 0;
            self.landscape_slots = 0;
        }
        ui.label("Archive entry (leave blank to list a DIR archive)");
        ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.archive_entry).char_limit(255),
        );
        if !self.archive_entries.is_empty() {
            ui::ComboBox::from_label("Available archive entries")
                .selected_text(if self.archive_entry.is_empty() {
                    "Select entry"
                } else {
                    &self.archive_entry
                })
                .show_ui(ui, |ui| {
                    for entry in &self.archive_entries {
                        ui.selectable_value(&mut self.archive_entry, entry.clone(), entry);
                    }
                });
            ui.label(format!(
                "Showing {} of {} entries. You can type another exact entry name.",
                self.archive_entries.len(),
                self.archive_entry_count
            ));
        }
        ui.horizontal(|ui| {
            ui.label("LND image slot (stored order)");
            ui.add_enabled(
                !self.worker.busy(),
                ui::DragValue::new(&mut self.landscape_slot).range(0..=3),
            );
            if self.landscape_slots > 0 {
                ui.label(format!("{} slots", self.landscape_slots));
            }
        });
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Load resource"),
            )
            .clicked()
        {
            self.load_preview();
        }
        ui.label(&self.data_message);
        if self.worker.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Cancel loading").clicked() {
                    self.worker.cancel();
                }
            });
        }
        if self.preview_summary.is_empty() {
            return;
        }
        ui.separator();
        ui.label(&self.preview_summary);
        if self.preview_texture.is_none() {
            return;
        }
        if let (Some(camera), Some(texture), Some(pixels)) = (
            &mut self.camera,
            &mut self.preview_texture,
            &self.preview_pixels,
        ) {
            draw_image_preview(
                ui,
                &mut self.scaling_mode,
                camera,
                texture,
                pixels,
                "Resource image preview; arrow keys pan",
            );
        }
    }
}

pub(super) fn texture_options(mode: ScalingMode) -> ui::TextureOptions {
    match mode {
        ScalingMode::Classic => ui::TextureOptions::NEAREST,
        ScalingMode::Adaptive => ui::TextureOptions::LINEAR,
    }
}

pub(super) fn focus_scene_anchor(camera: &mut ViewerCamera, anchor: SceneAnchor) {
    camera.focus_source(f64::from(anchor.x), f64::from(anchor.y), 4.0);
}

/// Only explicit unmodified presses on an established walking focus advance a preview.
pub(super) fn manual_walk_key_input(
    ctx: &ui::Context,
    enabled: bool,
    controls: &[Option<ui::Id>],
    keys: WalkKeys,
) -> Option<w2_sim::walk::WalkInput> {
    let focused = ctx.memory(|memory| {
        memory
            .focused()
            .filter(|id| memory.had_focus_last_frame(*id))
    });
    if !enabled || focused.is_none() || !controls.contains(&focused) {
        return None;
    }
    ctx.input(|input| {
        if !input.focused {
            return None;
        }
        let mut left = false;
        let mut right = false;
        for event in &input.events {
            if let ui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
                && *modifiers == ui::Modifiers::NONE
            {
                left |= *key == keys.left;
                right |= *key == keys.right;
            }
        }
        (left != right).then_some(w2_sim::walk::WalkInput {
            left,
            right,
            sprite_id: 0x25,
        })
    })
}

pub(super) fn draw_image_preview(
    ui: &mut ui::Ui,
    mode: &mut ScalingMode,
    camera: &mut ViewerCamera,
    texture: &mut ui::TextureHandle,
    pixels: &Arc<ui::ColorImage>,
    accessible_label: &str,
) -> ui::Response {
    camera.set_mode(*mode);
    crate::viewer::presentation::controls(
        ui,
        camera,
        "Fit image",
        ["Classic (nearest)", "Adaptive (sharp)"],
    );
    *mode = camera.mode();
    ui.horizontal_wrapped(|ui| {
        ui.label("Pan");
        for (label, dx, dy) in [
            ("Left", 32.0, 0.0),
            ("Right", -32.0, 0.0),
            ("Up", 0.0, 32.0),
            ("Down", 0.0, -32.0),
        ] {
            if ui.button(label).clicked() {
                camera.pan_by(dx, dy);
            }
        }
    });
    ui.add(ui::Label::new("Drag or focus the image and use arrows to pan. Alt+wheel zooms. Pixel magnification is independent of text size; Fit restores the whole image.").wrap());
    let size = ui::vec2(
        ui.available_width().max(1.0),
        // The retained Library root scrolls. Resource details can exceed the
        // window at large text scale; keep a useful image target to scroll to.
        ui.available_height().max(128.0),
    );
    let canvas = draw_image_canvas(
        ui,
        *mode,
        camera,
        texture,
        size,
        ui::Color32::from_gray(40),
        accessible_label,
    );
    crate::viewer::presentation::update_sampling(ui.ctx(), texture, pixels.pixels[0], camera);
    canvas.response
}

pub(super) fn worm_marker_rect(
    canvas: &SceneCanvas,
    source: PixelSize,
    region: crate::match_scene::SceneRegion,
) -> Option<ui::Rect> {
    let scale = canvas.image_rect.width() / source.width() as f32;
    let min = canvas.image_rect.min + ui::vec2(region.left as f32, region.top as f32) * scale;
    let rect = ui::Rect::from_min_size(
        min,
        ui::vec2(region.width as f32, region.height as f32) * scale,
    );
    rect.intersects(canvas.response.rect).then_some(rect)
}

pub(super) fn draw_worm_marker(
    ui: &ui::Ui,
    canvas: &SceneCanvas,
    source: PixelSize,
    region: Option<crate::match_scene::SceneRegion>,
) {
    let Some(rect) = region.and_then(|region| worm_marker_rect(canvas, source, region)) else {
        return;
    };
    let visible = canvas.response.rect.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(visible);
    let color = ui::Color32::from_rgb(135, 210, 255);
    painter.rect_stroke(
        rect.expand(3.0),
        3.0,
        ui::Stroke::new(1.0, color),
        ui::StrokeKind::Outside,
    );
    let label = painter.layout_no_wrap("Worm 1".to_owned(), ui::FontId::proportional(14.0), color);
    let label_size = label.size() + ui::vec2(12.0, 6.0);
    let label_min = ui::pos2(
        (rect.center().x - label_size.x * 0.5).clamp(
            visible.left() + 4.0,
            (visible.right() - label_size.x - 4.0).max(visible.left() + 4.0),
        ),
        (rect.top() - label_size.y - 9.0).max(visible.top() + 4.0),
    );
    painter.rect_filled(
        ui::Rect::from_min_size(label_min, label_size),
        4.0,
        ui::Color32::from_rgb(18, 29, 46),
    );
    painter.galley(label_min + ui::vec2(6.0, 3.0), label, color);
}

pub(super) fn draw_scene_view(
    ui: &mut ui::Ui,
    mode: &mut ScalingMode,
    camera: &mut ViewerCamera,
    texture: &mut ui::TextureHandle,
    pixels: &Arc<ui::ColorImage>,
    keys: WalkKeys,
    sprites: Option<SceneSpriteLayer<'_>>,
) -> SceneCanvas {
    camera.set_mode(*mode);
    crate::viewer::presentation::controls(ui, camera, "Fit scene", ["Classic", "Smooth"]);
    *mode = camera.mode();
    let size = ui::vec2(
        ui.available_width().max(1.0),
        ui.available_height().max(1.0),
    );
    let canvas = draw_image_canvas(
        ui,
        *mode,
        camera,
        texture,
        size,
        ui::Color32::from_rgb(18, 29, 46),
        &keys.scene_label(),
    );
    crate::viewer::presentation::update_sampling(ui.ctx(), texture, pixels.pixels[0], camera);
    if let Some(sprites) = sprites {
        crate::viewer::presentation::update_sampling(
            ui.ctx(),
            sprites.texture,
            sprites.pixels.pixels[0],
            camera,
        );
        let painter = ui
            .painter()
            .with_clip_rect(canvas.response.rect.intersect(ui.clip_rect()));
        painter.add(sprites.batch.mesh(sprites.texture.id(), canvas.image_rect));
    }
    canvas
}

pub(super) fn draw_image_canvas(
    ui: &mut ui::Ui,
    mode: ScalingMode,
    camera: &mut ViewerCamera,
    texture: &ui::TextureHandle,
    size: ui::Vec2,
    background: ui::Color32,
    accessible_label: &str,
) -> SceneCanvas {
    camera.set_mode(mode);
    let canvas =
        crate::viewer::presentation::canvas(ui, camera, size, accessible_label, background);
    let placement = scene_click_anchor(
        ui,
        &canvas.response,
        camera.source_size(),
        canvas.image_rect,
    );
    let painter = ui
        .painter()
        .with_clip_rect(canvas.response.rect.intersect(ui.clip_rect()));
    painter.image(
        texture.id(),
        canvas.image_rect,
        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
        ui::Color32::WHITE,
    );
    SceneCanvas {
        response: canvas.response,
        placement,
        image_rect: canvas.image_rect,
    }
}

pub(super) fn scene_click_anchor(
    ui: &ui::Ui,
    response: &ui::Response,
    source: PixelSize,
    image_rect: ui::Rect,
) -> Option<SceneAnchor> {
    if !response.clicked_by(ui::PointerButton::Primary) || !ui.input(|input| input.focused) {
        return None;
    }
    let pointer = ui.input(|input| {
        input.events.iter().rev().find_map(|event| {
            if let ui::Event::PointerButton {
                pos,
                button: ui::PointerButton::Primary,
                pressed: false,
                modifiers,
            } = event
                && modifiers.ctrl
                && !modifiers.alt
                && !modifiers.shift
                && !modifiers.mac_cmd
                && response.rect.contains(*pos)
                && ui.clip_rect().contains(*pos)
            {
                Some(*pos)
            } else {
                None
            }
        })
    })?;
    let visible = response.rect.intersect(ui.clip_rect());
    let rect = |rect: ui::Rect| crate::viewer::ViewRect {
        left: f64::from(rect.left()),
        top: f64::from(rect.top()),
        width: f64::from(rect.width()),
        height: f64::from(rect.height()),
    };
    crate::scene_placement::pick_anchor(
        source,
        rect(image_rect),
        rect(visible),
        crate::viewer::ViewPoint {
            x: f64::from(pointer.x),
            y: f64::from(pointer.y),
        },
    )
}
