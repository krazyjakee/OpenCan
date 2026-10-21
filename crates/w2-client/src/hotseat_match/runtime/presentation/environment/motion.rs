//! The scene entity's retained visual motion, separate from match authority.
//!
//! Cached `45b1b0` advances these words on events `3ea`, `3ed`, and `42c`.
//! Drawing borrows them. The caller supplies the original event order; neither
//! a draw call nor a camera change advances this state.

use w2_sim::fixed_word::fixed_mul;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneMotion {
    pub(super) current_wind: i32,
    target_wind: i32,
    pub(super) base_visits: u32,
    pub(super) surface_phase: u32,
    pub(super) drift_phase: i32,
    pub(super) wind_visibility: i32,
}

///The wind gauge borrows these presentation words; it owns no envelope,
///clock or random stream. This snapshot is excluded from canonical rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WindSceneSnapshot {
    pub current_wind: i32,
    pub wind_visibility: i32,
    pub drift_phase: i32,
}

impl SceneMotion {
    pub(in crate::hotseat_match) fn wind_snapshot(self) -> WindSceneSnapshot {
        WindSceneSnapshot {
            current_wind: self.current_wind,
            wind_visibility: self.wind_visibility,
            drift_phase: self.drift_phase,
        }
    }
    /// The real `42c` force notification, using the same committed force word
    /// that the normal movement owner accepted. It consumes no random stream.
    pub(in crate::hotseat_match) fn wind_changed(&mut self, force_x: i32) {
        self.target_wind = force_x;
    }

    /// The scene entity's `3ea` visit, after its base entity visit. This is not
    /// interpolation at render cadence, and it does not write physical wind.
    pub(in crate::hotseat_match) fn accepted_work_visit(&mut self) {
        let difference = self.target_wind.wrapping_sub(self.current_wind);
        if difference.wrapping_abs() < 0x147 {
            self.current_wind = self.target_wind;
        } else if self.target_wind <= self.current_wind {
            self.current_wind = self.current_wind.wrapping_sub(0x147);
        } else {
            self.current_wind = self.current_wind.wrapping_add(0x147);
        }
    }

    /// The phase prefix of `3ed`, after the wind envelope and before the
    /// optional-detail update. Ordinary match work may be paused by its menu.
    pub(in crate::hotseat_match) fn begin_base_visit(&mut self, wind_setting_nonzero: bool) {
        //45be40 uses the larger of the fixed minimum and the signed fixed
        //product with0x1999. It is not a constant-rate fade.
        let target: i32 = if wind_setting_nonzero { 65536 } else { 0 };
        let difference = target.wrapping_sub(self.wind_visibility);
        let step = fixed_mul(difference, 0x1999).wrapping_abs().max(0x7ae);
        self.wind_visibility = if difference.wrapping_abs() <= step {
            target
        } else if target < self.wind_visibility {
            self.wind_visibility.wrapping_sub(step)
        } else {
            self.wind_visibility.wrapping_add(step)
        };
        self.surface_phase = self.surface_phase.wrapping_add(0x7ae) & 0xffff;
    }

    /// The `3ed` suffix, after the optional-detail update and its private RNG.
    pub(in crate::hotseat_match) fn finish_base_visit(&mut self) {
        self.drift_phase = self
            .drift_phase
            .wrapping_add(self.current_wind.wrapping_abs() / 3)
            .wrapping_add(0x51e);
        self.base_visits = self.base_visits.wrapping_add(1);
    }
}
