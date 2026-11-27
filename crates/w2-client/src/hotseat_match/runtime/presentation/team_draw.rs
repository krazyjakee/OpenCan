//! TEAM407920 palette cells. These are independent of ActorDraw304/2fc.
//! The normal committed3ea receipt advances them; painting only borrows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TeamDraw {
    palette_104: [i32; 6],
    palette_target_108: [i32; 6],
    palette_active_10c: [bool; 6],
    owner: Option<usize>,
    marker_phase_12c: [u32; 6],
    cursor_phase_dc: i32,
    cursor_target_e0: i32,
    cursor_owner: Option<(u8, u8, u32)>,
    cursor: Option<w2_sim::ground_step::GroundPosition>,
    // Boxed: the presentation is built by value on deep, unoptimised stacks.
    marker: Box<TargetMarker>,
}

/// TEAM120..128, the latched world target drawn as `marker<colour>.spr`. A 411
/// target sets it; 413 (a new active worm) clears it; 412 (weapon select) and
/// 416 (release) clear it only with no live body; the last 429 clears it. So
/// it stays up while a homing body is still flying after the shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TargetMarker {
    shown_120: [Option<w2_sim::ground_step::GroundPosition>; 6],
    active: Option<(u8, u8)>,
    weapon: Option<usize>,
    target: Option<w2_sim::ground_step::GroundPosition>,
    live_a0: usize,
}
impl TeamDraw {
    pub(super) fn palette_changed(&mut self, team: Option<u8>, open: bool) {
        let team = team
            .and_then(|team| team.checked_sub(1))
            .map(usize::from)
            .filter(|&team| team < 6);
        if let Some(previous) = self.owner
            && (!open || team != Some(previous))
        {
            self.palette_target_108[previous] = 0;
            self.palette_active_10c[previous] = false;
        }
        if open && let Some(team) = team {
            self.owner = Some(team);
            self.palette_target_108[team] = 0x10000;
            self.palette_active_10c[team] = true;
        }
    }
    pub(super) fn work_visit(&mut self, core: &super::MatchCore) {
        self.sync_cursor(core);
        self.sync_marker(core);
        for phase in &mut self.marker_phase_12c {
            *phase = phase.wrapping_add(0xccc);
        }
        self.cursor_phase_dc = self
            .cursor_phase_dc
            .wrapping_add(w2_sim::fixed_word::fixed_mul(
                self.cursor_target_e0.wrapping_sub(self.cursor_phase_dc),
                0x3333,
            ));
        for (current, &target) in self.palette_104.iter_mut().zip(&self.palette_target_108) {
            // Native CDQ/XOR/SUB retains MIN as negative before signed JLE.
            *current = if target.wrapping_sub(*current).wrapping_abs() <= 0x1333 {
                target
            } else if target < *current {
                current.wrapping_sub(0x1333)
            } else {
                current.wrapping_add(0x1333)
            };
        }
    }
    fn sync_marker(&mut self, core: &super::MatchCore) {
        let marker = &mut self.marker;
        let live = core.live_projectile_count();
        if core.turn.active != marker.active {
            **marker = TargetMarker {
                active: core.turn.active,
                live_a0: marker.live_a0,
                ..TargetMarker::default()
            };
        }
        if let Some(owner) = core.turn.active
            && let Some(team) = usize::from(owner.0).checked_sub(1).filter(|&team| team < 6)
        {
            let slot = crate::hotseat_match::controls::physical_slot(owner);
            let weapon = core.controls.selected_profile(slot);
            if weapon != marker.weapon {
                marker.weapon = weapon;
                if live == 0 {
                    marker.shown_120[team] = None;
                }
            }
            let target = core.controls.targets[slot].map(|target| target.point());
            if target != marker.target {
                marker.target = target;
                if let (Some(point), Some(weapon)) = (target, weapon)
                    && super::targeting::marks_target(core, weapon)
                {
                    marker.shown_120[team] = Some(point);
                }
            }
            if core.turn.phase != w2_sim::hotseat_match::TurnPhase::Active && live == 0 {
                marker.shown_120[team] = None;
            }
        }
        if marker.live_a0 > 0 && live == 0 {
            marker.shown_120 = [None; 6];
        }
        marker.live_a0 = live;
    }
    pub(super) fn palette_pointer_team(&self) -> Option<u32> {
        self.owner
            .filter(|&team| self.palette_active_10c[team])
            .map(|team| team as u32 + 1)
    }
    /// The 1-based team whose pointer the battlefield shows: the turn
    /// owner's, else the first team's.
    pub(super) fn pointer_team(&self) -> u32 {
        self.owner.map_or(1, |team| team as u32 + 1)
    }
    pub(super) fn palette_fraction(&self) -> i32 {
        self.owner.map_or(0, |team| self.palette_104[team])
    }

