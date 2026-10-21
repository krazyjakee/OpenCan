//! Map explicit preview placement onto the actual displayed image rectangle.
//!
//! This is presentation input, not an original spawn or contact rule. The
//! adapter supplies its final pixel-aligned draw rectangle and visible clip.

use crate::match_scene::SceneAnchor;
use crate::viewer::{PixelSize, ViewPoint, ViewRect};

/// Pick the source pixel under a visible point, excluding letterbox and edges.
///
/// Rectangles and the pointer share one logical-point coordinate space. Floor
/// selects the containing source pixel; half-open bounds exclude right/bottom
/// edges. Out-of-range anchors reject before narrowing to signed coordinates.
pub fn pick_anchor(
    source: PixelSize,
    image: ViewRect,
    visible: ViewRect,
    pointer: ViewPoint,
) -> Option<SceneAnchor> {
    if !valid_rect(image) || !valid_rect(visible) || !contains(visible, pointer) {
        return None;
    }
    if !contains(image, pointer) {
        return None;
    }
    let x = ((pointer.x - image.left) / image.width * f64::from(source.width())).floor();
    let y = ((pointer.y - image.top) / image.height * f64::from(source.height())).floor();
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || x >= f64::from(source.width())
        || y >= f64::from(source.height())
        || x > f64::from(i16::MAX)
        || y > f64::from(i16::MAX)
    {
        return None;
    }
    Some(SceneAnchor {
        x: x as i16,
        y: y as i16,
    })
}

fn valid_rect(rect: ViewRect) -> bool {
    rect.left.is_finite()
        && rect.top.is_finite()
        && rect.width.is_finite()
        && rect.height.is_finite()
        && rect.width > 0.0
        && rect.height > 0.0
        && (rect.left + rect.width).is_finite()
        && (rect.top + rect.height).is_finite()
}

fn contains(rect: ViewRect, point: ViewPoint) -> bool {
    point.x.is_finite()
        && point.y.is_finite()
        && point.x >= rect.left
        && point.y >= rect.top
        && point.x < rect.left + rect.width
        && point.y < rect.top + rect.height
}
