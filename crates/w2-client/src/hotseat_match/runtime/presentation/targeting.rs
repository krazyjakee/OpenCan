//! Human target proposals using the same camera as the actual match image.
//! Only the normal runtime can admit a proposal; this UI never changes Core.
use super::*;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::{ShotPhase, TurnPhase};

#[derive(Default)]
pub(super) struct TargetUi {
    owner: Option<(u8, u8)>,
    x: u16,
    y: u16,
    choose_on_map: bool,
    classic: bool,
    feedback: String,
    accepting: bool,
    weapon: Option<w2_formats::game_weapon_dispatch::GameWeaponId>,
    map_armed: bool,
    reselect_proposal: Option<w2_formats::game_weapon_dispatch::GameWeaponId>,
    map_error: Option<String>,
    direction_proposal: Option<i32>,
    girder_proposal: Option<i32>,
    last_event_frame: Option<(ui::Context, u64)>,
}
impl TargetUi {
    pub(super) fn arm_map(&mut self) {
        self.map_armed = true;
    }
    /// True while the target cursor is open for `weapon` on the current active
    /// worm (407c00/d8). A new turn owner or weapon selection opens the cursor
    /// even before the next UI frame runs `controls()`.
    pub(super) fn cursor_armed_for(
        &self,
        core: &MatchCore,
        weapon: w2_formats::game_weapon_dispatch::GameWeaponId,
    ) -> bool {
        if self.owner != core.turn.active || self.weapon != Some(weapon) {
            true
        } else {
            self.map_armed
        }
    }
    fn admit_target_proposal(
        &mut self,
        core: &MatchCore,
        position: GroundPosition,
        teleport: bool,
        girder: bool,
    ) -> Option<GroundPosition> {
        if teleport {
            match core.clicked_teleport_target(position) {
                Ok(Some(point)) => Some(point),
                Ok(None) => {
                    self.map_error = Some(
                        "There is no free Teleport position within 31 pixels above or below this point."
                            .into(),
                    );
                    None
                }
                Err(error) => {
                    self.map_error = Some(error);
                    None
                }
            }
        } else if girder {
            match core.clicked_girder_target(position) {
                Ok(Some(point)) => Some(point),
                Ok(None) => {
                    self.map_error =
                        Some("Girder cannot be placed here (blocked or out of range).".into());
                    None
                }
                Err(error) => {
                    self.map_error = Some(error);
                    None
                }
            }
        } else {
            Some(position)
        }
    }
    pub(super) fn take_reselect(
        &mut self,
    ) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        self.reselect_proposal.take()
    }
    pub(super) fn take_map_error(&mut self) -> Option<String> {
        self.map_error.take()
    }
    pub(super) fn feedback(&mut self, message: String) {
        self.feedback = message;
    }
    pub(super) fn take_direction(&mut self) -> Option<i32> {
        self.direction_proposal.take()
    }
    pub(super) fn take_girder(&mut self) -> Option<i32> {
        self.girder_proposal.take()
    }
    fn claim_event(&mut self, ctx: &ui::Context) -> bool {
        let frame = ctx.cumulative_frame_nr();
        if self
            .last_event_frame
            .as_ref()
            .is_some_and(|(previous, number)| previous == ctx && *number == frame)
        {
            return false;
        }
        self.last_event_frame = Some((ctx.clone(), frame));
        true
    }
    pub(super) fn controls(
        &mut self,
        ui: &mut ui::Ui,
        core: &MatchCore,
        input_enabled: bool,
    ) -> Option<GroundPosition> {
        self.accepting = false;
        self.classic = ui.ctx().data(|data| {
            data.get_temp::<bool>(ui::Id::new("classic129-controls"))
                .unwrap_or(false)
        });
        let active = core.turn.active;
        if self.owner != active {
            self.owner = active;
            self.map_armed = true;
            self.choose_on_map = false;
            self.feedback.clear();
            if let Some(point) = selected(core) {
                self.x = (point.x >> 16) as u16;
                self.y = (point.y >> 16) as u16;
            } else {
                self.x = core.resources.scene.terrain_image().width / 2;
                self.y = core.resources.scene.terrain_image().height / 2;
            }
        }
        let slot = active.map(crate::hotseat_match::controls::physical_slot)?;
        let Some(weapon) = core.controls.selected_profile(slot) else {
            self.choose_on_map = false;
            return None;
        };
        let physical = core.configuration.weapons[weapon].id;
        if self.weapon != Some(physical) {
            self.weapon = Some(physical);
            self.map_armed = true;
        }
        let strike = core.configuration.weapons[weapon].strike;
        let girder = core.configuration.weapons[weapon].id.value() == 27;
        if !targeted(core, weapon) {
            self.choose_on_map = false;
            return None;
        }
        let image = core.resources.scene.terrain_image();
        let available = input_enabled
            && !core.configuration.cpu_team(active?.0)
            && core.turn.phase == TurnPhase::Active
            && core.controls.shooting[slot].phase == ShotPhase::Aiming
            && (!girder || core.controls.terrain_tools[slot].can_change_weapon())
            && core.controls.ammunition[weapon][slot / 8] != 0
            && strike.is_none_or(|settings| {
                w2_sim::air_strikes::environment_allows(
                    core.resources.terrain.opaque_scalar(),
                    settings.descriptor_4c,
                )
            });
        self.accepting = available;
        if ui.ctx().data(|data| {
            data.get_temp::<bool>(ui::Id::new("immersive-match"))
                .unwrap_or(false)
        }) {
            self.classic = true;
            return None;
        }
        let mut proposal = None;
        ui.push_id("normal-homing-target", |ui| {
            let message = selected(core)
                .map(|point| format!("Target: {}, {} world pixels", point.x >> 16, point.y >> 16))
                .unwrap_or_else(|| "Choose a target before firing this weapon.".to_owned());
            let status = ui.add(ui::Label::new(message).wrap());
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
            ui.add_enabled_ui(available, |ui| {
                if girder {
                    let current = core.controls.girder_variant[slot];
                    let mut size = current / 9;
                    let mut orientation = current % 9;
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Girder size");
                        for (value, label) in [(0, "Small girder"), (1, "Large girder")] {
                            let response = ui.selectable_value(&mut size, value, label);
                            scroll(&response);
                            if response.clicked() && self.claim_event(ui.ctx()) {
                                self.girder_proposal = Some(size * 9 + orientation);
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Girder orientation");
                        for index in 0..9 {
                            let response = ui.selectable_value(
                                &mut orientation,
                                index,
                                format!("Orientation {}", index + 1),
                            );
                            scroll(&response);
                            if response.clicked() && self.claim_event(ui.ctx()) {
                                self.girder_proposal = Some(size * 9 + orientation);
                            }
                        }
                    });
                }
                if strike.is_some_and(|strike| strike.carrier.horizontal_percent != 0) {
                    let value = match core.controls.strike_direction[slot] {
                        -1 => -1,
                        _ => 1,
                    };
                    if let Some(direction) =
                        crate::hotseat_match::engine::air_strikes::presentation::direction_controls(
                            ui,
                            Some(value),
                            available,
                        )
                    {
                        self.direction_proposal = Some(direction);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Target X (world pixels)");
                    let response = ui
                        .add(ui::DragValue::new(&mut self.x).range(0..=image.width - 1))
                        .labelled_by(label.id);
                    scroll(&response);
                    let label = ui.label("Target Y (world pixels)");
                    let response = ui
                        .add(ui::DragValue::new(&mut self.y).range(0..=image.height - 1))
                        .labelled_by(label.id);
                    scroll(&response);
                    let apply = ui.button("Use world target");
                    scroll(&apply);
                    if apply.clicked() && self.claim_event(ui.ctx()) {
                        let teleport = physical.value() == 32;
                        let raw =
                            GroundPosition::new(i32::from(self.x) << 16, i32::from(self.y) << 16);
                        if let Some(admitted) =
                            self.admit_target_proposal(core, raw, teleport, girder)
                        {
                            self.x = (admitted.x >> 16) as u16;
                            self.y = (admitted.y >> 16).max(0) as u16;
                            self.choose_on_map = false;
                            self.map_armed = false;
                            proposal = Some(admitted);
                        }
                    }
                    if self.classic {
                        ui.label("Click the landscape to choose a target. Space fires.");
                    } else {
                        let mut choose = self.choose_on_map;
                        let pick = ui.checkbox(&mut choose, "Choose target on map");
                        scroll(&pick);
                        if pick.changed() && self.claim_event(ui.ctx()) {
                            self.choose_on_map = choose;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (label, dx, dy) in [
                        ("Target left", -16, 0),
                        ("Target right", 16, 0),
                        ("Target up", 0, -16),
                        ("Target down", 0, 16),
                    ] {
                        let response = ui.button(label);
                        scroll(&response);
                        if response.clicked() && self.claim_event(ui.ctx()) {
                            self.x = (i32::from(self.x) + dx).clamp(0, i32::from(image.width) - 1)
                                as u16;
                            self.y = (i32::from(self.y) + dy).clamp(0, i32::from(image.height) - 1)
                                as u16;
                        }
                    }
                });
            });
            if !self.feedback.is_empty() {
                ui.push_id("target-feedback", |ui| {
                    let error = ui.add(ui::Label::new(&self.feedback).wrap());
                    ui.ctx().accesskit_node_builder(error.id, |node| {
                        node.set_live(ui::accesskit::Live::Polite);
                        node.set_live_atomic();
                    });
                });
            }
        });
        proposal
    }
    /// True while a click on the world would propose this turn's target.
    pub(super) fn accepts_map_pointer(&self) -> bool {
        self.accepting && (self.choose_on_map || self.classic)
    }
    /// True while the live target cursor is open (407c00 sets d8 on a
    /// weapon selection) and a click on the world would place it. A click
    /// closes it (407b70 clears d8 before the 411) although the weapon may
    /// still accept a target until its shot leaves the aiming phase.
    pub(super) fn cursor_open(&self) -> bool {
        self.accepts_map_pointer() && self.map_armed
    }
    /// Observation for the priority-two world cursor. Painting never admits
    /// placement, consumes an input event or changes the retained Core target.
    pub(super) fn cursor_point(
        &self,
        response: &ui::Response,
        camera: &ViewerCamera,
        core: &MatchCore,
        view: Option<crate::hotseat_match::runtime::presentation::environment::SceneWorldView>,
    ) -> Option<GroundPosition> {
        if !self.cursor_open() {
            return None;
        }
        let slot = core
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)?;
        let actor = core.movement().actors()[slot].as_ref()?;
        let mut point = GroundPosition {
            x: actor.words().body.contact.landing.position.x,
            y: actor
                .words()
                .body
                .contact
                .landing
                .position
                .y
                .wrapping_sub(32 << 16),
        };
        if let Some(pointer) = response.ctx.input(|input| input.pointer.hover_pos())
            && response.hovered()
            && response.rect.contains(pointer)
        {
            point = if let Some(view) = view {
                let [x, y] = view.pointer(pointer)?;
                GroundPosition { x, y }
            } else {
                map_world_point(camera, response.rect, pointer)?
            };
        }
        if self.weapon.is_some_and(|weapon| weapon.value() == 27) {
            let variant = w2_sim::terrain_tools::GirderVariant::checked(
                core.controls.girder_variant[slot],
                18,
            )?;
            let image = core.resources.girder_image(variant).ok()?;
            let [x, y] =
                w2_sim::terrain_tools::clamp_girder_cursor([point.x, point.y], image.size());
            return Some(GroundPosition { x, y });
        }
        let image = core.resources.scene.terrain_image();
        let top = if self.weapon.is_some_and(|weapon| weapon.value() == 32)
            && core.resources.terrain.opaque_scalar() == 0
        {
            -256
        } else {
            0
        };
        Some(GroundPosition {
            x: point.x.clamp(0, (i32::from(image.width) - 8) << 16),
            y: point
                .y
                .clamp(top << 16, (i32::from(image.height) - 24) << 16),
        })
    }
    /// The hint the next frame's gameplay input reads: whether the pointer
    /// is over the world, whether a left click there picks a target, and how
    /// many aim steps separate `aim` (the live aim, while the crosshair is up)
    /// from the pointer.
    pub(super) fn world_pointer(
        &self,
        response: &ui::Response,
        camera: &ViewerCamera,
        core: &MatchCore,
        view: Option<crate::hotseat_match::runtime::presentation::environment::SceneWorldView>,
        aim: Option<i32>,
    ) -> crate::world_pointer::WorldPointer {
        let pointer = response
            .ctx
            .input(|input| input.pointer.hover_pos())
            .filter(|pointer| response.hovered() && response.rect.contains(*pointer));
        let world = pointer.and_then(|pointer| match view {
            Some(view) => view.pointer(pointer),
            None => map_world_point(camera, response.rect, pointer).map(|point| [point.x, point.y]),
        });
        let steer = aim.zip(world).and_then(|(aim, [x, y])| {
            let slot = core
                .turn
                .active
                .map(crate::hotseat_match::controls::physical_slot)?;
            let actor = core.movement().actors()[slot].as_ref()?;
            let body = actor.words().body;
            let from = body.contact.landing.position;
            let word = |value: i32| value as f32 / 65536.0;
            let mut target =
                crate::world_pointer::aim_word([word(from.x), word(from.y)], [word(x), word(y)]);
            if let Some(weapon) = core.controls.selected_profile(slot) {
                target = crate::hotseat_match::controls::reachable_aim(
                    core.configuration.weapons[weapon],
                    target,
                );
            }
            // 4247e0 mirrors the aim for a worm whose 1a0 is negative.
            let facing = if (body.contact.word_1a0 as i32) < 0 {
                -1
            } else {
                1
            };
            let turn = crate::world_pointer::turn_towards(facing, word(x) - word(from.x));
            Some(((target - aim) / 0x200, turn))
        });
        crate::world_pointer::WorldPointer::new(
            pointer.is_some(),
            self.cursor_open(),
            steer.map(|(steps, _)| steps),
            steer.map_or(0, |(_, turn)| turn),
        )
        .with_worm_choice(
            core.controls
                .manual_worm_candidate_from_actors(
                    &core.turn,
                    core.movement().actors(),
                    core.configuration.roster.counts,
                    core.selection_mode(),
                )
                .is_ok_and(|candidate| candidate.is_some()),
        )
        .with_on_rope(
            core.turn
                .active
                .map(crate::hotseat_match::controls::physical_slot)
                .and_then(|slot| core.movement().actors()[slot].as_ref())
                .is_some_and(|actor| actor.words().body.contact.landing.entry.word_8c == 0x78),
        )
    }
    pub(super) fn map_proposal(
        &mut self,
        response: &ui::Response,
        camera: &ViewerCamera,
        core: &MatchCore,
        view: Option<crate::hotseat_match::runtime::presentation::environment::SceneWorldView>,
    ) -> Option<GroundPosition> {
        if !self.accepting || !(self.choose_on_map || self.classic) || !response.clicked() {
            return None;
        }
        //412aa0 gives the foremost human world-input owner to412400 when
        //the target cursor is closed. 98 is the retained live physical
        //selector (not the separate per-worm descriptor48 memory). Re-send
        //the existing412 intent once; this click does not also submit411.
        if self.classic && !self.map_armed {
            let slot = core
                .turn
                .active
                .map(crate::hotseat_match::controls::physical_slot)?;
            let actor = core.movement().actors()[slot].as_ref()?;
            if actor.health().is_some_and(|health| health.current > 0)
                && actor.tools().roster_f00 == 0
                && actor.words().control.word_13c != 0
                && self.weapon.is_some_and(|weapon| weapon.value() != 0)
                && self.claim_event(&response.ctx)
            {
                self.reselect_proposal = self.weapon;
            }
            return None;
        }
        let pointer = response.interact_pointer_pos()?;
        let image = core.resources.scene.terrain_image();
        let teleport = self.weapon.is_some_and(|weapon| weapon.value() == 32);
        let girder = self.weapon.is_some_and(|weapon| weapon.value() == 27);
        let raw_position = if let Some(view) = view {
            if !response.rect.contains(pointer) {
                return None;
            }
            let [x, y] = view.pointer(pointer)?;
            GroundPosition { x, y }
        } else if teleport || girder {
            map_world_point(camera, response.rect, pointer)?
        } else {
            map_target(camera, response.rect, pointer, image.width, image.height)?
        };
        let position = if teleport {
            //412aa0 clamps its retained cursor before412970, including the
            //open sky above the image. Search results may extend31px farther.
            let top = if core.resources.terrain.opaque_scalar() == 0 {
                -256
            } else {
                0
            };
            GroundPosition {
                x: raw_position.x.clamp(0, (i32::from(image.width) - 8) << 16),
                y: raw_position
                    .y
                    .clamp(top << 16, (i32::from(image.height) - 24) << 16),
            }
        } else if girder {
            // 412740 clamps inside clicked_girder_target before 4127f0 admission.
            raw_position
        } else {
            w2_sim::homing_weapons::WorldTarget::checked(raw_position, image.width, image.height)?
                .point()
        };
        if !self.claim_event(&response.ctx) {
            return None;
        }
        let position = self.admit_target_proposal(core, position, teleport, girder)?;
        self.x = (position.x >> 16) as u16;
        self.y = (position.y >> 16).max(0) as u16;
        self.choose_on_map = false;
        self.map_armed = false;
        Some(position)
    }
}
/// The system pointer a drawn target cursor asks for over the battlefield:
/// hidden behind the team cursor sprite, or the arrow when that sprite is
/// unavailable. With no target cursor drawn (closed by a click, or no
/// targeted weapon) the world keeps its own policy, which hides the system
/// pointer during play as worms2.exe does (ShowCursor(FALSE)); forcing the
/// arrow there flashed it while a clicked Teleport was being sent.
pub(super) fn world_system_pointer(
    cursor_drawn: bool,
    sprite_available: bool,
) -> Option<ui::CursorIcon> {
    cursor_drawn.then_some(if sprite_available {
        ui::CursorIcon::Hidden
    } else {
        ui::CursorIcon::Default
    })
}
fn scroll(response: &ui::Response) {
    if response.gained_focus()
        || response.has_focus() && !response.interact_rect.contains_rect(response.rect)
    {
        response.scroll_to_me(Some(ui::Align::Center));
    }
}
pub(super) fn selected(core: &MatchCore) -> Option<GroundPosition> {
    let slot = core
        .turn
        .active
        .map(crate::hotseat_match::controls::physical_slot)?;
    core.controls.selected_profile(slot)?;
    core.controls.targets[slot].map(|target| target.point())
}
/// Weapons whose action reads the retained world target.
fn targeted(core: &MatchCore, weapon: usize) -> bool {
    matches!(
        core.configuration.weapons[weapon].id.value(),
        2 | 4 | 8 | 27 | 32 | 48
    ) || core.configuration.weapons[weapon].strike.is_some()
}
/// 408171: a 411 target sets TEAM120 except for Girder, Teleport and Donkey.
pub(super) fn marks_target(core: &MatchCore, weapon: usize) -> bool {
    targeted(core, weapon) && !matches!(core.configuration.weapons[weapon].id.value(), 27 | 32 | 44)
}
/// The retained target outlives its use (and the turn) in Core. Show the
/// marker only while the active worm can still act on it: a target-using
/// weapon, an Active turn, an unfired action and an idle or aiming worm.
pub(super) fn marker_point(core: &MatchCore) -> Option<GroundPosition> {
    let point = selected(core)?;
    let slot = core
        .turn
        .active
        .map(crate::hotseat_match::controls::physical_slot)?;
    let weapon = core.controls.selected_profile(slot)?;
    let mode = core.movement().actors()[slot]
        .as_ref()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c;
    (targeted(core, weapon)
        && core.turn.phase == TurnPhase::Active
        && core.controls.shooting[slot].phase == ShotPhase::Aiming
        && matches!(mode, 0x65..=0x67))
    .then_some(point)
}
pub(super) fn marker(
    painter: &ui::Painter,
    core: &MatchCore,
    origin: ui::Pos2,
    scale: f32,
    view: Option<crate::hotseat_match::runtime::presentation::environment::SceneWorldView>,
) -> Result<(), String> {
    if let Some(point) = marker_point(core) {
        let point = if let Some(view) = view {
            let [x, y] = view.position([point.x, point.y])?;
            GroundPosition { x, y }
        } else {
            point
        };
        let p = origin + ui::vec2(point.x as f32 / 65536.0, point.y as f32 / 65536.0) * scale;
        let stroke = ui::Stroke::new(2.0, Color32::YELLOW);
        if let Some(slot) = core
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            && let Some(weapon) = core.controls.selected_profile(slot)
            && core.configuration.weapons[weapon].id.value() == 27
            && let Some(variant) = w2_sim::terrain_tools::GirderVariant::checked(
                core.controls.girder_variant[slot],
                18,
            )
            && let Ok(image) = core.resources.girder_image(variant)
        {
            let size = image.size();
            let top = ui::pos2(
                ((point.x >> 16) - size[0] / 2) as f32,
                ((point.y >> 16) - size[1] / 2) as f32,
            );
            let rect = ui::Rect::from_min_size(
                origin + top.to_vec2() * scale,
                ui::vec2(size[0] as f32, size[1] as f32) * scale,
            );
            //Read-only dimensions of the selected source cell, never placement
            //admission or a raster footprint fed back into the simulation.
            painter.rect_stroke(rect, 0.0, stroke, ui::StrokeKind::Inside);
        }
        painter.circle_stroke(p, 6.0, stroke);
        painter.line_segment([p - ui::vec2(10.0, 0.0), p + ui::vec2(10.0, 0.0)], stroke);
        painter.line_segment([p - ui::vec2(0.0, 10.0), p + ui::vec2(0.0, 10.0)], stroke);
    }
    Ok(())
}

