//! Scene admission painting, sorting and terrain clipping.
use super::gradient::paint_gradient;
use super::{Command, EnvironmentScene, SceneAdmission, SceneDraw, ScenePass, SceneSprite};
use crate::hotseat_match::MatchCore;
use w2_ui::{self as ui, Color32, Painter, Rect};

impl EnvironmentScene {
    ///Borrow the SAME terrain texture through the original positive/capped
    ///line-count clip. There is no second terrain bitmap, mask or water plane.
    pub(in crate::hotseat_match) fn terrain_painter(&self, painter: &Painter) -> Painter {
        let rect = match (self.frame, self.terrain) {
            (Some(frame), Some(copy)) => {
                let [left, top, right, bottom] = copy.destination.0;
                Rect::from_min_max(
                    frame.origin + ui::vec2(left as f32, top as f32) * frame.scale,
                    frame.origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                )
            }
            _ => Rect::NOTHING,
        };
        let clipped = painter.with_clip_rect(painter.clip_rect().intersect(rect));
        if self.terrain.is_some_and(|copy| !copy.source_color_key) {
            //The existing RGBA terrain has binary source-zero alpha. When
            //40ddb0 clears SRCCOLORKEY, original device0 is opaque black
            //(40b280 initialization); backing the same clipped texture with
            //black implements that exact operation without a second image.
            clipped.rect_filled(rect, 0.0, Color32::BLACK);
        }
        clipped
    }

    ///Keep the three recovered scene boundaries on the SAME normal painter.
    ///Lower water is behind actors; upper water is in front. Neither belongs
    ///after the peer-owned HUD or to a second full-screen overlay.
    pub(in crate::hotseat_match) fn paint(&mut self, painter: &Painter, pass: ScenePass) {
        let mut order: Vec<_> = (0..self.commands.len()).collect();
        super::super::queue::draw_order(&mut order, |&index| self.commands[index].order());
        for index in order {
            if pass.contains(self.commands[index].order()) {
                let bytes = match self.commands[index] {
                    Command::Fill { .. } => 32,
                    Command::Gradient { .. } => 20,
                    Command::Debris { .. } | Command::Plain { .. } | Command::Emission { .. } => 36,
                };
                let _ = self.paint_submission(painter, SceneDraw::Packet(index, bytes));
            }
        }
    }

    ///The off-world actor recipient reads these SAME original9dc0/4/8
    ///bounds, independently of the human camera's current pan/zoom.
    pub(in crate::hotseat_match) fn world_bounds(core: &MatchCore) -> [i32; 3] {
        let bounds = core.environment_controller;
        [
            bounds.left_fixed,
            (1920_i32 << 16).wrapping_sub(bounds.left_fixed),
            bounds.top_fixed,
        ]
    }

    pub(in crate::hotseat_match) fn root_admissions(&self) -> &[SceneAdmission] {
        &self.root_admissions
    }

    pub(in crate::hotseat_match) fn child_admission(
        &self,
        slot: usize,
        order: u64,
    ) -> Result<SceneAdmission, String> {
        self.child_admissions
            .iter()
            .find(|(index, sequence, _)| *index == slot && *sequence == order)
            .map(|(_, _, packet)| *packet)
            .ok_or_else(|| {
                "The retained scene child has no matching prepared draw admission.".to_owned()
            })
    }

    ///Use the existing exact pointer permutation for one complete normal
    ///admission union. Empty/offscreen packets participate in this same sort.
    pub(in crate::hotseat_match) fn sort_submissions<T>(
        submissions: &mut [T],
        order: impl Fn(&T) -> u32,
    ) {
        super::super::queue::draw_order(submissions, order);
    }

    pub(in crate::hotseat_match) fn paint_submission(
        &mut self,
        painter: &Painter,
        draw: SceneDraw,
    ) -> Option<SceneSprite> {
        let frame = self.frame?;
        let SceneDraw::Packet(index, _) = draw else {
            return None;
        };
        match self.commands.get(index)? {
            Command::Fill {
                rect,
                color,
                palette_group,
                ..
            } => {
                let color =
                    palette_group.map_or(*color, |group| self.palette.colour(group, *color));
                let [left, top, right, bottom] = rect.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        frame.origin + ui::vec2(left as f32, top as f32) * frame.scale,
                        frame.origin + ui::vec2(right as f32, bottom as f32) * frame.scale,
                    ),
                    0.0,
                    Color32::from_rgb(color[0], color[1], color[2]),
                );
            }
            Command::Gradient { y, subpixel_y, .. } => {
                if let Ok(gradient) = &mut self.gradient {
                    paint_gradient(painter, frame, *y, *subpixel_y, gradient);
                }
            }
            Command::Debris {
                position, phase, ..
            } => {
                if let Ok(debris) = &mut self.debris {
                    debris.paint(painter, frame, *position, *phase);
                }
            }
            Command::Plain {
                background,
                index,
                copies,
                subpixel_x,
                ..
            } => {
                let sprite = if *background {
                    &mut self.background
                } else {
                    &mut self.layer
                };
                if let Ok(sprite) = sprite {
                    sprite.paint(painter, frame, *index, copies, *subpixel_x);
                }
            }
            Command::Emission {
                position,
                subpixel,
                resource,
                phase,
                ..
            } => {
                return Some(SceneSprite {
                    origin: frame.origin
                        + ui::vec2(subpixel[0] as f32 / 65536.0, subpixel[1] as f32 / 65536.0)
                            * frame.scale,
                    scale: frame.scale,
                    position: *position,
                    resource: *resource,
                    phase: *phase,
                });
            }
        }
        None
    }

    pub(in crate::hotseat_match) fn emitted_sprites(
        &self,
    ) -> impl Iterator<Item = SceneSprite> + '_ {
        self.frame.into_iter().flat_map(move |frame| {
            self.commands.iter().filter_map(move |command| {
                if let Command::Emission {
                    position,
                    subpixel,
                    resource,
                    phase,
                    ..
                } = command
                {
                    Some(SceneSprite {
                        origin: frame.origin
                            + ui::vec2(subpixel[0] as f32 / 65536.0, subpixel[1] as f32 / 65536.0)
                                * frame.scale,
                        scale: frame.scale,
                        position: *position,
                        resource: *resource,
                        phase: *phase,
                    })
                } else {
                    None
                }
            })
        })
    }
}
