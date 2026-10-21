//!45b560 borrows the one scene owner's visual words. Painting advances none.
//!Its frame image is the one 45a850 builds from the scene colours.
//!The source-copy rectangles are explicit and bounded; missing art never turns
//!into invented tiles.448bb0 binds styles8/9 to black/white; queued bitmap
//!placement still requires its actual receiver operands.
use super::{layout::MatchLayout, resources::MatchUiArt};
use w2_ui::{self as ui, Color32, Painter, Rect, TextureHandle};

const WIDTH: i32 = 151;
const HEIGHT: i32 = 17;

///An immutable observation, not retained gauge state or another scene clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WindGaugeSnapshot {
    pub(crate) current_wind: i32,
    pub(crate) wind_visibility: i32,
    pub(crate) drift_phase: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stripe {
    right: bool,
    source_x: i32,
    destination_x: i32,
    width: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GaugeGeometry {
    offset: [i32; 2],
    split: i32,
    stripe: Option<Stripe>,
}

impl GaugeGeometry {
    fn observe(snapshot: WindGaugeSnapshot, surface: [i32; 2]) -> Self {
        //45b59c/45b5b8 signed division is AFTER the wrapping16-bit shift.
        let x = surface[0]
            .wrapping_sub(WIDTH)
            .wrapping_sub(18)
            .wrapping_shl(16)
            / 2;
        let y = (surface[1]
            .wrapping_sub(HEIGHT)
            .wrapping_sub(6)
            .wrapping_shl(16)
            / 2)
        .wrapping_add(
            65536i32
                .wrapping_sub(snapshot.wind_visibility)
                .wrapping_shl(5),
        );
        let strength = snapshot.current_wind.wrapping_mul(3).clamp(-65536, 65536);
        //IMUL here narrows BEFORE SAR, not an i64fixed_mul operation.
        let split = ((WIDTH - 4).wrapping_mul(strength) >> 16) / 2 + WIDTH / 2;
        let phase = (snapshot.drift_phase & 0xe000).wrapping_shl(3) >> 16;
        let stripe = if split < WIDTH / 2 - 1 {
            Some(Stripe {
                right: false,
                source_x: phase,
                destination_x: split,
                width: WIDTH / 2 - split - 1,
            })
        } else if split > WIDTH / 2 + 2 {
            Some(Stripe {
                right: true,
                source_x: phase ^ 7,
                destination_x: WIDTH / 2 + 2,
                width: split - WIDTH / 2 - 1,
            })
        } else {
            None
        };
        Self {
            offset: [x, y],
            split,
            stripe,
        }
    }
}

///One pixel of the shared frame image (context +0x200) before the stripe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FramePixel {
    ///Colour 0: the image's transparent index.
    Clear,
    ///45bf40 role 8.
    Background,
    ///45bf40 role 9.
    Highlight,
}

///45a850 builds the frame once after scene colour setup; 45b560 then clears
///its interior and redraws the divider before each stripe. Every operation is
///replayed through the recovered image-slot rasterisers, so the result keeps
///their half-open spans and clipping.
fn frame_pixels() -> [[FramePixel; WIDTH as usize]; HEIGHT as usize] {
    use w2_render::line::{RasterClip, horizontal_span, vertical_span};
    let mut image = [[FramePixel::Clear; WIDTH as usize]; HEIGHT as usize];
    let clip = RasterClip::new(0, 0, WIDTH, HEIGHT).expect("finite gauge image");
    let mut set = |x: i32, y: i32, pixel: FramePixel| {
        if clip.contains(x, y) {
            image[y as usize][x as usize] = pixel;
        }
    };
    let (w, h) = (WIDTH, HEIGHT);
    //45a850: slot 11 fill, slot 9/10 spans, slot 18 pixels.
    for y in 0..h {
        for x in 0..w {
            set(x, y, FramePixel::Background);
        }
    }
    for y in [0, h - 1] {
        horizontal_span(clip, 1, w - 1, y, |x, y| set(x, y, FramePixel::Highlight));
    }
    for x in [0, w - 1, (w - 1) / 2] {
        let top = i32::from(x != (w - 1) / 2);
        vertical_span(clip, x, top, h - 1, |x, y| set(x, y, FramePixel::Highlight));
    }
    for (x, y) in [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)] {
        set(x, y, FramePixel::Highlight);
    }
    for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        set(x, y, FramePixel::Clear);
    }
    //45b560: slot 11 interior fill, then the divider down its full width
    //operand, which the image clip bounds to the gauge height.
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            set(x, y, FramePixel::Background);
        }
    }
    vertical_span(clip, w / 2, 0, w, |x, y| set(x, y, FramePixel::Highlight));
    image
}