    pub(super) fn observe_cursor(
        &mut self,
        core: &super::MatchCore,
        point: Option<w2_sim::ground_step::GroundPosition>,
    ) {
        self.sync_cursor(core);
        self.cursor = self.cursor_owner.and(point);
    }
    fn sync_cursor(&mut self, core: &super::MatchCore) {
        let owner = core.turn.active.and_then(|(team, worm)| {
            let slot = crate::hotseat_match::controls::physical_slot((team, worm));
            let profile = core.controls.selected_profile(slot)?;
            Some((team, worm, core.configuration.weapons[profile].id.value()))
        });
        //403db0 output4 is constant for these six physical selectors in
        //all fourteen retained setup profiles.412ba6/412be5 writes f0=-1/+1
        //through the SAME logical34/35 producer as admitted strike_direction.
        let rotated =
            owner.is_some_and(|(_, _, physical)| matches!(physical, 21 | 22 | 23 | 24 | 39 | 40));
        let target = if let Some((team, worm, _)) = owner {
            if rotated {
                let slot = crate::hotseat_match::controls::physical_slot((team, worm));
                // 4073d1 initializes TEAM+f0 to +1; show +1 until flipped left.
                let direction = match core.controls.strike_direction[slot] {
                    0 => 1,
                    other => other,
                };
                direction.wrapping_shl(13)
            } else {
                0xa000
            }
        } else {
            0
        };
        if self.cursor_owner != owner {
            //407c00 initializes BOTH words for the rotated branch. Later
            //direction inputs change only e0;407e40 smooths dc on3ea.
            self.cursor_phase_dc = if rotated { target } else { 0 };
            self.cursor = None;
        }
        self.cursor_owner = owner;
        self.cursor_target_e0 = target;
    }
    pub(super) fn cursor_sprite(&self) -> Option<(u32, u32)> {
        self.cursor?;
        if self.palette_pointer_team().is_some() {
            return None;
        }
        let (team, _, _) = self.cursor_owner?;
        Some((0x267 + u32::from(team), self.cursor_phase_dc as u32))
    }
    pub(super) fn append_world(
        &self,
        core: &super::MatchCore,
        raw_team: u32,
        packets: &mut Vec<super::world_queue::Submission>,
    ) {
        use super::world_queue::{Draw, Submission};
        let Some(team) = raw_team
            .checked_sub(1)
            .map(|team| team as usize)
            .filter(|&team| team < 6)
        else {
            return;
        };
        // 407a30 draws the latch whenever it is set, active team or not.
        if let Some(position) = self.marker.shown_120[team] {
            packets.push(Submission {
                order: 0x40001,
                owner: None,
                draw: Draw::Sprite {
                    position,
                    resource: 0x26d + raw_team,
                    phase: self.marker_phase_12c[team],
                },
            });
        }
        if core
            .turn
            .active
            .is_none_or(|owner| u32::from(owner.0) != raw_team)
        {
            return;
        }
        // Girder, Teleport and Concrete Donkey never set the TEAM120 latch,
        // but if a target is placed while the worm is in idle (e.g. right
        // after walking), show the retained target while the worm can act.
        if self.marker.shown_120[team].is_none()
            && let Some((_, _, weapon)) = self.cursor_owner
            && matches!(weapon, 27 | 32 | 44)
            && let Some(position) = super::targeting::marker_point(core)
        {
            if weapon == 27 {
                let slot = crate::hotseat_match::controls::physical_slot(core.turn.active.unwrap());
                packets.push(Submission {
                    order: 0x40001,
                    owner: None,
                    draw: Draw::Girder {
                        position,
                        variant: core.controls.girder_variant[slot],
                    },
                });
            } else {
                packets.push(Submission {
                    order: 0x40001,
                    owner: None,
                    draw: Draw::Sprite {
                        position,
                        resource: 0x26d + raw_team,
                        phase: self.marker_phase_12c[team],
                    },
                });
            }
        }
        let Some(position) = self
            .cursor
            .filter(|_| self.palette_pointer_team().is_none())
        else {
            return;
        };
        let Some((_, _, weapon)) = self.cursor_owner else {
            return;
        };
        if weapon == 27 {
            let slot = crate::hotseat_match::controls::physical_slot(core.turn.active.unwrap());
            packets.push(Submission {
                order: 0x40001,
                owner: None,
                draw: Draw::Girder {
                    position,
                    variant: core.controls.girder_variant[slot],
                },
            });
        }
        packets.push(Submission {
            order: 0x40000,
            owner: None,
            draw: Draw::Sprite {
                position: w2_sim::ground_step::GroundPosition::new(
                    position.x.wrapping_add(10 << 16),
                    position.y.wrapping_add(10 << 16),
                ),
                resource: 0x267 + raw_team,
                phase: self.cursor_phase_dc as u32,
            },
        });
    }
}

