//! Original446803..4468ed Nuclear envelope on a temporary draw camera.
//!
//! The ordinary constructor leaves9dd4 at zero;426c80 publishes only9dd0.
//! This is neither a physical impulse nor a retained follow/input-camera write.

use crate::viewer::ViewerCamera;
use w2_sim::{fixed_word::fixed_mul, mobility_tools::constraint::constraint_coefficients};

///Use the same observed9dd8 outer-host word as palette/TV presentation.
///The original SHL/SUB/SHL sequence wraps BEFORE signed division by50;
///42c6d0 consumes that full signed argument rather than a narrowed phase.
fn offset(gain: i32, counter: u32) -> Result<i32, String> {
    let phase = (counter.wrapping_mul(0x70000) as i32) / 50;
    let coefficients = constraint_coefficients(phase);
    Ok(fixed_mul(coefficients.cosine, gain.wrapping_shl(3)))
}

pub(super) fn draw_camera(
    camera: &ViewerCamera,
    gain: i32,
    counter: u32,
    reduced_motion: bool,
) -> Result<ViewerCamera, String> {
    let mut draw = camera.clone();
    if reduced_motion || gain == 0 {
        return Ok(draw);
    }
    let center = camera.source_center();
    let x = ((center.x * 65536.0) as i32).wrapping_add(offset(gain, counter)?);
    //Use the normal host's existing zoom/world-bound clamp exactly once.
    //Reapplying legacy depth fit here would detach bitmap extents at HD sizes.
    draw.center_on(f64::from(x) / 65536.0, center.y);
    Ok(draw)
}
