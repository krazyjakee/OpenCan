use super::{CpuProfile, CpuShotTrial};

/// Read-only projection of one real registry class9 recipient for456ae0.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuBlastVictim {
    pub owner: [u8; 2],
    pub position: [i32; 2],
    pub health: i32,
    pub death_value: i32,
    pub cpu_byte: i8,
    pub is_current_actor: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CpuDamageScore {
    pub enemy: i32,
    pub friendly: i32,
}

impl CpuDamageScore {
    ///4561e0's second-profile adjustment and living-team safety threshold.
    ///A rejected plan is not an unavailable-weapon stock mutation.
    pub fn admit(self, profile: CpuProfile, living_worms: u8) -> Option<Self> {
        if !(1..=8).contains(&living_worms) {
            return None;
        }
        let denominator = 120 + i32::from(profile.skill()) / 3;
        let friendly = (denominator - i32::from(profile.secondary())).wrapping_mul(self.friendly)
            / denominator;
        let threshold = (8 - i32::from(living_worms)) * 6 / 8 + 2;
        if friendly != 0 && self.enemy / threshold <= friendly {
            None
        } else {
            Some(Self {
                enemy: self.enemy,
                friendly,
            })
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuBlastInput {
    pub own_team: u8,
    pub focus: Option<[u8; 2]>,
    pub profile: CpuProfile,
    pub hit: [i32; 2],
    pub radius: i32,
    pub power: i32,
    pub lower_limit: i32,
    pub skip_current: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuRectangleInput {
    pub own_team: u8,
    pub focus: Option<[u8; 2]>,
    pub profile: CpuProfile,
    pub origin: [i32; 2],
    pub bounds_pixels: [i32; 4],
    pub power: i32,
    pub direction: i32,
    pub skip_current: bool,
}

///456d10's inclusive rectangle score for44f070. The directional safety
///comparison is borrowed from the actual terrain; the score never pushes,
///damages or relocates its recipients.
pub fn cpu_rectangle_score(
    victims: impl IntoIterator<Item = CpuBlastVictim>,
    input: CpuRectangleInput,
    mut safety: impl FnMut([i32; 2], i32) -> i32,
) -> CpuDamageScore {
    let mut score = CpuDamageScore::default();
    let [left, top, right, bottom] = input.bounds_pixels.map(|v| v.wrapping_shl(16));
    for victim in victims {
        if input.skip_current && victim.is_current_actor {
            continue;
        }
        let [x, y] = victim.position;
        if x < input.origin[0].wrapping_add(left)
            || x > input.origin[0].wrapping_add(right)
            || y < input.origin[1].wrapping_add(top)
            || y > input.origin[1].wrapping_add(bottom)
        {
            continue;
        }
        let pixels = victim.position.map(|v| v >> 16);
        let difference = safety(pixels, 1).wrapping_sub(safety(pixels, -1));
        let mut value = input.power;
        if difference.signum() == input.direction.signum() {
            value = value.wrapping_mul(2);
        }
        if victim.owner[0] == input.own_team {
            score.friendly = score.friendly.wrapping_add(value);
        } else {
            if input.focus == Some(victim.owner) {
                value = value.wrapping_mul(2);
            }
            if victim.cpu_byte >= 0 {
                value = value.wrapping_mul(2);
            }
            score.enemy = score.enemy.wrapping_add(value);
        }
    }
    score.friendly = score
        .friendly
        .wrapping_mul(i32::from(input.profile.skill()) + 30)
        / 130;
    score
}

/// Original456ae0's speculative radial score. This reads real health and
/// identities but applies no damage. Actual blast recipients remain owned by
/// the normal projectile/health transaction after genuine Fire commands.
pub fn cpu_blast_score(
    victims: impl IntoIterator<Item = CpuBlastVictim>,
    input: CpuBlastInput,
) -> CpuDamageScore {
    let CpuBlastInput {
        own_team,
        focus,
        profile,
        hit,
        radius,
        power,
        lower_limit,
        skip_current,
    } = input;
    let mut out = CpuDamageScore::default();
    if radius <= 0 {
        return out;
    }
    for victim in victims {
        if skip_current && victim.is_current_actor {
            continue;
        }
        let distance = victim.position[0]
            .wrapping_sub(hit[0])
            .wrapping_abs()
            .wrapping_add(victim.position[1].wrapping_sub(hit[1]).wrapping_abs())
            >> 16;
        if distance > radius {
            continue;
        }
        let mut value = radius.wrapping_sub(distance).wrapping_mul(power) / radius;
        if value <= 0 {
            continue;
        }
        if value > 10 {
            value = value.clamp(0, victim.health.max(0));
            if value > 10 && victim.health.wrapping_mul(3) / 2 < value {
                value = victim.death_value;
            }
        }
        let bottom_distance = lower_limit
            .wrapping_shl(16)
            .wrapping_sub(victim.position[1])
            .wrapping_abs();
        let factor = (0x640000_i32.wrapping_sub(bottom_distance) / 100).clamp(0, 0x20000) + 0x10000;
        value = value.wrapping_mul(factor) >> 16;
        if victim.owner[0] == own_team {
            out.friendly = out.friendly.wrapping_add(value);
        } else {
            if let Some(focus) = focus
                && victim.owner[0] == focus[0]
            {
                value = if victim.owner == focus {
                    value.wrapping_mul(3)
                } else {
                    value.wrapping_mul(2)
                };
            }
            if victim.cpu_byte >= 0 {
                value = value.wrapping_mul(2);
            }
            out.enemy = out.enemy.wrapping_add(value);
        }
    }
    out.friendly = out.friendly.wrapping_mul(i32::from(profile.skill()) + 30) / 130;
    out
}

///453550 compares two successful kind3 trials. Original ties retain the
///existing trial; the caller replaces it only for a strictly larger score.
pub fn cpu_trial_score(trial: CpuShotTrial, damage: CpuDamageScore, profile: CpuProfile) -> i32 {
    let distance = |left: [i32; 2], right: [i32; 2]| {
        left[0]
            .wrapping_sub(right[0])
            .wrapping_abs()
            .wrapping_add(left[1].wrapping_sub(right[1]).wrapping_abs())
    };
    let miss = (distance(trial.target, trial.hit) / 1920).clamp(0, 0x10000);
    let travel = (distance(trial.origin, trial.hit) / 1920).clamp(0, 0x10000);
    let skill_delta = i32::from(profile.skill()) - 100;
    let drift_weight = skill_delta * 15 / 100 - 10;
    let duration_weight = skill_delta * 30 / 100 - 10;
    let duration = (trial.visits as i32).wrapping_shl(16) / 250;
    let net = damage.enemy.wrapping_sub(damage.friendly).wrapping_shl(16) / 100;
    miss.wrapping_mul(-1000)
        .wrapping_add(travel.wrapping_mul(-1000))
        .wrapping_add(drift_weight.wrapping_mul(trial.drift))
        .wrapping_add(duration_weight.wrapping_mul(duration))
        .wrapping_add(net.wrapping_mul(230))
}