#[derive(Clone)]
struct WindTexture {
    digest: [u8; 32],
    palette_key: [i32; 2],
    texture: TextureHandle,
}

pub(super) fn paint_with_colours(
    painter: &Painter,
    layout: MatchLayout,
    snapshot: WindGaugeSnapshot,
    art: &MatchUiArt,
    palette_key: [i32; 2],
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> (Rect, Option<String>) {
    let mapped = |colour: Color32| {
        let [r, g, b] = map_colour([colour.r(), colour.g(), colour.b()]);
        Color32::from_rgb(r, g, b)
    };
    let geometry = GaugeGeometry::observe(snapshot, [640, 480]);
    let scale = layout.source_scale();
    let [x, y] =
        super::compositor::bitmap_prefix_origin([320, 240], geometry.offset, [0, 0, WIDTH, HEIGHT]);
    let rect = Rect::from_min_size(
        layout.bottom_right_source(x as f32, y as f32),
        ui::vec2(WIDTH as f32, HEIGHT as f32) * scale,
    );
    //Complete448bb0 interns style8 black and style9 white. The same
    //45bf40 roles are used by45a850/45b560; source IMG RGB is never tinted.
    //Each run of one role paints as one whole-source-pixel rectangle.
    for (y, row) in frame_pixels().iter().enumerate() {
        let mut x = 0;
        while x < row.len() {
            let pixel = row[x];
            let start = x;
            while x < row.len() && row[x] == pixel {
                x += 1;
            }
            let colour = match pixel {
                FramePixel::Clear => continue,
                FramePixel::Background => super::palette::BACKGROUND,
                FramePixel::Highlight => super::palette::HIGHLIGHT,
            };
            painter.rect_filled(
                Rect::from_min_size(
                    rect.min + ui::vec2(start as f32, y as f32) * scale,
                    ui::vec2((x - start) as f32, 1.0) * scale,
                ),
                0.0,
                mapped(colour),
            );
        }
    }
    let Some(stripe) = geometry.stripe else {
        return (rect, None);
    };
    let Some((image, digest)) = art.wind(stripe.right) else {
        return (
            rect,
            Some(
                art.wind_diagnostic(stripe.right)
                    .unwrap_or("Original wind artwork is unavailable.")
                    .to_owned(),
            ),
        );
    };
    if stripe.source_x < 0
        || stripe.source_x + stripe.width > i32::from(image.width)
        || image.height < 13
    {
        return (rect, Some("Original wind source crop exceeds its prepared extent; no tiling rule is invented.".to_owned()));
    }
    let id = ui::Id::new(("round67-original-wind", stripe.right));
    let previous = painter
        .ctx()
        .data(|data| data.get_temp::<WindTexture>(id))
        .filter(|cached| cached.digest == digest);
    let changed = previous
        .as_ref()
        .is_none_or(|cached| cached.palette_key != palette_key);
    let rgba = if changed {
        let mut rgba = image.rgba.clone();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let [r, g, b] = map_colour([pixel[0], pixel[1], pixel[2]]);
            pixel[..3].copy_from_slice(&[r, g, b]);
        }
        Some(rgba)
    } else {
        None
    };
    let cache = match previous {
        Some(mut cache) => {
            if let Some(rgba) = &rgba {
                cache.texture.set(
                    ui::ColorImage::from_rgba_unmultiplied(
                        [usize::from(image.width), usize::from(image.height)],
                        rgba,
                    ),
                    ui::TextureOptions::NEAREST,
                );
                cache.palette_key = palette_key;
            }
            cache
        }
        None => WindTexture {
            digest,
            palette_key,
            texture: painter.ctx().load_texture(
                format!("original-wind-{}", stripe.right),
                ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    rgba.as_deref().unwrap_or(&image.rgba),
                ),
                ui::TextureOptions::NEAREST,
            ),
        },
    };
    let target = Rect::from_min_size(
        rect.min + ui::vec2(stripe.destination_x as f32, 2.0) * scale,
        ui::vec2(stripe.width as f32, 13.0) * scale,
    );
    painter.image(
        cache.texture.id(),
        target,
        Rect::from_min_max(
            ui::pos2(stripe.source_x as f32 / f32::from(image.width), 0.0),
            ui::pos2(
                (stripe.source_x + stripe.width) as f32 / f32::from(image.width),
                13.0 / f32::from(image.height),
            ),
        ),
        Color32::WHITE,
    );
    painter.ctx().data_mut(|data| data.insert_temp(id, cache));
    for y in [2, 14] {
        painter.rect_filled(
            Rect::from_min_size(
                rect.min + ui::vec2(geometry.split as f32, y as f32) * scale,
                ui::vec2(scale, scale),
            ),
            0.0,
            mapped(super::palette::BACKGROUND),
        );
    }
    (rect, None)
}