///One current checked bank cell per UI context, not eighteen RGBA copies.
///The cache owns a registry handle, never a Context reference.
#[derive(Clone)]
struct GirderTexture {
    source: u64,
    palette: [i32; 2],
    texture: w2_ui::TextureHandle,
}
pub(super) fn paint_girder(
    painter: &w2_ui::Painter,
    core: &super::MatchCore,
    frame: super::WorldFrameView,
    position: w2_sim::ground_step::GroundPosition,
    variant: i32,
    transform: crate::hotseat_match::runtime::presentation::environment::PaletteTransform,
) -> Result<(), String> {
    use w2_ui as ui;
    let Some(variant) = w2_sim::terrain_tools::GirderVariant::checked(variant, 18) else {
        return Ok(());
    };
    let Ok(image) = core.resources.girder_image(variant) else {
        return Ok(());
    };
    let (Ok(indices), Some(palette)) = (image.indices(), core.resources.terrain_palette.as_ref())
    else {
        return Ok(());
    };
    let size = image.size().map(|dimension| dimension as usize);
    if size[0].checked_mul(size[1]) != Some(indices.len()) || indices.len() > 256 * 1024 {
        return Err("Girder preview exceeds its checked image extent.".into());
    }
    let mut colours = [[0_u8; 4]; 256];
    for &index in indices {
        if index == 0 || colours[usize::from(index)][3] != 0 {
            continue;
        }
        let rgb = palette
            .slot_rgb(index)
            .ok_or("Girder preview has no registered colour.")?
            .map(|value| value as u8);
        let [r, g, b] = transform.colour(
            crate::hotseat_match::runtime::presentation::environment::PaletteGroup::One,
            rgb,
        );
        colours[usize::from(index)] = [r, g, b, 255];
    }
    //Identity includes actual bound colours and pixels, so a subsequent match
    //cannot reuse another terrain's palette even if its allocation is recycled.
    let source = indices
        .iter()
        .copied()
        .chain(colours.into_iter().flatten())
        .chain(size.into_iter().flat_map(usize::to_le_bytes))
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    let id = ui::Id::new("normal-current-girder-bank-cell");
    let previous = painter
        .ctx()
        .data(|data| data.get_temp::<GirderTexture>(id));
    let cached = if let Some(previous) =
        previous.filter(|cache| cache.source == source && cache.palette == transform.words())
    {
        previous
    } else {
        let rgba = indices
            .iter()
            .flat_map(|&index| colours[usize::from(index)])
            .collect::<Vec<_>>();
        let texture = painter.ctx().load_texture(
            "normal-original-girder-preview",
            ui::ColorImage::from_rgba_unmultiplied(size, &rgba),
            ui::TextureOptions::SHARP,
        );
        let cached = GirderTexture {
            source,
            palette: transform.words(),
            texture,
        };
        painter
            .ctx()
            .data_mut(|data| data.insert_temp(id, cached.clone()));
        cached
    };
    let point = frame.project(position)?;
    let top = ui::vec2(
        (point.x >> 16).wrapping_sub(size[0] as i32 / 2) as f32,
        (point.y >> 16).wrapping_sub(size[1] as i32 / 2) as f32,
    );
    painter.image(
        cached.texture.id(),
        ui::Rect::from_min_size(
            frame.origin + top * frame.scale,
            ui::vec2(size[0] as f32, size[1] as f32) * frame.scale,
        ),
        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
        ui::Color32::WHITE,
    );
    Ok(())
}
