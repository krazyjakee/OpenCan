//! What the match canvas tells gameplay input about the pointer. The canvas
//! publishes it while painting; the next frame's input routing reads it.
use w2_ui as ui;

const ID: &str = "match-world-pointer";
/// The mouse play switches the desktop hands the match canvas each frame.
const PLAY_ID: &str = "match-mouse-play";
const SHOW_ID: &str = "match-show-pointer";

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
    /// The way the worm must walk to face the pointer, once the pointer is
    /// well behind it: -1 left, 1 right, 0 when it already faces it.
    pub turn: i8,
    /// The player may still choose another worm this turn. Aiming or walking
    /// would commit to this one, so the pointer waits to be told to take it.
    pub worm_choice: bool,
    /// The turn's worm hangs on the Ninja Rope, where aim climbs instead.
    pub on_rope: bool,
}

impl WorldPointer {
    pub fn new(over_world: bool, map_target: bool, aim_steps: Option<i32>, turn: i8) -> Self {
        Self {
            frame: 0,
            over_world,
            map_target,
            aim_steps,
            turn,
            worm_choice: false,
            on_rope: false,
        }
    }

    pub fn with_worm_choice(mut self, worm_choice: bool) -> Self {
        self.worm_choice = worm_choice;
        self
    }

    pub fn with_on_rope(mut self, on_rope: bool) -> Self {
        self.on_rope = on_rope;
        self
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

/// Whether the match canvas draws the game's pointer over the battlefield.
/// The original hides the system pointer there and draws none, so classic
/// controls leave this off.
pub fn set_show_pointer(ctx: &ui::Context, enabled: bool) {
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(SHOW_ID), enabled));
}

pub fn show_pointer(ctx: &ui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(ui::Id::new(SHOW_ID)))
        .unwrap_or(false)
}

/// How far, in world pixels, the pointer must be behind the worm to turn it,
/// so a pointer straight above or below does not flip it back and forth.
pub const TURN_MARGIN: f32 = 8.0;

/// The walk direction that turns a worm facing `facing` (-1 left, 1 right)
/// towards a pointer `dx` world pixels to its right; 0 when no turn is due.
pub fn turn_towards(facing: i8, dx: f32) -> i8 {
    if dx * f32::from(facing) < -TURN_MARGIN {
        -facing
    } else {
        0
    }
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

    #[test]
    fn the_worm_turns_only_once_the_pointer_is_well_behind_it() {
        use super::turn_towards;
        assert_eq!(turn_towards(1, -20.0), -1);
        assert_eq!(turn_towards(-1, 20.0), 1);
        assert_eq!(turn_towards(1, -4.0), 0);
        assert_eq!(turn_towards(1, 20.0), 0);
        assert_eq!(turn_towards(-1, -20.0), 0);
    }
}
