//!4279f0 team-bar fractions, whose interpolation refreshes shared278. Health
//! inputs come from the existing roster; these fractions never damage a worm
//! or decide whether a team lives. Capacity follows the registered team count.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthBarError {
    InvalidDenominator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamHealthBars<const N: usize = 2> {
    ///426430bc begins at the largest initial4159d0 team total and only grows.
    pub maximum: i32,
    pub displayed: [i32; N],
    pub targets: [i32; N],
}

impl<const N: usize> TeamHealthBars<N> {
    pub const WORDS: usize = 1 + N * 2;
    pub fn new(current_team_health: [i32; N]) -> Self {
        Self {
            maximum: current_team_health.into_iter().fold(0, i32::max),
            displayed: [65536; N],
            targets: [65536; N],
        }
    }

    ///Run after the actual child visit and BEFORE water/envelope. The caller
    ///supplies4159d0 current totals and the per-team wrapped sum of415a50
    ///current +415bf0 pending. Existing pending damage is not acknowledged here.
    ///True requests45cce0 even on the final snapping visit.
    pub fn advance(
        &mut self,
        current_team_health: [i32; N],
        current_plus_pending: [i32; N],
    ) -> Result<bool, HealthBarError> {
        let maximum = current_team_health.into_iter().fold(self.maximum, i32::max);
        let mut targets = [0; N];
        //Check every division before changing any retained word. SHL occurs
        //at DWORD width BEFORE the signed IDIV, as427ad2..427ad6 do.
        for (target, total) in targets.iter_mut().zip(current_plus_pending) {
            *target = total
                .wrapping_shl(16)
                .checked_div(maximum)
                .ok_or(HealthBarError::InvalidDenominator)?;
        }
        let mut displayed = self.displayed;
        let mut pending = false;
        for ((shown, target), old) in displayed.iter_mut().zip(targets).zip(self.displayed) {
            let delta = target.wrapping_sub(old);
            pending |= delta != 0;
            *shown = if delta.wrapping_abs() <= 0x28f {
                target
            } else if delta < 0 {
                old.wrapping_sub(0x28f)
            } else {
                old.wrapping_add(0x28f)
            };
        }
        self.maximum = maximum;
        self.displayed = displayed;
        self.targets = targets;
        Ok(pending)
    }
}

impl TeamHealthBars<2> {
    pub const fn words(self) -> [u32; Self::WORDS] {
        [
            self.maximum as u32,
            self.displayed[0] as u32,
            self.displayed[1] as u32,
            self.targets[0] as u32,
            self.targets[1] as u32,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_damage_retains_the_previous_fraction_until_the_existing_owner_acknowledges_it() {
        let mut bars = TeamHealthBars::new([100, 100]);
        assert!(!bars.advance([1, 100], [100, 100]).unwrap());
        assert_eq!(bars.displayed, [65536; 2]);
        assert!(bars.advance([1, 100], [1, 100]).unwrap());
        assert_eq!(bars.displayed, [65536 - 0x28f, 65536]);
        assert_eq!(bars.targets, [655, 65536]);
        assert_eq!(bars.maximum, 100);
    }

    #[test]
    fn final_snap_refreshes_pending_and_only_the_following_equal_visit_stops_refreshing() {
        let mut bars = TeamHealthBars::new([100, 100]);
        bars.displayed = [654, 0];
        assert!(bars.advance([0, 0], [0, 0]).unwrap());
        assert_eq!(bars.displayed, [0, 0]);
        assert!(!bars.advance([0, 0], [0, 0]).unwrap());
        assert_eq!(
            bars.maximum, 100,
            "the denominator never shrinks after deaths"
        );
    }

    #[test]
    fn healing_grows_the_shared_denominator_before_both_team_targets_are_calculated() {
        let mut bars = TeamHealthBars::new([100, 50]);
        assert!(bars.advance([200, 100], [200, 100]).unwrap());
        assert_eq!(bars.targets, [65536, 32768]);
        assert_eq!(bars.maximum, 200);
        assert_eq!(bars.displayed, [65536, 65536 - 0x28f]);
    }

    #[test]
    fn full_word_shift_wraps_before_signed_division_and_invalid_division_changes_nothing() {
        let mut bars = TeamHealthBars::new([1, 1]);
        assert!(bars.advance([1, 1], [65536, -1]).unwrap());
        assert_eq!(bars.targets, [0, (-1i32).wrapping_shl(16)]);
        let mut invalid = TeamHealthBars::new([0, 0]);
        let before = invalid;
        assert_eq!(
            invalid.advance([0, 0], [0, 1]),
            Err(HealthBarError::InvalidDenominator)
        );
        assert_eq!(invalid, before);
    }

    #[test]
    fn signed_negative_division_is_retained_and_second_team_overflow_rolls_back_both_targets() {
        //Explicit corrupted/checkpoint words, not a normal health admission:
        //IDIV accepts a negative divisor; only zero and MIN/-1 trap.
        let mut bars = TeamHealthBars {
            maximum: -2,
            displayed: [0; 2],
            targets: [17, 19],
        };
        assert!(bars.advance([-5, -6], [1, 2]).unwrap());
        assert_eq!(bars.targets, [-32768, -65536]);
        let mut overflow = TeamHealthBars {
            maximum: -1,
            displayed: [0; 2],
            targets: [17, 19],
        };
        let before = overflow;
        assert_eq!(
            overflow.advance([-1, -1], [0, 32768]),
            Err(HealthBarError::InvalidDenominator)
        );
        assert_eq!(
            overflow, before,
            "the first valid target cannot leak before the second IDIV fails"
        );
    }
}

#[cfg(test)]
mod six_team_tests {
    use super::*;

    #[test]
    fn all_six_pending_targets_share_the_growing_maximum_and_serialize_in_team_order() {
        let initial = [100, 200, 300, 400, 500, 600];
        let mut bars = TeamHealthBars::new(initial);
        assert!(
            bars.advance([0, 0, 0, 0, 0, 1200], [100, 200, 300, 400, 500, 1200])
                .unwrap()
        );
        assert_eq!(bars.maximum, 1200);
        assert_eq!(bars.targets, [5461, 10922, 16384, 21845, 27306, 65536]);
        assert_eq!(
            bars.displayed,
            [
                65536 - 0x28f,
                65536 - 0x28f,
                65536 - 0x28f,
                65536 - 0x28f,
                65536 - 0x28f,
                65536
            ]
        );
        assert_eq!(TeamHealthBars::<6>::WORDS, 13);
        assert!(bars.advance([0; 6], [0; 6]).unwrap());
        assert_eq!(bars.maximum, 1200, "deaths cannot shrink the denominator");
        assert_eq!(bars.targets, [0; 6]);
    }

    #[test]
    fn last_team_signed_division_failure_rolls_back_the_complete_six_team_owner() {
        let mut bars = TeamHealthBars {
            maximum: -1,
            displayed: [7, 11, 13, 17, 19, 23],
            targets: [29, 31, 37, 41, 43, 47],
        };
        let before = bars;
        assert_eq!(
            bars.advance([-1; 6], [0, 1, 2, 3, 4, 32768]),
            Err(HealthBarError::InvalidDenominator)
        );
        assert_eq!(
            bars, before,
            "five valid divisions cannot leak before sixth IDIV failure"
        );
        assert!(bars.advance([-1; 6], [0, 1, 2, 3, 4, 5]).unwrap());
        assert_eq!(
            bars.targets,
            [0, -65536, -131072, -196608, -262144, -327680]
        );
    }
}
