//! Camera framing, display zoom adoption, manual pan/zoom and edge scrolling.
use super::*;

impl MatchPresentation {
    pub(in crate::hotseat_match::runtime) fn center_on_active_worm(
        &mut self,
        core: &MatchCore,
    ) -> Result<(), String> {
        let source = PixelSize::new(
            u32::from(self.terrain.width),
            u32::from(self.terrain.height),
        )
        .ok_or("The match image has no camera extent.")?;
        let camera = self.camera.get_or_insert_with(|| {
            ViewerCamera::new(
                source,
                Viewport::new(640.0, 480.0, 1.0).expect("fixed valid initial camera"),
                ScalingMode::Classic,
            )
        });
        camera.set_world_bounds(
            core.camera_world_bounds()
                .map(|word| f64::from(word) / 65536.0),
        );
        focus_active_worm(camera, core);
        let center = camera.source_center();
        self.follow.manual(w2_sim::ground_step::GroundPosition::new(
            (center.x * 65536.0).round() as i32,
            (center.y * 65536.0).round() as i32,
        ));
        Ok(())
    }

    pub(super) fn step_camera(
        &mut self,
        ui: &mut ui::Ui,
        core: &MatchCore,
        immersive: bool,
    ) -> Result<camera_ui::CameraCanvas, String> {
        let source = PixelSize::new(
            u32::from(self.terrain.width),
            u32::from(self.terrain.height),
        )
        .ok_or("The match image has no camera extent.")?;
        let initial = Viewport::new(
            f64::from(ui.available_width().max(1.0)),
            f64::from(ui.available_height().max(1.0)),
            f64::from(ui.ctx().pixels_per_point()),
        )
        .ok_or("The match viewport has invalid dimensions.")?;
        if !immersive {
            self.motion_controls(ui);
        }
        let camera = self.camera.get_or_insert_with(|| {
            let mut camera = ViewerCamera::new(source, initial, ScalingMode::Classic);
            camera.focus_source(960.0, 348.0, 1.0);
            camera
        });
        camera.set_world_bounds(
            core.camera_world_bounds()
                .map(|word| f64::from(word) / 65536.0),
        );
        //Only the normal desktop publishes this setting. Existing embedded
        //read-only exporters keep their explicit camera profiles.
        if let Some(choice) = crate::ui_display::Selection::current(ui.ctx()) {
            camera.set_continuous_world_zoom(true);
            // World framing is independent of the requested UI size. Physical
            // output chooses the original-sized reference; UI PPP only maps
            // the same world view into logical points for this pass.
            let reference = crate::ui_display::Selection::reference_world_scale(ui.ctx());
            if self.display_world_zoom != Some(choice.world_zoom()) {
                let center = camera.source_center();
                camera.set_pixel_scale(reference * choice.world_zoom().factor());
                camera.center_on(center.x, center.y);
            } else if self.display_reference_scale > 0.0
                && self.display_reference_scale != reference
            {
                let center = camera.source_center();
                camera.set_pixel_scale(
                    camera.physical_scale() * reference / self.display_reference_scale,
                );
                camera.center_on(center.x, center.y);
            }
            self.display_world_zoom = Some(choice.world_zoom());
            self.display_reference_scale = reference;
        }
        if self.follow.enabled && !self.reduced_motion {
            let fraction = if self.smooth_motion {
                self.motion_fraction
            } else {
                1.0
            };
            let center = self.follow.sample(fraction);
            camera.center_on(center.x, center.y);
        }
        let controls_before = (
            camera.source_center(),
            camera.physical_scale(),
            camera.mode(),
        );
        if !immersive {
            camera_ui::controls(ui, camera, "Fit match", ["Classic", "Adaptive"]);
        }
        let mut manual = controls_before
            != (
                camera.source_center(),
                camera.physical_scale(),
                camera.mode(),
            );
        if !immersive {
            self.environment_scene
                .controls(ui, core.configuration.scene_detail);
            let focus = ui.button("Focus active worm");
            if focus.gained_focus() {
                focus.scroll_to_me(Some(ui::Align::Center));
            }
            if focus.clicked() {
                focus_active_worm(camera, core);
                manual = true;
            }
        }
        let scale_before_canvas = camera.physical_scale();
        //Observe the existing canvas owner's eligible wheel input before it
        //consumes that delta. Fit/DPI resize can change scale without a gesture.
        let zoom_was_eligible = ui.input(|input| {
            input.modifiers.alt
                && !input.modifiers.ctrl
                && !input.modifiers.shift
                && !input.modifiers.command
                && input.smooth_scroll_delta.y != 0.0
        });
        let edge_pan = crate::world_pointer::edge_pan(ui.ctx());
        let classic_mouse = crate::world_pointer::mouse_camera(ui.ctx());
        let drag_pan = !edge_pan && !classic_mouse;
        //A map target cursor owns the mouse ahead of 428b30 (4125a4), as the
        //weapon panel does; the input routing already leaves that one out.
        let mouse_camera = classic_mouse && !self.targeting.accepts_map_pointer();
        let canvas = camera_ui::canvas_with_focus(
            ui,
            camera,
            ui.available_size().max(ui::vec2(1.0, 128.0)),
            "Match camera",
            Color32::from_rgb(18, 29, 46),
            !immersive,
            drag_pan,
        );
        let viewport = canvas.response.rect;
        manual |= edge_pan && edge_scroll(ui, camera, viewport);
        if mouse_camera {
            let motion = ui.input(|input| {
                input
                    .focused
                    .then_some([input.pointer.motion.x, input.pointer.motion.y])
            });
            if let Some(motion) = motion
                && let Some([x, y]) = self.mouse_camera.motion(motion, self.follow.quiet())
            {
                //428bf8..428c2e adds the move to the target: the view travels
                //with the mouse, unlike a drag, which carries the world along.
                let scale = camera.scale_points_per_pixel();
                camera.pan_by(-f64::from(x) * scale, -f64::from(y) * scale);
                ui.ctx().request_repaint();
                manual = true;
            }
        }
        //Response focus queries borrow Context again; never nest one inside
        //the input reader, which already holds the same Context lock.
        let canvas_has_focus = canvas.response.has_focus();
        manual |= (drag_pan && canvas.response.dragged())
            || (zoom_was_eligible
                && canvas.response.hovered()
                && camera.physical_scale() != scale_before_canvas)
            || ui.input(|input| {
                canvas_has_focus
                    && input.focused
                    && input.modifiers == ui::Modifiers::NONE
                    && [
                        ui::Key::ArrowLeft,
                        ui::Key::ArrowRight,
                        ui::Key::ArrowUp,
                        ui::Key::ArrowDown,
                    ]
                    .into_iter()
                    .any(|key| input.key_pressed(key))
            });
        if manual {
            let center = camera.source_center();
            self.follow.manual(w2_sim::ground_step::GroundPosition::new(
                (center.x * 65536.0).round() as i32,
                (center.y * 65536.0).round() as i32,
            ));
        }
        let points_per_world = camera.scale_points_per_pixel();
        self.follow.surface([
            (f64::from(viewport.width()) / points_per_world).round() as i32,
            (f64::from(viewport.height()) / points_per_world).round() as i32,
        ]);
        Ok(canvas)
    }
}

