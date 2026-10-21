use super::*;

fn pool() -> PlacementPool {
    PlacementPool::new(&core::array::from_fn::<_, 18, _>(|slot| {
        ((slot as u32 + 1) << 16) | 2
    }))
    .unwrap()
}

#[test]
fn every_original_team_count_has_its_own_limit_and_sparse_physical_identity() {
    for (teams, count) in [(2, 8), (3, 6), (4, 4), (5, 3), (6, 3)] {
        let counts =
            core::array::from_fn::<_, MAX_TEAMS, _>(|team| if team < teams { count } else { 0 });
        let mut random = GameRandomStreams::new(0x12345678);
        let mut expected_random = random;
        let mut placements = pool();
        let mut expected_pool = placements.clone();
        let roster = Roster::initialize(
            RosterInput {
                counts,
                health: [[100; WORMS_PER_TEAM]; MAX_TEAMS],
            },
            &mut placements,
            &mut random,
        )
        .unwrap();
        assert_eq!(roster.team_count(), teams);
        assert_eq!(roster.counts(), counts);
        for team in 0..MAX_TEAMS {
            for worm in 0..WORMS_PER_TEAM {
                let actual = roster.worms()[team * WORMS_PER_TEAM + worm];
                if team < teams && worm < usize::from(count) {
                    let key = expected_pool
                        .take(expected_random.next_u32(GameRandomStream::State30c8) >> 8)
                        .unwrap();
                    let actual = actual.unwrap();
                    assert_eq!((actual.team, actual.worm), (team as u8 + 1, worm as u8 + 1));
                    assert_eq!(actual.position.x, (key & 0xffff0000) as i32);
                    assert_eq!(actual.position.y, key.wrapping_shl(16) as i32);
                    assert_eq!(
                        (actual.health, actual.pending_damage, actual.removed),
                        (100, 0, false)
                    );
                } else {
                    assert_eq!(actual, None);
                }
            }
        }
        assert_eq!(random, expected_random, "one30c8 draw per actual worm only");
        assert_eq!(placements, expected_pool);
        assert_eq!(roster.next_living_worm(7, 0), None);
        assert_eq!(roster.next_living_worm(0, 0), None);
        if teams < MAX_TEAMS {
            assert_eq!(roster.next_living_worm(teams as u8 + 1, 0), None);
        }
    }
}

#[test]
fn over_limits_holes_health_and_missing_placements_reject_before_rng_or_pool_mutation() {
    let cases = [
        ([1, 0, 0, 0, 0, 0], RosterError::InvalidTeamCount(1)),
        (
            [1, 1, 0, 1, 0, 0],
            RosterError::InvalidCount { team: 4, count: 1 },
        ),
        (
            [9, 1, 0, 0, 0, 0],
            RosterError::InvalidCount { team: 1, count: 9 },
        ),
        (
            [7, 1, 1, 0, 0, 0],
            RosterError::InvalidCount { team: 1, count: 7 },
        ),
        (
            [5, 1, 1, 1, 0, 0],
            RosterError::InvalidCount { team: 1, count: 5 },
        ),
        (
            [4, 1, 1, 1, 1, 0],
            RosterError::InvalidCount { team: 1, count: 4 },
        ),
        (
            [4, 1, 1, 1, 1, 1],
            RosterError::InvalidCount { team: 1, count: 4 },
        ),
        ([4, 3, 3, 3, 3, 3], RosterError::TooManyWorms(19)),
    ];
    for (counts, expected) in cases {
        let mut placements = pool();
        let mut random = GameRandomStreams::new(0xaabbccdd);
        let before = (placements.clone(), random);
        assert_eq!(
            Roster::initialize(
                RosterInput {
                    counts,
                    health: [[100; 8]; 6]
                },
                &mut placements,
                &mut random
            ),
            Err(expected)
        );
        assert_eq!((placements, random), before);
    }
    for health in [0, 201, u16::MAX] {
        let mut placements = pool();
        let mut random = GameRandomStreams::new(17);
        let before = (placements.clone(), random);
        let mut input = RosterInput {
            counts: [3; 6],
            health: [[100; 8]; 6],
        };
        input.health[5][2] = health;
        assert_eq!(
            Roster::initialize(input, &mut placements, &mut random),
            Err(RosterError::InvalidHealth {
                team: 6,
                worm: 3,
                health
            })
        );
        assert_eq!((placements, random), before);
    }
    let mut placements = PlacementPool::new(&[1, 2, 3]).unwrap();
    let mut random = GameRandomStreams::new(42);
    let before = (placements.clone(), random);
    assert_eq!(
        Roster::initialize(
            RosterInput {
                counts: [3; 6],
                health: [[100; 8]; 6]
            },
            &mut placements,
            &mut random
        ),
        Err(RosterError::MissingPlacements)
    );
    assert_eq!((placements, random), before);
}

#[test]
fn seven_teams_are_rejected_and_living_rotation_keeps_dead_physical_holes() {
    let mut placements = pool();
    let mut random = GameRandomStreams::new(123);
    let before = (placements.clone(), random);
    assert_eq!(
        Roster::initialize(
            RosterInput {
                counts: [1; 7],
                health: [[100; 8]; 7]
            },
            &mut placements,
            &mut random
        ),
        Err(RosterError::InvalidTeamCount(7))
    );
    assert_eq!((placements.clone(), random), before);
    let mut roster = Roster::initialize(
        RosterInput {
            counts: [3; 6],
            health: [[100; 8]; 6],
        },
        &mut placements,
        &mut random,
    )
    .unwrap();
    roster.worms_mut()[40].as_mut().unwrap().health = 0;
    roster.worms_mut()[42].as_mut().unwrap().removed = true;
    assert_eq!(roster.next_living_worm(6, 0), Some(2));
    assert_eq!(roster.next_living_worm(6, 2), Some(2));
    assert_eq!(roster.team_health(6), 100);
    assert_eq!(
        roster.counts()[5],
        3,
        "death does not compact physical identities"
    );
}
