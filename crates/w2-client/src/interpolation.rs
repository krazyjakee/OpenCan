//! Presentation-only history. Source animation is read from the current session.
//!
//! Positions are converted from signed 16.16 only at the draw boundary. These
//! samples never return to collision, commands, providers or canonical state.

use w2_sim::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldPosition {
    pub x: f64,
    pub y: f64,
}

/// The same history can interpolate an actor or a caller-owned camera center.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PositionHistory {
    previous: GroundPosition,
    current: GroundPosition,
}

impl PositionHistory {
    pub const fn new(position: GroundPosition) -> Self {
        Self {
            previous: position,
            current: position,
        }
    }

    pub fn commit(&mut self, position: GroundPosition, cut: bool) {
        self.previous = if cut { position } else { self.current };
        self.current = position;
    }

    pub fn snap(&mut self) {
        self.previous = self.current;
    }

    /// Clamp to the last two committed poses, with no extrapolation. Nonfinite
    /// fractions and signed-coordinate wrap snap to the current pose.
    pub fn sample(&self, fraction: f64) -> WorldPosition {
        let dx = i64::from(self.current.x) - i64::from(self.previous.x);
        let dy = i64::from(self.current.y) - i64::from(self.previous.y);
        let fraction = if !fraction.is_finite()
            || dx.abs() > i64::from(i32::MAX)
            || dy.abs() > i64::from(i32::MAX)
        {
            1.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        WorldPosition {
            x: (f64::from(self.previous.x) + dx as f64 * fraction) / 65536.0,
            y: (f64::from(self.previous.y) + dy as f64 * fraction) / 65536.0,
        }
    }

    /// The same sample between the two poses as sprites place them, on the
    /// source pixel grid (`>> 16`). A painted sprite then moves from one
    /// placed pixel to the next and never back, and is exact at fraction 1.
    pub fn sample_placed(&self, fraction: f64) -> WorldPosition {
        Self {
            previous: placed(self.previous),
            current: placed(self.current),
        }
        .sample(fraction)
    }
}

/// The pixel a sprite at this 16.16 position is placed on (`>> 16`).
pub fn placed(position: GroundPosition) -> GroundPosition {
    GroundPosition::new(position.x & !0xffff, position.y & !0xffff)
}
