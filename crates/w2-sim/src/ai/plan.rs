use super::{
    CpuAim, CpuBallisticChoice, CpuDamageScore, CpuExecution, CpuPhase, CpuProfile, CpuShotTrial,
    cpu_trial_score,
};
use crate::fixed_word::fixed_mul;

///The five actual4561e0 evaluator destinations, independent of weapon labels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum CpuPlanFamily {
    Placed = 1,
    Direct = 2,
    Ballistic = 3,
    Targeted = 4,
    Melee = 5,
}

impl CpuPlanFamily {
    pub const fn for_physical(physical: u8) -> Option<Self> {
        match physical {
            17 | 18 | 38 => Some(Self::Placed),
            9..=12 => Some(Self::Direct),
            1 | 5..=7 | 33 | 34 | 37 => Some(Self::Ballistic),
            21 | 23 | 24 | 36 | 39 | 40 | 44 => Some(Self::Targeted),
            //44f110 is dispatched for13..16/28 but immediately rejects all
            //except13. Do not turn the wider dispatch into supported plans.
            13 => Some(Self::Melee),
            _ => None,
        }
    }
}

///A selected original decision, containing search results only. These words
///are algorithm cells, never an original pointer, world, stock or applied hit.
///Each family constructor defines its own seventeen detail cells. Keeping the
///original indexed arithmetic here preserves the family's comparison quirks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuPlan {
    pub owner: u8,
    pub physical: u8,
    pub saved_seed: u32,
    pub family: CpuPlanFamily,
    pub damage: CpuDamageScore,
    pub details: [i32; 17],
}

impl CpuPlan {
    pub fn ballistic(
        owner: u8,
        seed: u32,
        radius: i32,
        power: i32,
        choice: CpuBallisticChoice,
    ) -> Self {
        let t = choice.trial;
        Self {
            owner,
            physical: choice.physical,
            saved_seed: seed,
            family: CpuPlanFamily::Ballistic,
            damage: choice.damage,
            details: [
                radius,
                power,
                choice.requested_ticks,
                t.visits as i32,
                t.origin[0],
                t.origin[1],
                t.target[0],
                t.target[1],
                t.hit[0],
                t.hit[1],
                t.initial_velocity[0],
                t.initial_velocity[1],
                t.angle,
                t.power,
                t.drift,
                t.direction,
                choice.candidate as i32,
            ],
        }
    }

    pub fn candidate(self) -> Option<usize> {
        let index = match self.family {
            CpuPlanFamily::Placed => 5,
            CpuPlanFamily::Direct | CpuPlanFamily::Targeted => 11,
            CpuPlanFamily::Ballistic => 16,
            CpuPlanFamily::Melee => 8,
        };
        usize::try_from(self.details[index]).ok()
    }

    ///4558d0 starts the path first; reaching its terminator enters this
    ///continuation. No outcome from prediction is applied to the real world.
    pub fn prepare_execution(self, execution: &mut CpuExecution) -> CpuPhase {
        execution.physical = u32::from(self.physical);
        match self.family {
            CpuPlanFamily::Placed => {
                execution.face_direction = self.details[4];
                CpuPhase::Family6f
            }
            CpuPlanFamily::Direct => {
                execution.aim.angle = self.details[9];
                execution.face_direction = self.details[10];
                CpuPhase::Family6c
            }
            CpuPlanFamily::Ballistic => {
                execution.aim = CpuAim {
                    angle: self.details[12],
                    power: self.details[13],
                };
                execution.flight_ticks = self.details[3];
                execution.face_direction = self.details[15];
                CpuPhase::PrepareAim
            }
            CpuPlanFamily::Targeted => {
                execution.target = [self.details[8], self.details[9]];
                execution.target_word = self.details[10] as u32;
                CpuPhase::Family72
            }
            CpuPlanFamily::Melee => {
                execution.face_direction = self.details[7];
                CpuPhase::Family78
            }
        }
    }

    ///4570d0 returns a replacement only for a strictly better candidate.
    ///The first two priorities apply even across different evaluator kinds.
    pub fn preferred_to(self, current: Self, profile: CpuProfile) -> bool {
        if (self.damage.friendly == 0) != (current.damage.friendly == 0) {
            return self.damage.friendly == 0;
        }
        if (self.damage.enemy != 0) != (current.damage.enemy != 0) {
            return self.damage.enemy != 0;
        }
        if self.family == current.family {
            return self
                .family_score(profile)
                .zip(current.family_score(profile))
                .is_some_and(|(candidate, previous)| candidate > previous);
        }
        let left = self.adjusted_damage();
        let right = current.adjusted_damage();
        let ratio = |damage: CpuDamageScore| {
            damage
                .enemy
                .wrapping_add(25)
                .wrapping_shl(16)
                .checked_div(damage.friendly.wrapping_add(25))
        };
        //Five sixths of the candidate ratio must exceed the retained ratio.
        ratio(left)
            .zip(ratio(right))
            .is_some_and(|(candidate, retained)| candidate.wrapping_mul(5) / 6 > retained)
    }

