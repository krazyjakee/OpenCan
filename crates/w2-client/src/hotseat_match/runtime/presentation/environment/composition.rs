//! Selected `45ab20` caller composition, before its graphics receiver.
//! All coordinates/flags retain their original words. Pixel color, clipping,
//! mixed-depth projection, sort and plain repetition belong to that receiver.

use super::layers::{LayerCall, layer_calls};

///Complete410100 returns the signed wrapping difference of the order words.
///This defines comparisons, not an invented stable ordering of equal keys.
pub(super) fn compare_orders(left: u32, right: u32) -> core::cmp::Ordering {
    (left as i32).wrapping_sub(right as i32).cmp(&0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SceneColor {
    ///Index into the retained shared table read by `45bf40`, not an IMG
    ///palette index or a known RGB value. Actual callers use8 and10.
    Lookup(u32),
    Gradient(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegionCall {
    pub(super) order: i32,
    pub(super) bounds: [i32; 4],
    pub(super) depth: i32,
    pub(super) color: SceneColor,
}

impl RegionCall {
    ///`45cd80` forwards to the complete cached `40ef00` tag0 writer.
    ///The caller resolves the shared/device color; an index is never used
    ///as an RGB word. All five coordinate/depth words are snapped here.
    pub(super) fn packet(self, resolved_color: u32) -> [u32; 8] {
        let [left, top, right, bottom] = self.bounds;
        let snap = |word: i32| word as u32 & 0xffff_0000;
        [
            0,
            self.order as u32,
            resolved_color,
            snap(left),
            snap(top),
            snap(right),
            snap(bottom),
            snap(self.depth),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SceneDrawInputs {
    pub(super) detail: i32,
    ///Actual shared9dc0/9dc8/9dc4 fixed words, not a new world-bounds owner.
    pub(super) world: [i32; 3],
    pub(super) waterline: i32,
    pub(super) scene_position: [i32; 2],
    pub(super) surface_phase: u32,
}

pub(super) struct SceneCalls {
    ///Exact45cf00 arguments; the fifth word is integer waterline, not fixed Y.
    pub(super) terrain: [u32; 6],
    pub(super) layers: [Option<LayerCall>; 6],
    ///45cf40(order, y, depth, image); the selected gradient image is borrowed.
    pub(super) gradient_image: Option<[i32; 3]>,
    pub(super) regions: Vec<RegionCall>,
}

impl SceneCalls {
    ///Complete40ed70 stores its Y/depth words without the coordinate snapping
    ///used by tag0/4/9. The selected image handle is supplied by the caller.
    pub(super) fn gradient_packet(&self, image: u32) -> Option<[u32; 5]> {
        self.gradient_image
            .map(|[order, y, depth]| [8, order as u32, y as u32, depth as u32, image])
    }
}

pub(super) fn compose(
    input: SceneDrawInputs,
    gradient_colors: &[u32],
) -> Result<SceneCalls, String> {
    let SceneDrawInputs {
        detail,
        world: [left, top, right],
        waterline,
        scene_position,
        surface_phase,
    } = input;
    if gradient_colors.is_empty() || gradient_colors.len() > 20 {
        return Err(
            "The prepared scene gradient requires one to twenty retained colors.".to_owned(),
        );
    }
    let fixed = |pixels: i32| pixels.wrapping_shl(16);
    //At most20 bands +upper background +water cap +two fill regions.
    let mut regions = Vec::with_capacity(24);
    let mut region = |order, bounds, color| {
        regions.push(RegionCall {
            order,
            bounds,
            depth: 0,
            color,
        })
    };
    let first = SceneColor::Gradient(gradient_colors[0]);
    let gradient_image = if detail >= 3 {
        region(0x16fc18, [left, top, right, fixed(-240)], first);
        Some([0x170000, fixed(-256), fixed(4)])
    } else if detail >= 2 {
        let step = 916 / gradient_colors.len() as i32;
        let mut y = -256;
        for &color in gradient_colors {
            region(
                0x170000,
                [left, fixed(y), right, fixed(y + step)],
                SceneColor::Gradient(color),
            );
            y += step;
        }
        region(0x170001, [left, top, right, fixed(-256)], first);
        None
    } else {
        region(0x170000, [left, top, 0, fixed(700)], SceneColor::Lookup(8));
        region(
            0x170000,
            [fixed(1920), top, right, fixed(700)],
            SceneColor::Lookup(8),
        );
        region(0x170000, [0, top, fixed(1920), 0], SceneColor::Lookup(8));
        None
    };
    if detail >= 2 {
        region(
            0x160004,
            [
                left,
                fixed(waterline.wrapping_sub(44)),
                right,
                fixed(waterline),
            ],
            SceneColor::Lookup(10),
        );
    }
    if detail == 0 {
        region(
            0x130000,
            [
                left,
                fixed(waterline.wrapping_sub(4)),
                right,
                fixed(waterline.wrapping_add(860)),
            ],
            SceneColor::Lookup(10),
        );
    } else {
        region(
            0x20001,
            [
                left,
                fixed(waterline.wrapping_sub(4)),
                right,
                fixed(waterline.wrapping_add(40)),
            ],
            SceneColor::Lookup(10),
        );
        region(
            0x130000,
            [
                left,
                fixed(waterline.wrapping_add(40)),
                right,
                fixed(waterline.wrapping_add(860)),
            ],
            SceneColor::Lookup(10),
        );
    }
    Ok(SceneCalls {
        terrain: [
            0x140000,
            scene_position[0] as u32,
            scene_position[1] as u32,
            0,
            waterline as u32,
            if detail >= 2 { 1 } else { 0x400001 },
        ],
        layers: layer_calls(detail, waterline, surface_phase),
        gradient_image,
        regions,
    })
}
