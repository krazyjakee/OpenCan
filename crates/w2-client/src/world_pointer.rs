//! What the match canvas tells gameplay input about the pointer. The canvas
//! publishes it while painting; the next frame's input routing reads it.
use w2_ui as ui;

const ID: &str = "match-world-pointer";
/// The mouse play switches the desktop hands the match canvas each frame.
const PLAY_ID: &str = "match-mouse-play";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldPointer {
    frame: u64,
    /// The pointer is over the battlefield.
    pub over_world: bool,
    /// A left click picks a map target, so it must not fire.
    pub map_target: bool,
    /// Aim steps from the live aim to the pointer while the crosshair is up;
    /// positive aims up.
    pub aim_steps: Option<i32>,
}

impl WorldPointer {
    pub fn new(over_world: bool, map_target: bool, aim_steps: Option<i32>) -> Self {
        Self {
            frame: 0,
            over_world,
            map_target,
            aim_steps,
        }
    }

    pub fn publish(mut self, ctx: &ui::Context) {
        self.frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|data| data.insert_temp(ui::Id::new(ID), self));
    }

    /// The last frame's hint, or `None` when no match canvas painted then.
    pub fn latest(ctx: &ui::Context) -> Option<Self> {
        let now = ctx.cumulative_frame_nr();
        ctx.data(|data| data.get_temp::<Self>(ui::Id::new(ID)))
            .filter(|hint| now.saturating_sub(hint.frame) <= 1)
    }
}

/// Whether the match canvas may move the camera at the screen edges.
pub fn set_edge_pan(ctx: &ui::Context, enabled: bool) {
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(PLAY_ID), enabled));
}

pub fn edge_pan(ctx: &ui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(ui::Id::new(PLAY_ID)))
        .unwrap_or(false)
}

/// The aim word (0 straight down, 0x8000 level, 0x10000 straight up) that
/// points from `from` at `to`, in world pixels with y growing downwards. The
/// worm only aims ahead, so a point behind it gives the mirrored elevation.
pub fn aim_word(from: [f32; 2], to: [f32; 2]) -> i32 {
    let dx = (to[0] - from[0]).abs();
    let dy = to[1] - from[1];
    let angle = dx.atan2(dy);
    ((angle / std::f32::consts::PI) * 65536.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::aim_word;

    #[test]
    fn aim_word_follows_the_pointer_on_either_side() {
        assert_eq!(aim_word([0.0, 0.0], [10.0, 0.0]), 0x8000);
        assert_eq!(aim_word([0.0, 0.0], [-10.0, 0.0]), 0x8000);
        assert_eq!(aim_word([0.0, 0.0], [0.0, -10.0]), 0x10000);
        assert_eq!(aim_word([0.0, 0.0], [0.0, 10.0]), 0);
        assert_eq!(aim_word([0.0, 0.0], [10.0, -10.0]), 0xc000);
        assert_eq!(aim_word([0.0, 0.0], [-10.0, -10.0]), 0xc000);
    }
}