    fn family_score(self, profile: CpuProfile) -> Option<i32> {
        let d = self.details;
        let net = self.damage.enemy.wrapping_sub(self.damage.friendly);
        let manhattan = |a: usize, b: usize, c: usize, e: usize| {
            d[a].wrapping_sub(d[b])
                .wrapping_abs()
                .wrapping_add(d[c].wrapping_sub(d[e]).wrapping_abs())
        };
        let score = match self.family {
            CpuPlanFamily::Placed | CpuPlanFamily::Targeted => {
                //41ea50/405b80 really use these indexed cells for both
                //families, including the placed direction/path-index cells.
                let distance = manhattan(2, 4, 3, 5)
                    .checked_div(d[0].max(0))?
                    .clamp(0, 0x10000);
                (net.wrapping_shl(16) / 20).wrapping_add(distance.wrapping_mul(10))
            }
            CpuPlanFamily::Direct => {
                let miss = (manhattan(7, 5, 8, 6) / 1920).clamp(0, 0x10000);
                let distance = (d[2] / 1920).clamp(0, 0x10000);
                (net.wrapping_shl(16) / 20)
                    .wrapping_mul(5)
                    .wrapping_sub(miss.wrapping_mul(20))
                    .wrapping_sub(distance.wrapping_mul(20))
            }
            CpuPlanFamily::Ballistic => cpu_trial_score(
                CpuShotTrial {
                    origin: [d[4], d[5]],
                    target: [d[6], d[7]],
                    hit: [d[8], d[9]],
                    angle: d[12],
                    power: d[13],
                    direction: d[15],
                    initial_velocity: [d[10], d[11]],
                    visits: d[3] as u32,
                    drift: d[14],
                },
                self.damage,
                profile,
            ),
            CpuPlanFamily::Melee => net,
        };
        Some(score)
    }

    ///456f80 adjusts enemy value only for cross-family comparisons.
    fn adjusted_damage(self) -> CpuDamageScore {
        let d = self.details;
        let distance = |a: usize, b: usize, c: usize, e: usize| {
            d[a].wrapping_sub(d[b])
                .wrapping_abs()
                .wrapping_add(d[c].wrapping_sub(d[e]).wrapping_abs())
        };
        let factor = match self.family {
            CpuPlanFamily::Direct => {
                (0x10000_i32.wrapping_add(distance(3, 7, 4, 8) / -1920)).clamp(0, 0x10000)
            }
            CpuPlanFamily::Targeted => {
                (0x10000_i32.wrapping_add(distance(2, 6, 3, 7) / -1920)).clamp(0, 0x10000)
            }
            CpuPlanFamily::Ballistic => {
                let cost = (distance(4, 8, 5, 9) / 1920)
                    .wrapping_add(d[3].wrapping_shl(16) / 250)
                    .wrapping_add(d[14] / 2);
                0x10000_i32.wrapping_sub(cost).clamp(0x1999, 0x10000)
            }
            _ => 0x10000,
        };
        CpuDamageScore {
            enemy: fixed_mul(self.damage.enemy, factor),
            friendly: self.damage.friendly,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn melee(enemy: i32, friendly: i32) -> CpuPlan {
        CpuPlan {
            owner: 1,
            physical: 13,
            saved_seed: 0,
            family: CpuPlanFamily::Melee,
            damage: CpuDamageScore { enemy, friendly },
            details: [0; 17],
        }
    }

    #[test]
    fn original_priority_keeps_safety_before_damage_and_keeps_earlier_equal_plan() {
        let profile = CpuProfile::new(100, 0);
        assert!(!melee(1000, 1).preferred_to(melee(1, 0), profile));
        assert!(melee(2, 0).preferred_to(melee(1, 0), profile));
        assert!(!melee(2, 0).preferred_to(melee(2, 0), profile));
        assert_eq!(CpuPlanFamily::for_physical(13), Some(CpuPlanFamily::Melee));
        for physical in [0, 2, 3, 4, 14, 15, 16, 22, 28, 35, 43, 48] {
            assert_eq!(CpuPlanFamily::for_physical(physical), None);
        }
    }

    #[test]
    fn different_family_needs_the_original_twenty_percent_ratio_improvement() {
        let profile = CpuProfile::new(100, 0);
        let current = melee(100, 0);
        let candidate = CpuPlan {
            family: CpuPlanFamily::Targeted,
            ..melee(125, 0)
        };
        assert!(!candidate.preferred_to(current, profile));
        assert!(
            CpuPlan {
                damage: CpuDamageScore {
                    enemy: 126,
                    friendly: 0
                },
                ..candidate
            }
            .preferred_to(current, profile)
        );
    }
}
