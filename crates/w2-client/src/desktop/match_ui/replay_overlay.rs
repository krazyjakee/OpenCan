//!428650 base-event envelope and428220 screen-space TV frame. Replay mode
//!belongs to66; this state owns only the original10c visual word, no clock.
//!4496e0 row79 binds602/replay.spr/flags0/group1.428220 admits602 first,
//!then9..12,then13. Its caller-supplied9dd8 phase retains signed low32 math.
//!The normal root merges these admissions before the original shared sort;
//!the isolated painting adapter claims no larger pointer-array permutation.
use super::resources::{MatchUiArt, REPLAY_ANIMATION, REPLAY_BORDERS, REPLAY_HIGHLIGHT};
use w2_ui::{self as ui, Color32, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReplayOverlay {
    active: bool,
    visibility: i32,
}

#[derive(Clone)]
struct CachedBorder {
    digest: [u8; 32],
    frame: u16,
    palette_key: i32,
    texture: ui::TextureHandle,
    /// Last host frame whose shapes sample this texture. Queued replacements
    /// apply before rendering, so only an unpainted texture is recoloured.
    painted: u64,
}

///One428220 pointer in its original admission order. The normal host merges
///these with the root's other packets before the shared original permutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReplaySubmission {
    pub(crate) order: u32,
    pub(crate) position: [i32; 2],
    pub(crate) resource: u32,
    pub(crate) phase: u32,
}

/// The original draws the TV frame on its 640x480 screen; the match fills
/// the viewport, so the frame does too. Border strips stretch with it, while
/// the indicator and highlight keep their shape and their corner.
fn screen_rect(viewport: Rect, source: Rect, border: bool) -> Rect {
    let stretch = ui::vec2(viewport.width() / 640.0, viewport.height() / 480.0);
    if border {
        return Rect::from_min_size(
            viewport.min + source.min.to_vec2() * stretch,
            source.size() * stretch,
        );
    }
    let scale = stretch.x.min(stretch.y);
    let centre = source.center();
    let x = if centre.x < 320.0 {
        viewport.left() + centre.x * scale
    } else {
        viewport.right() - (640.0 - centre.x) * scale
    };
    let y = if centre.y < 240.0 {
        viewport.top() + centre.y * scale
    } else {
        viewport.bottom() - (480.0 - centre.y) * scale
    };
    Rect::from_center_size(ui::pos2(x, y), source.size() * scale)
}

impl ReplayOverlay {
    pub(crate) fn visibility(self) -> i32 {
        self.visibility
    }

    pub(crate) fn active(self) -> bool {
        self.active
    }
    pub(crate) fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    ///Exactly one visit from the existing presentation base-event owner.
    ///Activation snaps in; deactivation subtracts0xccc then snaps at0x1999.
    ///No drawing call, accepted gameplay command or elapsed timer changes it.
    pub(crate) fn base_visit(&mut self) {
        let target: i32 = if self.active { 65536 } else { 0 };
        if target.wrapping_sub(self.visibility).wrapping_abs() > 0x1999 {
            if self.visibility < target {
                self.visibility = target;
            }
            if self.visibility > target {
                self.visibility = self.visibility.wrapping_sub(0xccc);
            }
        } else {
            self.visibility = target;
        }
    }

    fn offsets(self) -> [[i32; 2]; 4] {
        let hidden = 65536i32.wrapping_sub(self.visibility);
        let low = hidden.wrapping_mul(-80);
        let high = hidden.wrapping_mul(80);
        [[0, low], [0, high], [low, 0], [high, 0]]
    }

    fn highlight_offset(self) -> [i32; 2] {
        let hidden = 65536i32.wrapping_sub(self.visibility);
        [
            hidden.wrapping_mul(120).wrapping_add(48 * 65536),
            hidden.wrapping_mul(-120).wrapping_sub(32 * 65536),
        ]
    }

