//! Per-frame projection and admission preparation for the retained environment scene.
use super::super::{
    bitmap::{PixelRect, bitmap_copy},
    colors::SceneColors,
    composition::{SceneColor, SceneDrawInputs, compose},
    motion::SceneMotion,
    projection::SceneView,
};
use super::gradient::rgb;
use super::{
    Command, EnvironmentScene, Frame, MAX_SCENE_SIDE, SceneAdmission, SceneDraw, SceneWorldView,
};
use crate::StringErr;
use crate::hotseat_match::MatchCore;
use w2_ui::{self as ui, Rect};

impl EnvironmentScene {
    pub(in crate::hotseat_match) fn prepare_frame(
        &mut self,
        core: &MatchCore,
        motion: &SceneMotion,
        viewport: Rect,
        source_center: [f64; 2],
        scale: f32,
        smooth_fraction: Option<f64>,
    ) -> Result<bool, String> {
        let smooth_motion = smooth_fraction.is_some();
        let motion_fraction = smooth_fraction.unwrap_or(1.0);
        let Some(detail) = self.detail else {
            self.frame = None;
            self.commands.clear();
            self.root_admissions.clear();
            self.child_admissions.clear();
            self.pending_layers.clear();
            self.terrain = None;
            self.world_view = None;
            self.diagnostic = None;
            return Ok(false);
        };
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid scene scale.".to_owned());
        }
        let base_size =
            [viewport.width(), viewport.height()].map(|side| (side / scale).ceil() as i32);
        if base_size
            .iter()
            .any(|side| !(1..=MAX_SCENE_SIDE).contains(side))
        {
            return Err("The logical scene viewport exceeds its bounded pixel extent.".to_owned());
        }
        // Pad logical clip margins slightly when sub-pixel camera and parallax
        // offsets are active so tiled fills/water never expose a 1 px edge seam.
        let size = if smooth_motion {
            base_size.map(|side| side.saturating_add(4).min(MAX_SCENE_SIDE))
        } else {
            base_size
        };
        let records = core
            .resources
            .environment_scene_art
            .as_ref()
            .as_ref()
            .map_err(Clone::clone)?;
        let bounds = core.environment_controller;
        let gradient_ids: Vec<_> = (0..records.colors.gradient.len() as u32).collect();
        let fraction = if smooth_motion && motion_fraction.is_finite() {
            motion_fraction.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let surface_phase = if smooth_motion && motion.base_visits != 0 {
            let back = ((1.0 - fraction) * f64::from(0x7ae_u32)).round() as u32;
            motion.surface_phase.wrapping_sub(back) & 0xffff
        } else {
            motion.surface_phase
        };
        let calls = compose(
            SceneDrawInputs {
                detail,
                world: [
                    bounds.left_fixed,
                    bounds.top_fixed,
                    (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
                ],
                waterline: core.movement().environment().waterline,
                scene_position: [0, 0],
                surface_phase,
            },
            &gradient_ids,
        )?;
        let mut view = SceneView::default();
        let position = source_center.map(|value| (value * 65536.0) as i32);
        view.set_position([position[0], position[1], 0]);
        let snapped_center = [
            f64::from(position[0].wrapping_add(0x8000) & !0xffff) / 65536.0,
            f64::from(position[1].wrapping_add(0x8000) & !0xffff) / 65536.0,
        ];
        let camera_subpixel = if smooth_motion {
            [
                source_center[0] - snapped_center[0],
                source_center[1] - snapped_center[1],
            ]
        } else {
            [0.0, 0.0]
        };
        //ViewerCamera already clamps this center against the same world
        //bounds and owns the complete host zoom/DPI transform. Original
        //packet recipients project bitmap origins but keep source extents.
        //A second410380 fit on a large host viewport would therefore scale
        //positions without scaling terrain/sprites, detaching their feet and
        //water. Keep the ordinary raster plane at depth0; the exact legacy
        //fit remains available to its original follow/contract consumers.
        let offset = size.map(|side| side / 2);
        let clip = PixelRect([0, 0, size[0], size[1]]);
        let mut commands = Vec::with_capacity(calls.regions.len() + 1);
        let mut region_admissions = Vec::with_capacity(calls.regions.len());
        for &region in &calls.regions {
            let before = commands.len();
            let (color, source_group) = match region.color {
                SceneColor::Lookup(8) => (SceneColors::OUTSIDE, 1),
                SceneColor::Lookup(10) => (records.colors.fill, 2),
                SceneColor::Gradient(index) => (
                    *records
                        .colors
                        .gradient
                        .get(index as usize)
                        .ok_or("The scene gradient identity is unavailable.")?,
                    3,
                ),
                SceneColor::Lookup(_) => return Err("Unbound shared scene color.".to_owned()),
            };
            let palette_group =
                color.palette_group(records.device_prefix.as_ref().ok(), source_group)?;
            let color = rgb(color, records.device_prefix.as_ref().ok())?;
            if let Some([left, top, right, bottom, _]) =
                view.region(region.packet(0)).string_err()?
                && let Some(rect) =
                    PixelRect([left as i32, top as i32, right as i32, bottom as i32])
                        .fill(offset, clip)
            {
                commands.push(Command::Fill {
                    order: region.order as u32,
                    rect,
                    color,
                    palette_group,
                });
            }
            region_admissions.push(SceneAdmission {
                order: region.order as u32,
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 32)
                } else {
                    SceneDraw::Empty(32)
                },
            });
        }
        let gradient_admission = if let Some(packet) = calls.gradient_packet(0) {
            let before = commands.len();
            if let Some([y, _]) = view.gradient(packet).string_err()? {
                self.gradient.as_ref().map_err(Clone::clone)?;
                let subpixel_y = if smooth_motion {
                    let frac = view
                        .point(0, packet[2] as i32, packet[3] as i32)
                        .string_err()?
                        .map_or(0, |pt| pt[1] & 0xffff);
                    let denom = 256.0 + f64::from(packet[3] as i32 >> 16);
                    let factor = if denom > 0.0 { 256.0 / denom } else { 1.0 };
                    frac.wrapping_add(((1.0 - factor) * camera_subpixel[1] * 65536.0).round() as i32)
                } else {
                    0
                };
                commands.push(Command::Gradient {
                    order: packet[1],
                    y: (y as i32).wrapping_add(offset[1]),
                    subpixel_y,
                });
            }
            Some(SceneAdmission {
                order: packet[1],
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 20)
                } else {
                    SceneDraw::Empty(20)
                },
            })
        } else {
            None
        };
        let mut debris_admissions = Vec::new();
        if detail > 3 {
            self.debris.as_ref().map_err(Clone::clone)?;
            for (ordinal, instance) in self.instances.iter().enumerate() {
                //Complete cached45b1b0 case3eb: order16ffff-ordinal,
                //word144/148 position, zero depth, resource6, word158 phase.
                let packet = [
                    4,
                    0x16ffff_u32.wrapping_sub(ordinal as u32),
                    0,
                    instance.words[0] as u32 & 0xffff_0000,
                    instance.words[1] as u32 & 0xffff_0000,
                    0,
                    0,
                    6,
                    instance.words[5] as u32,
                ];
                let before = commands.len();
                if let Some([x, y, _, phase]) = view.layer(packet).string_err()? {
                    let subpixel = if smooth_motion {
                        let curr = [instance.words[0], instance.words[1]];
                        let prev = self
                            .previous_instances
                            .get(ordinal)
                            .copied()
                            .unwrap_or(curr);
                        let dx = i64::from(curr[0]) - i64::from(prev[0]);
                        let dy = i64::from(curr[1]) - i64::from(prev[1]);
                        // Cut on map-edge or waterline wrap rather than sliding across the level.
                        const WRAP_LIMIT: i64 = 128 << 16;
                        let interp_x = if dx.abs() > WRAP_LIMIT {
                            curr[0]
                        } else {
                            prev[0].wrapping_add((dx as f64 * fraction).round() as i32)
                        };
                        let interp_y = if dy.abs() > WRAP_LIMIT {
                            curr[1]
                        } else {
                            prev[1].wrapping_add((dy as f64 * fraction).round() as i32)
                        };
                        [
                            interp_x.wrapping_sub(curr[0] & !0xffff),
                            interp_y.wrapping_sub(curr[1] & !0xffff),
                        ]
                    } else {
                        [0, 0]
                    };
                    commands.push(Command::Debris {
                        order: packet[1],
                        position: [
                            (x as i32)
                                .wrapping_add(offset[0].wrapping_shl(16))
                                .wrapping_add(subpixel[0]),
                            (y as i32)
                                .wrapping_add(offset[1].wrapping_shl(16))
                                .wrapping_add(subpixel[1]),
                        ],
                        phase,
                    });
                }
                debris_admissions.push(SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                });
            }
        }
        let mut cloud_admissions = Vec::new();
        if detail == 5 {
            for (packet, subpixel_x) in self
                .clouds
                .as_ref()
                .map_err(Clone::clone)?
                .packets(smooth_motion, fraction)
            {
                let before = commands.len();
                if let Some([x, y, resource, phase]) = view.layer(packet).string_err()? {
                    commands.push(Command::Emission {
                        order: packet[1],
                        position: [
                            (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                            (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                        ],
                        subpixel: [subpixel_x, 0],
                        resource,
                        phase,
                    });
                }
                cloud_admissions.push(SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                });
            }
        }
        let mut child_admissions = Vec::new();
        for (slot, child) in core
            .environment_scene_tasks
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, child)| child.as_ref().map(|child| (slot, child)))
        {
            //4047b0 owns a text cache; the common world queue submits its
            //typed text draw at this child's traversal position instead.
            if matches!(
                child.kind,
                crate::hotseat_match::engine::environment_rules::SceneTaskKind::MovingText { .. }
            ) {
                continue;
            }
            let before = commands.len();
            let packet = child.draw_packet();
            if let Some([x, y, resource, phase]) = view.layer(packet).string_err()? {
                let subpixel = if smooth_motion {
                    let curr = [child.words[0], child.words[1]];
                    let prev = self
                        .previous_scene_tasks
                        .iter()
                        .find(|(s, o, _)| *s == slot && *o == child.order)
                        .map_or(curr, |(_, _, p)| *p);
                    let dx = i64::from(curr[0]) - i64::from(prev[0]);
                    let dy = i64::from(curr[1]) - i64::from(prev[1]);
                    let interp_x = if dx.abs() > i64::from(i32::MAX) {
                        curr[0]
                    } else {
                        prev[0].wrapping_add((dx as f64 * fraction).round() as i32)
                    };
                    let interp_y = if dy.abs() > i64::from(i32::MAX) {
                        curr[1]
                    } else {
                        prev[1].wrapping_add((dy as f64 * fraction).round() as i32)
                    };
                    [
                        interp_x.wrapping_sub(curr[0] & !0xffff),
                        interp_y.wrapping_sub(curr[1] & !0xffff),
                    ]
                } else {
                    [0, 0]
                };
                commands.push(Command::Emission {
                    order: packet[1],
                    position: [
                        (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                        (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                    ],
                    subpixel,
                    resource,
                    phase,
                });
            }
            child_admissions.push((
                slot,
                child.order,
                SceneAdmission {
                    order: packet[1],
                    draw: if commands.len() > before {
                        SceneDraw::Packet(before, 36)
                    } else {
                        SceneDraw::Empty(36)
                    },
                },
            ));
        }
        let mut pending_layers = Vec::with_capacity(6);
        let mut layer_admissions = Vec::with_capacity(6);
        for call in calls.layers.into_iter().flatten() {
            let packet = call.packet();
            let before = commands.len();
            if let Some(projected) = view.layer(packet).string_err()? {
                let [x, y, resource, phase] = projected;
                let background = match resource & 0xffff {
                    1 => false,
                    2 => true,
                    _ => return Err("Unbound selected plain scene resource.".to_owned()),
                };
                let sprite = if background {
                    &self.background
                } else {
                    &self.layer
                };
                let (index, copies) = sprite.as_ref().map_err(Clone::clone)?.copies(
                    [
                        (x as i32).wrapping_add(offset[0].wrapping_shl(16)),
                        (y as i32).wrapping_add(offset[1].wrapping_shl(16)),
                    ],
                    phase,
                    resource,
                    clip,
                )?;
                let subpixel_x = if smooth_motion {
                    let x_depth = if packet[2] & 1 != 0 {
                        packet[6] as i32
                    } else {
                        packet[5] as i32
                    };
                    let denom = 256.0 + f64::from(x_depth >> 16);
                    let factor = if denom > 0.0 { 256.0 / denom } else { 1.0 };
                    ((x as i32) & 0xffff)
                        .wrapping_add(((1.0 - factor) * camera_subpixel[0] * 65536.0).round() as i32)
                } else {
                    0
                };
                commands.push(Command::Plain {
                    order: packet[1],
                    background,
                    index,
                    copies,
                    subpixel_x,
                });
                pending_layers.push((packet, projected));
            }
            layer_admissions.push(SceneAdmission {
                order: packet[1],
                draw: if commands.len() > before {
                    SceneDraw::Packet(before, 36)
                } else {
                    SceneDraw::Empty(36)
                },
            });
        }
        //45ab20 emits terrain, then layer loop, gradient, regions.45b1b0
        //appends Debris before broadcasting its children. Projection rejects
        //only painting; every original pointer remains in the common sort.
        let mut root_admissions = vec![SceneAdmission {
            order: calls.terrain[0],
            draw: SceneDraw::Terrain,
        }];
        root_admissions.extend(layer_admissions);
        root_admissions.extend(gradient_admission);
        root_admissions.extend(region_admissions);
        root_admissions.extend(debris_admissions);
        root_admissions.extend(cloud_admissions);
        let terrain = view
            .terrain(calls.terrain)
            .string_err()?
            .and_then(|[x, y, rows, flags]| {
                if rows <= 0 || !(1..=3).contains(&(flags & 0xffff)) {
                    return None;
                }
                bitmap_copy(
                    [x.wrapping_add(offset[0]), y.wrapping_add(offset[1])],
                    [1920, rows.min(696)],
                    [0, 0],
                    flags & 0x400000 == 0,
                    clip,
                )
            });
        self.diagnostic = None;
        self.pending_layers = pending_layers;
        self.commands = commands;
        self.root_admissions = root_admissions;
        self.child_admissions = child_admissions;
        self.terrain = terrain;
        let frame = Frame {
            size,
            origin: viewport.center()
                - ui::vec2(
                    offset[0] as f32 + camera_subpixel[0] as f32,
                    offset[1] as f32 + camera_subpixel[1] as f32,
                ) * scale,
            scale,
        };
        self.frame = Some(frame);
        self.world_view = Some(SceneWorldView { view, frame });
        Ok(true)
    }
}
