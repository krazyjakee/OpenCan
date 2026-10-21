use super::CpuProfile;
use crate::random::GameRandom;

/// The angle and charge words retained by original task `452cb0`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuAim {
    pub angle: i32,
    pub power: i32,
}

/// Prepared aim plus the exact updated task-local random state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AimPreparation {
    pub aim: CpuAim,
    pub local_random: u32,
}

impl CpuAim {
    ///43c570 uses only the angle draw, unlike452cb0's angle/power pair.
    pub fn prepare_angle(self, profile: CpuProfile, local_random: u32) -> AimPreparation {
        let mut random = GameRandom::new(local_random);
        let angle = self.angle.wrapping_add(error(profile, random.next_u32()));
        let angle = ((angle & !0x1ff).wrapping_shl(7) / 128).clamp(0, 0x10000);
        AimPreparation {
            aim: Self { angle, ..self },
            local_random: random.state(),
        }
    }

    /// Apply the two original local draws, profile-scaled signed error, clamps
    /// and quantization. Even skill 100 consumes both draws. No shared random
    /// word is consumed or modified here.
    pub fn prepare(self, profile: CpuProfile, local_random: u32) -> AimPreparation {
        let mut random = GameRandom::new(local_random);
        let angle = self.angle.wrapping_add(error(profile, random.next_u32()));
        // The original masks, shifts left seven bits with word wrapping, then
        // divides toward zero. Preserve the lost upper bits for raw inputs.
        let angle = ((angle & !0x1ff).wrapping_shl(7) / 128).clamp(0, 0x10000);
        let power = self
            .power
            .wrapping_add(error(profile, random.next_u32()))
            .clamp(0x1999, 0x10000);
        // Original FixedDiv, integer truncation, then FixedMul. The clamp
        // precedes quantization: its extrema become 6111 and 65475.
        let power = (power / 0x369) * 0x369;
        AimPreparation {
            aim: Self { angle, power },
            local_random: random.state(),
        }
    }
}

fn error(profile: CpuProfile, draw: u32) -> i32 {
    let centered = ((draw & 0x00ff_ff00) >> 8) as i32 - 0x8000;
    (100 - i32::from(profile.skill())) * centered / 800
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_skill_still_draws_twice_and_quantizes_after_the_clamps() {
        let profile = CpuProfile::new(100, 0);
        let low = CpuAim {
            angle: 511,
            power: 0,
        }
        .prepare(profile, 0);
        assert_eq!(
            low.aim,
            CpuAim {
                angle: 0,
                power: 6111
            }
        );
        assert_eq!(low.local_random, 1_196_435_762);
        let high = CpuAim {
            angle: 0x10001,
            power: 0x10001,
        }
        .prepare(profile, 0);
        assert_eq!(
            high.aim,
            CpuAim {
                angle: 0x10000,
                power: 65475
            }
        );
        assert_eq!(high.local_random, low.local_random);
    }

    #[test]
    fn independent_profile_input_does_not_change_aim_error_or_draw_chronology() {
        let aim = CpuAim {
            angle: 0x8000,
            power: 0x8000,
        };
        for skill in [0, 1, 49, 50, 100] {
            assert_eq!(
                aim.prepare(CpuProfile::new(skill, 0), 0x8000_0000),
                aim.prepare(CpuProfile::new(skill, 100), 0x8000_0000)
            );
        }
    }
}
