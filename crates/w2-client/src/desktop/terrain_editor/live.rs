//! The modern canvas while the drawing differs from its last complete render.
//! Pixels the edit kept show that render; newly solid pixels take the theme's
//! tiled land texture and newly empty ones are clear. Grass and objects wait
//! for the next complete render. Each frame composes and uploads only the
//! rectangle of drawing bytes that changed since the last.
use super::*;
use crate::StringErr;
use std::sync::mpsc::{Receiver, channel};
use ui::Color32;

const ROW: usize = WIDTH / 8;

type Colors = Result<Arc<[Color32]>, String>;

/// Decoding started on a helper thread, collected when first needed.
enum Pending {
    Loading(Receiver<Colors>),
    Done(Colors),
}

impl Pending {
    fn spawn(work: impl FnOnce() -> Colors + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        match std::thread::Builder::new()
            .name("terrain-live-canvas".to_owned())
            .spawn(move || {
                let _ = sender.send(work());
            }) {
            Ok(_) => Self::Loading(receiver),
            Err(error) => Self::Done(Err(error.to_string())),
        }
    }

    /// Blocks only while the helper is still running.
    fn wait(&mut self) -> Option<Arc<[Color32]>> {
        if let Self::Loading(receiver) = self {
            *self = Self::Done(
                receiver
                    .recv()
                    .unwrap_or_else(|_| Err("The terrain canvas helper stopped.".to_owned())),
            );
        }
        match self {
            Self::Done(Ok(colors)) => Some(Arc::clone(colors)),
            _ => None,
        }
    }
}

/// The last complete render shown, with the drawing and theme behind it.
struct Complete {
    landscape: Arc<[u8]>,
    drawing: Arc<[u8]>,
    theme: String,
    colors: Pending,
}

/// A complete render's colours and the drawing it was made from.
type Base = (Arc<[Color32]>, Arc<[u8]>);

#[derive(Clone)]
struct Layers {
    /// Shown for pixels the edit kept.
    base: Option<Base>,
    /// 256 × 256, tiled from the landscape's origin as generation tiles it.
    soil: Arc<[Color32]>,
}

impl Layers {
    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.soil, &other.soil)
            && match (&self.base, &other.base) {
                (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && Arc::ptr_eq(&a.1, &b.1),
                (None, None) => true,
                _ => false,
            }
    }

    fn compose(&self, drawing: &[u8], [x0, y0, x1, y1]: [usize; 4]) -> ui::ColorImage {
        let mut pixels = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            let row = &drawing[y * ROW..][..ROW];
            let soil = &self.soil[(y & 255) * 256..][..256];
            let base = self.base.as_ref().map(|(colors, reference)| {
                (&colors[y * WIDTH..][..WIDTH], &reference[y * ROW..][..ROW])
            });
            pixels.extend((x0..x1).map(|x| {
                let bit = 1 << (x & 7);
                let solid = row[x / 8] & bit != 0;
                match base {
                    Some((colors, reference)) if (reference[x / 8] & bit != 0) == solid => {
                        colors[x]
                    }
                    _ if solid => soil[x & 255],
                    _ => Color32::TRANSPARENT,
                }
            }));
        }
        ui::ColorImage::new([x1 - x0, y1 - y0], pixels)
    }
}

struct Painted {
    texture: ui::TextureHandle,
    layers: Layers,
    /// The drawing the texture shows.
    shown: Vec<u8>,
}

#[derive(Default)]
pub(super) struct LiveCanvas {
    complete: Option<Complete>,
    /// The current theme's land texture, by theme path.
    soil: Option<(String, Pending)>,
    painted: Option<Painted>,
}

impl DesktopShell {
    /// Remember the complete render on show, and start decoding it and its
    /// theme's land texture so the first stroke rarely waits.
    pub(super) fn note_complete_terrain(&mut self) {
        let Some(document) = self.terrain_panel.editor.document() else {
            return;
        };
        let theme = &document.settings().theme;
        let live = &mut self.terrain_panel.live;
        if live.complete.as_ref().is_some_and(|complete| {
            Arc::ptr_eq(&complete.landscape, document.landscape()) && complete.theme == *theme
        }) {
            return;
        }
        let landscape = Arc::clone(document.landscape());
        let decode = Arc::clone(&landscape);
        live.complete = Some(Complete {
            landscape,
            drawing: Arc::from(document.drawing()),
            theme: theme.clone(),
            colors: Pending::spawn(move || landscape_colors(&decode)),
        });
        soil_for(&mut live.soil, &self.source, theme);
    }

