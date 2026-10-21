//! Recovered core-controller environmental requests.
//!
//! These are retained controller words, not another movement environment or
//! clock. The match stages them alongside its existing movement owner.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentRules {
    /// Controller80/84, signed 16.16 water positions.
    pub water_start: i32,
    pub water_target: i32,
    /// Controller88, initialized to -1; zero begins a request.
    pub water_progress: i32,
    /// Controller8c, full request word. No seconds interpretation is implied.
    pub water_coefficient: u32,
    /// Controller90/94. Their progression is distinct from water interpolation.
    pub environmental_progress: i32,
    pub environmental_value: u32,
}

impl EnvironmentRules {
    pub const WORDS: usize = 6;

    /// Core426430 samples the authoritative integer waterline once at setup.
    pub const fn new(waterline: i32) -> Self {
        let fixed = waterline.wrapping_shl(16);
        Self {
            water_start: fixed,
            water_target: fixed,
            water_progress: -1,
            water_coefficient: 0,
            environmental_progress: -1,
            environmental_value: 0,
        }
    }

    /// Core428650 request430. Subtraction and scaling wrap at DWORD width;
    /// the signed clamp applies AFTER scaling, not to the pixel subtraction.
    /// The caller subsequently invokes the existing45cce0 pending-word setter.
    pub fn request_water(&mut self, waterline: i32, amount: u32, coefficient: u32) {
        self.water_coefficient = coefficient;
        self.water_start = waterline.wrapping_shl(16);
        let target = (waterline as u32).wrapping_sub(amount).wrapping_shl(16) as i32;
        self.water_target = target.max(0);
        self.water_progress = 0;
    }

    /// Core428650 request431: restart its own progress and retain the full word.
    pub fn request_environment(&mut self, value: u32) {
        self.environmental_progress = 0;
        self.environmental_value = value;
    }

    /// Fixed semantic order for the common canonical/replay projection.
    pub const fn words(self) -> [u32; Self::WORDS] {
        [
            self.water_start as u32,
            self.water_target as u32,
            self.water_progress as u32,
            self.water_coefficient,
            self.environmental_progress as u32,
            self.environmental_value,
        ]
    }
}

#[cfg(test)]
mod tests;

mod sudden_death;
pub use sudden_death::{
    RoundEligibility, SettledEnvironmentStep, SuddenDeathHost, SuddenDeathRules,
};

mod progression;
pub use progression::{EnvelopeOutput, EnvelopeState, EnvironmentProgressHost, WaterBounds};

mod wind;
pub use wind::{WindHost, select_wind};

mod health_bars;
pub use health_bars::{HealthBarError, TeamHealthBars};