    pub(crate) fn submissions(
        self,
        source_extent: [i32; 2],
        outer_counter: u32,
    ) -> Vec<ReplaySubmission> {
        if self.visibility == 0 {
            return Vec::new();
        }
        let translation = self.visibility.wrapping_sub(65536).wrapping_mul(110);
        let position = source_extent.map(|extent| {
            translation.wrapping_add(110_i32.wrapping_sub(extent).wrapping_shl(16) / 2)
        });
        //428288/428291:low32 SHL before signed IDIV, not a widened product.
        let phase = ((outer_counter.wrapping_shl(16) as i32) / 25) as u32;
        let mut packets = Vec::with_capacity(6);
        packets.push(ReplaySubmission {
            order: (-2_i32) as u32,
            position,
            resource: REPLAY_ANIMATION.0,
            phase,
        });
        packets.extend(self.offsets().into_iter().zip(REPLAY_BORDERS).map(
            |(position, (resource, _))| ReplaySubmission {
                order: u32::MAX,
                position,
                resource,
                phase: 0,
            },
        ));
        packets.push(ReplaySubmission {
            order: (-2_i32) as u32,
            position: self.highlight_offset(),
            resource: REPLAY_HIGHLIGHT.0,
            phase: 0,
        });
        packets
    }

    ///The normal common queue validates every packet before publishing any
    ///paint. Missing optional art stays a named diagnostic, not substitute art.
    pub(crate) fn validate_submission(
        art: &MatchUiArt,
        packet: ReplaySubmission,
    ) -> Result<(), String> {
        Self::sprite_for(art, packet).map(|_| ())
    }

    fn sprite_for(
        art: &MatchUiArt,
        packet: ReplaySubmission,
    ) -> Result<Option<(&crate::sprite_preview::SpritePreview, [u8; 32])>, String> {
        if packet.resource == REPLAY_ANIMATION.0 {
            art.replay_animation(packet.phase)
        } else {
            let index = REPLAY_BORDERS
                .into_iter()
                .chain([REPLAY_HIGHLIGHT])
                .position(|(resource, _)| resource == packet.resource)
                .ok_or("The replay packet has no checked resource registration.")?;
            Ok(art.replay_border(index))
        }
    }

    ///Every admitted pixel belongs to this resource's proved group1. The
    ///caller supplies its actual palette key/transform; no RGB classification,
    ///opacity change or per-fade texture-cache identity is introduced here.
    pub(crate) fn paint_submission_with_colours(
        ui: &ui::Ui,
        viewport: Rect,
        art: &MatchUiArt,
        packet: ReplaySubmission,
        palette_key: i32,
        map_colour: impl Fn([u8; 3]) -> [u8; 3],
    ) -> Result<(), String> {
        if !viewport.is_positive() {
            return Ok(());
        }
        let sprite = Self::sprite_for(art, packet)?;
        if let Some((sprite, digest)) = sprite {
            Self::paint_sprite(
                ui,
                viewport,
                sprite,
                digest,
                packet,
                palette_key,
                map_colour,
            );
        }
        Ok(())
    }