    /// The drawing textured as above, or None without its theme's texture.
    pub(super) fn live_terrain_canvas(
        &mut self,
        ctx: &ui::Context,
    ) -> Option<(ui::TextureId, ui::Vec2)> {
        if ctx.input(|input| input.max_texture_side) < WIDTH {
            return None;
        }
        let options = match self.scene_scaling_mode {
            ScalingMode::Classic => ui::TextureOptions::NEAREST,
            _ => ui::TextureOptions::LINEAR,
        };
        let document = self.terrain_panel.editor.document()?;
        let theme = &document.settings().theme;
        let live = &mut self.terrain_panel.live;
        let soil = soil_for(&mut live.soil, &self.source, theme).wait()?;
        let base = live
            .complete
            .as_mut()
            .filter(|complete| {
                Arc::ptr_eq(&complete.landscape, document.landscape()) && complete.theme == *theme
            })
            .and_then(|complete| {
                let colors = complete.colors.wait()?;
                Some((colors, Arc::clone(&complete.drawing)))
            });
        let layers = Layers { base, soil };
        let drawing = document.drawing();
        match &mut live.painted {
            Some(painted) if painted.layers.same(&layers) => {
                if let Some(rect) = changed(&painted.shown, drawing) {
                    painted.texture.set_partial(
                        [rect[0], rect[1]],
                        layers.compose(drawing, rect),
                        options,
                    );
                    painted.shown.copy_from_slice(drawing);
                }
            }
            painted => {
                let image = layers.compose(drawing, [0, 0, WIDTH, HEIGHT]);
                let texture = match painted.take() {
                    Some(mut previous) => {
                        previous.texture.set(image, options);
                        previous.texture
                    }
                    None => ctx.load_texture("terrain-editor-live", image, options),
                };
                *painted = Some(Painted {
                    texture,
                    layers,
                    shown: drawing.to_vec(),
                });
            }
        }
        let texture = &live.painted.as_ref()?.texture;
        Some((texture.id(), texture.size_vec2()))
    }
}

fn soil_for<'a>(
    slot: &'a mut Option<(String, Pending)>,
    source: &Option<Arc<NativeDirectory>>,
    theme: &str,
) -> &'a mut Pending {
    if slot.as_ref().is_none_or(|(path, _)| path != theme) {
        let source = source.clone();
        let path = theme.to_owned();
        let pending = Pending::spawn(move || {
            let source = source.ok_or_else(|| "Game data is unavailable.".to_owned())?;
            let rgba = crate::terrain_generation::theme_land_texture(source.as_ref(), &path)?;
            Ok(colors(&rgba))
        });
        *slot = Some((theme.to_owned(), pending));
    }
    &mut slot.as_mut().expect("land texture slot was just filled").1
}

fn landscape_colors(landscape: &[u8]) -> Colors {
    let image = crate::preview::decode_preview(landscape, None, 0)
        .string_err()?
        .image
        .ok_or_else(|| "The complete terrain has no colour image.".to_owned())?;
    if usize::from(image.width) != WIDTH || usize::from(image.height) != HEIGHT {
        return Err("The complete terrain is not 1920 × 696.".to_owned());
    }
    Ok(colors(&image.rgba))
}

fn colors(rgba: &[u8]) -> Arc<[Color32]> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect()
}

/// The pixel rectangle `[x0, y0, x1, y1)` covering every differing byte.
fn changed(before: &[u8], after: &[u8]) -> Option<[usize; 4]> {
    let mut rect: Option<[usize; 4]> = None;
    let rows = |drawing| <[u8]>::as_chunks::<ROW>(drawing).0;
    for (y, (a, b)) in rows(before).iter().zip(rows(after)).enumerate() {
        if a == b {
            continue;
        }
        let differs = |(a, b): (&u8, &u8)| a != b;
        let first = a.iter().zip(b).position(differs)?;
        let last = a.iter().zip(b).rposition(differs)?;
        let (x0, x1) = (first * 8, (last + 1) * 8);
        rect = Some(match rect {
            Some([left, top, right, _]) => [left.min(x0), top, right.max(x1), y + 1],
            None => [x0, y, x1, y + 1],
        });
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_bounds_differing_bytes() {
        let before = vec![0u8; MASK_BYTES];
        let mut after = before.clone();
        assert_eq!(changed(&before, &after), None);
        after[3 * ROW + 2] = 1;
        after[7 * ROW + 5] = 0x80;
        assert_eq!(changed(&before, &after), Some([16, 3, 48, 8]));
    }

    #[test]
    fn edits_take_soil_or_clear_and_kept_pixels_keep_the_render() {
        let render = Color32::from_rgb(1, 2, 3);
        let soil = Color32::from_rgb(9, 8, 7);
        let mut reference = vec![0u8; MASK_BYTES];
        reference[0] = 0b0000_0011;
        let layers = Layers {
            base: Some((
                vec![render; WIDTH * HEIGHT].into(),
                Arc::from(reference.as_slice()),
            )),
            soil: vec![soil; 256 * 256].into(),
        };
        let mut drawing = reference.clone();
        // Pixel 0 kept solid, 1 erased, 2 painted, 3 kept empty.
        drawing[0] = 0b0000_0101;
        let image = layers.compose(&drawing, [0, 0, 4, 1]);
        assert_eq!(image.pixels, [render, Color32::TRANSPARENT, soil, render]);
        let plain = Layers {
            base: None,
            soil: layers.soil.clone(),
        };
        assert_eq!(
            plain.compose(&drawing, [0, 0, 4, 1]).pixels,
            [soil, Color32::TRANSPARENT, soil, Color32::TRANSPARENT]
        );
    }
}
