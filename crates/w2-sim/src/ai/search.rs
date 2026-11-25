use super::shot::cpu_shot_trial_with_footprint;
use super::{
    CpuBlastVictim, CpuDamageScore, CpuProfile, CpuShotInput, CpuShotTrial, NavigationCandidate,
    cpu_trial_score,
};
use crate::random::GameRandom;

/// Borrowed world services for453660. Registry order and the actual candidate
///acceptance predicate belong to the match. No speculative position is written
///back to an actor, and prediction never becomes an applied blast outcome.
pub trait CpuShotSearchWorld {
    type Error;
    fn targets(&self) -> &[CpuBlastVictim];
    fn can_occupy(&self, position: [i32; 2]) -> Result<bool, Self::Error>;
    ///Original world query surface, including the other registered recipients
    ///and terrain, with the current actor excluded by the actual query policy.
    fn occupied(&self, x: i32, y: i32) -> bool;
    ///Exact nine-point `452f90` footprint test at pixel coordinates. Callers
    ///may override this with a bit-identical fast path over the same occupancy
    ///mask (retaining the repeated `[-4, 0]` / omitted `[4, 0]` shape).
    #[inline]
    fn footprint_occupied(&self, pixels: [i32; 2]) -> bool {
        super::terrain::footprint_occupied(pixels, &mut |x, y| self.occupied(x, y))
    }
    fn score_blast(&self, hit: [i32; 2], radius: i32, power: i32) -> CpuDamageScore;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuBallisticSearch {
    pub own_team: u8,
    pub physical: u8,
    pub profile: CpuProfile,
    pub force: [i32; 2],
    pub radius: i32,
    pub power: i32,
    pub minimum_time: i32,
    pub maximum_time: i32,
    pub time_step: i32,
    pub require_time_match: bool,
    pub offset_launch: bool,
    pub air_detonation: bool,
    pub ceiling: bool,
    pub solid_borders: bool,
    ///Original descriptor114==1 chooses-40 pixels; otherwise+8 pixels.
    pub target_y_offset: i32,
    ///The descriptor114==2 checks are independent of physical-ID labels.
    pub descending_checks: bool,
    pub allow_distant_impact: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuBallisticChoice {
    pub physical: u8,
    pub candidate: usize,
    pub requested_ticks: i32,
    pub trial: CpuShotTrial,
    pub damage: CpuDamageScore,
}

impl CpuBallisticChoice {
    ///Same-kind4570d0 first compares nonzero enemy/zero friendly flags, then
    ///453550. An equal score retains the original earlier candidate.
    pub fn preferred_to(self, current: Self, profile: CpuProfile) -> bool {
        if (self.damage.friendly == 0) != (current.damage.friendly == 0) {
            return self.damage.friendly == 0;
        }
        if (self.damage.enemy != 0) != (current.damage.enemy != 0) {
            return self.damage.enemy != 0;
        }
        cpu_trial_score(self.trial, self.damage, profile)
            > cpu_trial_score(current.trial, current.damage, profile)
    }
}

/// Original453660 target/candidate/time order for one admitted physical
///weapon. This consumes one local offset draw for EACH other registered worm,
///including a zero-health actor whose pending death has not removed it yet.
pub fn search_ballistic_weapon<W: CpuShotSearchWorld>(
    world: &W,
    candidates: &[NavigationCandidate],
    local_random: &mut GameRandom,
    search: CpuBallisticSearch,
) -> Result<Option<CpuBallisticChoice>, W::Error> {
    if candidates.is_empty() || search.time_step <= 0 {
        return Ok(None);
    }
    let stride = (candidates.len() / 10).max(1);
    let mut best: Option<CpuBallisticChoice> = None;
    for target in world.targets() {
        if target.owner[0] == search.own_team {
            continue;
        }
        let target = [
            target.position[0],
            target.position[1].wrapping_add(search.target_y_offset),
        ];
        let offset = (local_random.next_u32() >> 16) as usize % stride;
        for index in (offset..candidates.len()).step_by(stride) {
            let candidate = candidates[index];
            let origin = candidate.position.map(|word| i32::from(word) << 16);
            if !world.can_occupy(origin)? {
                continue;
            }
            let mut requested = search.minimum_time;
            let mut time_word = requested.wrapping_mul(50);
            while requested <= search.maximum_time {
                let ticks = time_word >> 16;
                if let Ok(ticks) = u16::try_from(ticks)
                    && let Some(trial) = cpu_shot_trial_with_footprint(
                        CpuShotInput {
                            origin,
                            target,
                            force: search.force,
                            ticks,
                            offset_launch: search.offset_launch,
                            air_detonation: search.air_detonation,
                            ceiling: search.ceiling,
                            solid_borders: search.solid_borders,
                        },
                        |pixels| world.footprint_occupied(pixels),
                    )
                {
                    let time_matches = !search.require_time_match
                        || (((trial.visits as i32).wrapping_shl(16) / 50)
                            .wrapping_sub(requested)
                            .wrapping_abs()
                            <= 0x4ccc);
                    let miss = trial.hit[0]
                        .wrapping_sub(target[0])
                        .wrapping_abs()
                        .wrapping_add(trial.hit[1].wrapping_sub(target[1]).wrapping_abs());
                    let origin_pixels = candidate.position.map(i32::from);
                    let hit_pixels = trial.hit.map(|word| word >> 16);
                    let steep_descent = origin_pixels[1] > hit_pixels[1]
                        && hit_pixels[0].wrapping_sub(origin_pixels[0]).wrapping_abs()
                            < hit_pixels[1].wrapping_sub(origin_pixels[1]).wrapping_abs();
                    let beyond_target = (target[1] >> 16).wrapping_add(8) < hit_pixels[1];
                    if time_matches
                        && (miss <= 0x200000 || search.allow_distant_impact)
                        && (!search.descending_checks || (!steep_descent && !beyond_target))
                    {
                        let choice = CpuBallisticChoice {
                            physical: search.physical,
                            candidate: index,
                            trial,
                            requested_ticks: i32::from(ticks),
                            damage: world.score_blast(trial.hit, search.radius, search.power),
                        };
                        if best.is_none_or(|current| choice.preferred_to(current, search.profile)) {
                            best = Some(choice);
                        }
                    }
                }
                let Some(next) = requested.checked_add(search.time_step) else {
                    break;
                };
                requested = next;
                time_word = time_word.wrapping_add(search.time_step.wrapping_mul(50));
            }
        }
    }
    Ok(best)
}
