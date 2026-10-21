use super::EnvironmentRules;
use crate::fixed_word::fixed_mul;

/// Existing shared world bounds, borrowed at the water update point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterBounds {
    pub left_fixed: i32,
    pub top_fixed: i32,
}

/// Controller11c and shared3128. No audio handles or clock live here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvelopeState {
    pub gain: i32,
    pub triangle: i32,
}
impl EnvelopeState {
    ///4269d0 initializes controller11c to0;4403e0 initializes shared3128 to0.
    /// An explicit gain also supports restoration and selected original probes.
    pub const fn new(gain: i32) -> Self {
        Self { gain, triangle: 0 }
    }
    pub const fn words(self) -> [u32; 2] {
        [self.gain as u32, self.triangle as u32]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvelopeOutput {
    pub triangle: i32,
    pub target_gain: i32,
    pub gain: i32,
    /// Shared9dd0, consumed by the existing camera; not a physical impulse.
    pub shake_x: i32,
}

/// Neutral operations on the one staged normal owner. Row removal follows
/// each one-pixel decrement BEFORE registry publication/bounds/progress/pending.
/// Audio commands are retained provisionally and delivered only after commit.
pub trait EnvironmentProgressHost {
    type Error;
    fn invalid_progress_divisor(&mut self, value: u32) -> Self::Error;
    fn waterline(&self) -> i32;
    fn world_bounds(&self) -> WaterBounds;
    /// Set shared27c first, then existing417330(new_waterline) on same terrain.
    fn lower_waterline_one(&mut self, new_waterline: i32) -> Result<(), Self::Error>;
    /// Registry virtual24, even when this active visit lowered no pixel.
    fn publish_waterline(&mut self) -> Result<(), Self::Error>;
    fn publish_lower_bound(&mut self, lower_fixed: i32, removal_y: i32) -> Result<(), Self::Error>;
    fn refresh_action_pending(&mut self) -> Result<(), Self::Error>;
    /// Original10003/10004 loops: gain!=0 starts/updates each retained handle;
    /// zero ends both. Original gain word and loop flags must reach the normal
    /// presentation producer; no simulated handle or audio RNG is introduced.
    fn publish_envelope(&mut self, output: EnvelopeOutput) -> Result<(), Self::Error>;
}

fn progress_step(value: u32) -> Option<i32> {
    // LEA*5, LEA*5, ADD self, then signed IDIV. Multiplication wraps BEFORE
    // signed interpretation; zero is an original divide trap, not duration0.
    let divisor = value.wrapping_mul(50) as i32;
    (divisor != 0).then(|| 0x10000 / divisor)
}

impl EnvironmentRules {
    /// Actual428540, after children/core roster updates and BEFORE426c80.
    pub fn advance_water<H: EnvironmentProgressHost>(
        &mut self,
        host: &mut H,
    ) -> Result<(), H::Error> {
        if self.water_progress < 0 {
            return Ok(());
        }
        let Some(step) = progress_step(self.water_coefficient) else {
            return Err(host.invalid_progress_divisor(self.water_coefficient));
        };
        let current = host.waterline();
        let interpolated = self.water_start.wrapping_add(fixed_mul(
            self.water_target.wrapping_sub(self.water_start),
            self.water_progress,
        )) >> 16;
        let mut water = current;
        while water > interpolated {
            water = water.wrapping_sub(1);
            host.lower_waterline_one(water)?;
        }
        host.publish_waterline()?;
        let bounds = host.world_bounds();
        let mut lower = water.wrapping_add(0xa0).wrapping_shl(16);
        if (lower.wrapping_sub(bounds.top_fixed) & (0xffff0000_u32 as i32)) < 0x1e00000 {
            //4285ed reads9dc0 (LEFT), not9dc8. Preserve this original choice.
            lower = bounds.left_fixed.wrapping_add(0x1e00000);
        }
        host.publish_lower_bound(lower, (lower >> 16).wrapping_add(0x28))?;
        self.water_progress = self.water_progress.wrapping_add(step);
        if self.water_progress >= 0x10000 {
            self.water_progress = -1;
        }
        host.refresh_action_pending()
    }

    /// Actual426c80: triangle/envelope/audio/camera state, NOT a guessed health
    /// decrement. Original pending refresh happens on every active visit.
    pub fn advance_envelope<H: EnvironmentProgressHost>(
        &mut self,
        envelope: &mut EnvelopeState,
        host: &mut H,
    ) -> Result<EnvelopeOutput, H::Error> {
        let mut target = 0;
        if self.environmental_progress >= 0 {
            let Some(step) = progress_step(self.environmental_value) else {
                return Err(host.invalid_progress_divisor(self.environmental_value));
            };
            host.refresh_action_pending()?;
            let progress = self.environmental_progress;
            envelope.triangle = if progress < 0x8000 {
                progress.wrapping_mul(2)
            } else {
                0x10000_i32.wrapping_sub(progress).wrapping_mul(2)
            };
            target = envelope.triangle.wrapping_add(0x3333);
            self.environmental_progress = progress.wrapping_add(step);
            if self.environmental_progress >= 0x10000 {
                self.environmental_progress = -1;
            }
        }
        // TWO comparisons, not an else-if and not a saturating move-toward:
        // an upward overshoot is undone by the following downward comparison.
        if envelope.gain < target {
            envelope.gain = envelope.gain.wrapping_add(0xccc);
        }
        if envelope.gain > target {
            envelope.gain = envelope.gain.wrapping_sub(0xccc);
        }
        envelope.gain = envelope.gain.clamp(0, 0x10000);
        let output = EnvelopeOutput {
            triangle: envelope.triangle,
            target_gain: target,
            gain: envelope.gain,
            shake_x: envelope.gain.wrapping_shl(3),
        };
        host.publish_envelope(output)?;
        Ok(output)
    }
}

#[cfg(test)]
mod tests;