    fn paint_sprite(
        ui: &ui::Ui,
        viewport: Rect,
        sprite: &crate::sprite_preview::SpritePreview,
        digest: [u8; 32],
        packet: ReplaySubmission,
        palette_key: i32,
        map_colour: impl Fn([u8; 3]) -> [u8; 3],
    ) {
        let ReplaySubmission {
            resource,
            position: [x, y],
            ..
        } = packet;
        let painter = ui
            .painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect()));
        let key = ui::Id::new(("round67-original-replay-border", resource));
        let host_frame = ui.ctx().cumulative_frame_nr();
        let cached = ui.ctx().data(|data| data.get_temp::<CachedBorder>(key));
        let texture = if let Some(cached) = cached.as_ref().filter(|cached| {
            cached.digest == digest
                && cached.frame == sprite.info.index
                && cached.palette_key == palette_key
        }) {
            if cached.painted != host_frame {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        key,
                        CachedBorder {
                            painted: host_frame,
                            ..cached.clone()
                        },
                    )
                });
            }
            cached.texture.clone()
        } else {
            let mut rgba = Vec::with_capacity(sprite.image.rgba.len());
            for pixel in sprite.image.rgba.as_chunks::<4>().0 {
                if pixel[3] == 0 {
                    rgba.extend_from_slice(&[0; 4]);
                } else {
                    let [r, g, b] = map_colour([pixel[0], pixel[1], pixel[2]]);
                    rgba.extend_from_slice(&[r, g, b, pixel[3]]);
                }
            }
            let image = ui::ColorImage::from_rgba_unmultiplied(
                [
                    usize::from(sprite.image.width),
                    usize::from(sprite.image.height),
                ],
                &rgba,
            );
            // A fade changes only the palette key. Recolour the same allocation
            // unless this frame already drew it.
            let texture = match cached.filter(|cached| {
                cached.painted != host_frame && cached.texture.size() == image.size
            }) {
                Some(mut cached) => {
                    cached.texture.set(image, ui::TextureOptions::NEAREST);
                    cached.texture
                }
                None => ui.ctx().load_texture(
                    format!("original-tv-border-{resource}"),
                    image,
                    ui::TextureOptions::NEAREST,
                ),
            };
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    key,
                    CachedBorder {
                        digest,
                        frame: sprite.info.index,
                        palette_key,
                        texture: texture.clone(),
                        painted: host_frame,
                    },
                )
            });
            texture
        };
        let source = ui::Rect::from_min_size(
            ui::pos2(
                (320 + (x >> 16).wrapping_sub(sprite.info.offset_x)) as f32,
                (240 + (y >> 16).wrapping_sub(sprite.info.offset_y)) as f32,
            ),
            texture.size_vec2(),
        );
        let border = REPLAY_BORDERS.iter().any(|(id, _)| *id == resource);
        painter.image(
            texture.id(),
            screen_rect(viewport, source, border),
            Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    pub(crate) fn describe(self, ui: &ui::Ui, viewport: Rect, art: &MatchUiArt, animated: bool) {
        if self.visibility == 0 || !viewport.is_positive() {
            return;
        }
        let response = ui.interact(
            viewport,
            ui.id().with("round67-original-replay-frame"),
            ui::Sense::hover(),
        );
        response.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Action replay frame")
        });
        let mut description = if animated {
            "TV frame and animated replay indicator."
        } else {
            "TV frame and replay indicator."
        }
        .to_owned();
        for index in 0..5 {
            if let Some(reason) = art.replay_border_diagnostic(index) {
                description.push(' ');
                description.push_str(reason);
            }
        }
        if let Some(reason) = art.replay_animation_diagnostic() {
            description.push(' ');
            description.push_str(reason);
        }
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label("Action replay frame");
            node.set_description(description.clone());
        });
        response.on_hover_text(description);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tv_frame_spans_the_whole_match_viewport() {
        let viewport = Rect::from_min_size(ui::pos2(0.0, 0.0), ui::vec2(1280.0, 800.0));
        // A full-height left border strip covers the left edge, top to bottom.
        let left = screen_rect(
            viewport,
            Rect::from_min_size(ui::pos2(0.0, 0.0), ui::vec2(40.0, 480.0)),
            true,
        );
        assert_eq!(left.min, viewport.min);
        assert_eq!(left.height(), viewport.height());
        let bottom = screen_rect(
            viewport,
            Rect::from_min_size(ui::pos2(0.0, 440.0), ui::vec2(640.0, 40.0)),
            true,
        );
        assert_eq!(bottom.max, viewport.max);
        // The indicator keeps its square shape and its top-left corner.
        let indicator = screen_rect(
            viewport,
            Rect::from_min_size(ui::pos2(30.0, 30.0), ui::vec2(50.0, 50.0)),
            false,
        );
        assert!((indicator.width() - indicator.height()).abs() < 1e-3);
        assert!((indicator.center().x - indicator.center().y).abs() < 1e-3);
        // The highlight stays as far from the top-right corner, scaled.
        let highlight = screen_rect(
            viewport,
            Rect::from_min_size(ui::pos2(500.0, 10.0), ui::vec2(100.0, 80.0)),
            false,
        );
        let scale = 800.0 / 480.0;
        assert!((viewport.right() - highlight.center().x - 90.0 * scale).abs() < 1e-3);
    }
}