/// The authoritative body uses16.16 positions; ViewerCamera uses source pixels.
/// Presentation conversion never modifies the body or any canonical field.
fn focus_active_worm(camera: &mut ViewerCamera, core: &MatchCore) {
    if let Some(actor) = core
        .turn
        .active
        .map(super::super::super::controls::physical_slot)
        .and_then(|slot| core.movement().actors()[slot].as_ref())
    {
        let point = actor.words().body.contact.landing.position;
        camera.focus_source(
            f64::from(point.x) / 65536.0,
            f64::from(point.y.wrapping_sub(32 << 16)) / 65536.0,
            4.0,
        );
    }
}

/// Move the camera while the pointer rests near an edge of the battlefield,
/// faster the closer it is. Returns whether the camera moved.
fn edge_scroll(ui: &ui::Ui, camera: &mut ViewerCamera, viewport: ui::Rect) -> bool {
    /// Points per second at the very edge.
    const SPEED: f32 = 900.0;
    let Some((pointer, dt)) = ui.input(|input| {
        let pointer = input.pointer.hover_pos().filter(|_| input.focused)?;
        Some((pointer, input.predicted_dt.clamp(0.0, 0.1)))
    }) else {
        return false;
    };
    if !viewport.contains(pointer) {
        return false;
    }
    let margin = (viewport.width().min(viewport.height()) * 0.05).clamp(12.0, 40.0);
    let push = |low: f32, high: f32, at: f32| {
        if at < low + margin {
            (low + margin - at) / margin
        } else if at > high - margin {
            (high - margin - at) / margin
        } else {
            0.0
        }
    };
    let x = push(viewport.left(), viewport.right(), pointer.x).clamp(-1.0, 1.0);
    let y = push(viewport.top(), viewport.bottom(), pointer.y).clamp(-1.0, 1.0);
    if x == 0.0 && y == 0.0 {
        return false;
    }
    camera.pan_by(f64::from(x * SPEED * dt), f64::from(y * SPEED * dt));
    ui.ctx().request_repaint();
    true
}
