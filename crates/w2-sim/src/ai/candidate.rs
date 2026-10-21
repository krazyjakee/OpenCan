use super::{CpuTerrain, NavigationCandidate};

/// One read-only real registry entry used by456430. The raw class/query
///identities are retained rather than assigning guessed names to class20/23.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuMovementEntity {
    pub class: u8,
    pub position: [i32; 2],
    pub own_team: bool,
    pub health: i32,
    pub is_current_actor: bool,
    pub query_7d6: bool,
    pub query_7d7: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuMovementInput {
    pub origin: [i32; 2],
    pub candidate: [i16; 2],
}

pub fn cpu_movement_score(
    entities: impl IntoIterator<Item = CpuMovementEntity>,
    terrain: CpuTerrain<'_>,
    input: CpuMovementInput,
) -> i32 {
    let mut entities = entities.into_iter().peekable();
    //The original empty-registry return precedes height and terrain scoring.
    if entities.peek().is_none() {
        return 0;
    }
    let candidate = input.candidate.map(|word| i32::from(word) << 16);
    let mut score = 0_i32;
    for entity in entities {
        if entity.is_current_actor {
            continue;
        }
        let distance = candidate[0]
            .wrapping_sub(entity.position[0])
            .wrapping_abs()
            .wrapping_add(candidate[1].wrapping_sub(entity.position[1]).wrapping_abs());
        let proximity = 0x1000000_i32.wrapping_sub(distance).clamp(0, 0x1000000);
        let penalty = match entity.class {
            9 if entity.health == 0 => proximity.wrapping_shl(3) >> 16,
            9 if entity.own_team => proximity.wrapping_mul(2) >> 16,
            9 => proximity >> 16,
            13 if !entity.query_7d6 => {
                let proximity = if entity.query_7d7 {
                    proximity.wrapping_mul(10)
                } else {
                    proximity
                };
                (proximity >> 16).wrapping_mul(3)
            }
            20 => (proximity >> 16).wrapping_mul(10),
            23 => (proximity >> 16).wrapping_mul(4),
            _ => 0,
        };
        score = score.wrapping_sub(penalty);
    }
    //This is original-Y minus candidate-Y, not a left/right preference.
    let height = input.origin[1].wrapping_sub(candidate[1]) >> 16;
    score = score.wrapping_add(height.wrapping_mul(20));
    let safety = terrain
        .safety(input.candidate, -1)
        .wrapping_add(terrain.safety(input.candidate, 1));
    score.wrapping_add(safety / -100)
}

///456320 preserves first-index ties, an optional target-X crossing guard and
///the original FIXED-word distance bonus. The bonus is not converted to pixels.
pub fn select_cpu_candidate(
    candidates: &[NavigationCandidate],
    origin: [i32; 2],
    target: [i32; 2],
    flags: u8,
    mut score: impl FnMut(NavigationCandidate) -> i32,
) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (index, candidate) in candidates.iter().copied().enumerate() {
        let position = candidate.position.map(|word| i32::from(word) << 16);
        if flags & 1 != 0
            && ((origin[0] < target[0] && position[0] > target[0])
                || (origin[0] > target[0] && position[0] < target[0]))
        {
            continue;
        }
        let mut value = score(candidate);
        if flags & 2 != 0 {
            let distance = position[0]
                .wrapping_sub(target[0])
                .wrapping_abs()
                .wrapping_add(position[1].wrapping_sub(target[1]).wrapping_abs());
            value = value.wrapping_add(distance.wrapping_mul(2));
        }
        if best.is_none_or(|(_, current)| value > current) {
            best = Some((index, value));
        }
    }
    best.map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_distance_is_fixed_word_and_cannot_cross_the_target() {
        let candidates = [
            NavigationCandidate {
                position: [8, 30],
                path_offset: 0,
            },
            NavigationCandidate {
                position: [18, 30],
                path_offset: 5,
            },
            NavigationCandidate {
                position: [28, 30],
                path_offset: 10,
            },
        ];
        assert_eq!(
            select_cpu_candidate(
                &candidates,
                [8 << 16, 30 << 16],
                [20 << 16, 30 << 16],
                0,
                |_| -100
            ),
            Some(0)
        );
        assert_eq!(
            select_cpu_candidate(
                &candidates,
                [8 << 16, 30 << 16],
                [20 << 16, 30 << 16],
                3,
                |candidate| if candidate.position[0] == 18 {
                    100_000
                } else {
                    0
                }
            ),
            Some(0)
        );
        assert_eq!(select_cpu_candidate(&[], [0, 0], [0, 0], 0, |_| 0), None);
    }
}