fn map_target(
    camera: &ViewerCamera,
    viewport: ui::Rect,
    pointer: ui::Pos2,
    width: u16,
    height: u16,
) -> Option<GroundPosition> {
    let position = map_world_point(camera, viewport, pointer)?;
    w2_sim::homing_weapons::WorldTarget::checked(position, width, height)
        .map(|target| target.point())
}

fn map_world_point(
    camera: &ViewerCamera,
    viewport: ui::Rect,
    pointer: ui::Pos2,
) -> Option<GroundPosition> {
    if !viewport.contains(pointer) {
        return None;
    }
    let point = camera.view_to_source(
        f64::from(pointer.x - viewport.left()),
        f64::from(pointer.y - viewport.top()),
    )?;
    Some(GroundPosition::new(
        (point.x * 65536.0).floor() as i32,
        (point.y * 65536.0).floor() as i32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Teleport turn with the classic map pointer: the weapon is aiming
    /// and the target cursor was opened by its selection.
    fn teleport_aiming() -> TargetUi {
        TargetUi {
            classic: true,
            accepting: true,
            map_armed: true,
            weapon: w2_formats::game_weapon_dispatch::GameWeaponId::new(32).ok(),
            ..TargetUi::default()
        }
    }

    #[test]
    fn a_click_closes_the_target_cursor_while_the_weapon_still_aims() {
        let mut target = teleport_aiming();
        assert!(target.cursor_open());
        // map_proposal's success path: 407b70 closes the cursor.
        target.map_armed = false;
        assert!(target.accepts_map_pointer());
        assert!(!target.cursor_open());
        // A new selection (412 -> 407c00) opens it again.
        target.arm_map();
        assert!(target.cursor_open());
        // The accessible panel layout picks on the map only once asked to.
        let mut panel = TargetUi {
            classic: false,
            ..teleport_aiming()
        };
        assert!(!panel.cursor_open());
        panel.choose_on_map = true;
        assert!(panel.cursor_open());
    }

    #[test]
    fn cursor_armed_for_tracks_click_close_rearm_and_weapon_change() {
        let runtime = crate::hotseat_match::runtime::NormalHotseatRuntime::new(
            crate::hotseat_match::tests::start(),
        )
        .unwrap();
        let core = runtime.core();
        let girder = w2_formats::game_weapon_dispatch::GameWeaponId::new(27).unwrap();
        let napalm = w2_formats::game_weapon_dispatch::GameWeaponId::new(23).unwrap();
        let mut ui = TargetUi::default();
        // Before any frame draws, a newly active weapon starts armed.
        assert!(ui.cursor_armed_for(core, girder));
        ui.owner = core.turn.active;
        ui.weapon = Some(girder);
        ui.map_armed = false;
        assert!(!ui.cursor_armed_for(core, girder));
        // Switching weapons or explicitly re-arming opens it again.
        assert!(ui.cursor_armed_for(core, napalm));
        ui.arm_map();
        assert!(ui.cursor_armed_for(core, girder));
    }

    #[test]
    fn only_a_drawn_target_cursor_overrides_the_battlefield_pointer() {
        assert_eq!(
            world_system_pointer(true, true),
            Some(ui::CursorIcon::Hidden)
        );
        assert_eq!(
            world_system_pointer(true, false),
            Some(ui::CursorIcon::Default)
        );
        // Closed after the click: never the arrow, whatever the art.
        for available in [true, false] {
            assert_eq!(world_system_pointer(false, available), None);
        }
    }
}
