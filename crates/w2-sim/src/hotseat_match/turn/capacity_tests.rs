use super::*;
use crate::hotseat_match::{PlacementPool, RosterInput};
use crate::random::GameRandomStreams;

fn roster(counts: [u8; MAX_TEAMS]) -> Roster {
    Roster::initialize(
        RosterInput {
            counts,
            health: [[100; 8]; MAX_TEAMS],
        },
        &mut PlacementPool::new(&core::array::from_fn::<_, 18, _>(|slot| slot as u32 + 1)).unwrap(),
        &mut GameRandomStreams::new(123),
    )
    .unwrap()
}

fn turn(previous_team: u8) -> TurnState {
    TurnState::new(TurnConfig {
        turn_seconds: 60,
        retreat_seconds: 0,
        previous_team,
    })
    .unwrap()
}

#[test]
fn three_teams_rotate_then_skip_an_eliminated_middle_team_without_compacting_worms() {
    let mut roster = roster([2, 2, 2, 0, 0, 0]);
    let mut turn = turn(3);
    for expected in [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2)] {
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started {
                team: expected.0,
                worm: expected.1
            }
        );
        assert!(turn.skip());
    }
    for worm in roster
        .worms_mut()
        .iter_mut()
        .flatten()
        .filter(|worm| worm.team == 2)
    {
        worm.health = 0;
    }
    for expected in [(1, 1), (3, 1), (1, 2), (3, 2)] {
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started {
                team: expected.0,
                worm: expected.1
            }
        );
        assert!(turn.skip());
    }
    assert_eq!(turn.previous_worms(), [2, 2, 2, 0, 0, 0]);
    assert_eq!(roster.worms()[16].unwrap().team, 3);
}

#[test]
fn six_teams_wrap_from_the_selected_previous_team_and_preserve_each_worm_cursor() {
    let roster = roster([3; 6]);
    let mut turn = turn(4);
    for cycle in 1..=3 {
        for team in [5, 6, 1, 2, 3, 4] {
            assert_eq!(
                turn.advance(&roster, true, false),
                TurnEffect::Started { team, worm: cycle }
            );
            assert_eq!(turn.turn_ms, 60000);
            assert!(turn.skip());
        }
    }
    assert_eq!(turn.previous_worms(), [3; MAX_TEAMS]);
    assert_eq!(turn.revision, 18);
    assert_eq!(
        turn.advance(&roster, true, false),
        TurnEffect::Started { team: 5, worm: 1 }
    );
}

#[test]
fn six_team_winner_and_simultaneous_final_deaths_wait_for_mandatory_resolution_once() {
    for survivor in 0..=6 {
        let mut roster = roster([3; 6]);
        let mut turn = turn(6);
        for worm in roster.worms_mut().iter_mut().flatten() {
            if worm.team != survivor {
                worm.health = 0;
            }
        }
        let before = turn;
        assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        assert_eq!(turn, before);
        let outcome = if survivor == 0 {
            TurnOutcome::Draw
        } else {
            TurnOutcome::Winner(survivor)
        };
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Completed(outcome)
        );
        assert_eq!(turn.active, None);
        assert_eq!(turn.outcome, Some(outcome));
        let completed = turn;
        assert_eq!(turn.advance(&roster, true, false), TurnEffect::None);
        assert_eq!(turn, completed);
    }
}

#[test]
fn receiver_health_gate_is_applied_to_every_registered_team_without_counting_trailing_cells() {
    let roster = roster([1, 1, 1, 0, 0, 0]);
    let mut turn = turn(1);
    assert_eq!(
        turn.advance_with_team_health(&roster, true, false, [100, 0, 100, 900, 900, 900]),
        TurnEffect::Started { team: 3, worm: 1 }
    );
    assert!(turn.skip());
    assert_eq!(
        turn.advance_with_team_health(&roster, true, true, [0, 0, 100, 900, 900, 900]),
        TurnEffect::None
    );
    assert_eq!(
        turn.advance_with_team_health(&roster, true, false, [0, 0, 100, 900, 900, 900]),
        TurnEffect::Completed(TurnOutcome::Winner(3))
    );
}
