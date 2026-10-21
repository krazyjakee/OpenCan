use super::*;
use crate::test_support::Trace;

#[derive(Default)]
struct Host {
    events: Trace<u32, 16>,
    mode: u8,
    draw: u32,
    teams: u32,
}
impl SuddenDeathHost for Host {
    type Error = &'static str;
    fn draw_round_delay(&mut self) -> Result<u32, Self::Error> {
        self.events.push(0x45ca70);
        Ok(self.draw)
    }
    fn registered_team_count(&mut self) -> Result<u32, Self::Error> {
        self.events.push(0x4158e0);
        Ok(self.teams)
    }
    fn invalid_team_count(&mut self) -> Self::Error {
        "zero registered teams"
    }
    fn request_water(&mut self, p: u32, c: u32) -> Result<(), Self::Error> {
        self.events.extend([0x430, p, c]);
        Ok(())
    }
    fn announce_sudden_death(&mut self) -> Result<(), Self::Error> {
        self.events.push(0x3e);
        Ok(())
    }
    fn forward_energy_reduction_419(&mut self) -> Result<(), Self::Error> {
        self.events.push(0x419);
        Ok(())
    }
    fn selection_mode(&self) -> u8 {
        self.mode
    }
    fn set_selection_mode(&mut self, v: u8) -> Result<(), Self::Error> {
        self.mode = v;
        self.events.push(0x9d1c);
        Ok(())
    }
    fn refresh_roster(&mut self) -> Result<(), Self::Error> {
        self.events.extend([0x415d80, 0x415d60]);
        Ok(())
    }
    fn set_action_pending(&mut self, v: u32) -> Result<(), Self::Error> {
        self.events.extend([0x278, v]);
        Ok(())
    }
}
fn eligible() -> RoundEligibility {
    RoundEligibility {
        ending: 0,
        shot_ack_pending: 0,
        retreat_ms: 0,
        active_team: 1,
        blocked_4b0: 0,
        roster_guard: 0,
    }
}

#[test]
fn exact_eligible_visits_expire_round_and_draw_before_roster_query() {
    let mut rules = SuddenDeathRules::new(1);
    let mut host = Host {
        draw: 0x123456fe,
        teams: 3,
        ..Host::default()
    };
    for _ in 0..49 {
        rules.advance_round(eligible(), &mut host).unwrap();
    }
    assert_eq!(rules.round_ms, 20);
    assert!(host.events.is_empty());
    rules.advance_round(eligible(), &mut host).unwrap();
    assert_eq!(rules.round_ms, 0);
    assert_eq!(rules.transition_delay, 3);
    assert_eq!(host.events, [0x45ca70, 0x4158e0]);
    rules.advance_round(eligible(), &mut host).unwrap();
    assert_eq!(host.events.len(), 2);
}

#[test]
fn every_original_gate_stops_round_counter_and_random_consumption() {
    let good = eligible();
    for bad in [
        RoundEligibility { ending: 1, ..good },
        RoundEligibility {
            shot_ack_pending: 1,
            ..good
        },
        RoundEligibility {
            retreat_ms: -1,
            ..good
        },
        RoundEligibility {
            active_team: 0,
            ..good
        },
        RoundEligibility {
            blocked_4b0: 1,
            ..good
        },
        RoundEligibility {
            roster_guard: -1,
            ..good
        },
    ] {
        let mut rules = SuddenDeathRules::new(1);
        let before = rules;
        let mut host = Host::default();
        rules.advance_round(bad, &mut host).unwrap();
        assert_eq!(rules, before);
        assert!(host.events.is_empty());
    }
}

#[test]
fn activation_and_water_use_distinct_settled_transitions_and_keep_zero_pixel_requests() {
    let mut rules = SuddenDeathRules::new(0);
    let mut host = Host {
        mode: 2,
        ..Host::default()
    };
    assert_eq!(
        rules.settled_transition(0, true, true, &mut host).unwrap(),
        SettledEnvironmentStep::Activated
    );
    assert_eq!(
        host.events,
        [0x3e, 0x419, 0x9d1c, 0x415d80, 0x415d60, 0x278, 50]
    );
    assert_eq!(rules.words(), [0, 0, 1, 1]);
    assert_eq!(host.mode, 0);
    host.events.clear();
    assert_eq!(
        rules.settled_transition(0, true, true, &mut host).unwrap(),
        SettledEnvironmentStep::WaterRequested
    );
    assert_eq!(host.events, [0x430, 0, 1]);
    assert!(!rules.water_pending);
    assert_eq!(
        rules.settled_transition(32, true, true, &mut host).unwrap(),
        SettledEnvironmentStep::Continue
    );
    rules.next_turn_selected();
    host.events.clear();
    assert_eq!(
        rules.settled_transition(32, true, true, &mut host).unwrap(),
        SettledEnvironmentStep::WaterRequested
    );
    assert_eq!(host.events, [0x430, 32, 1]);
}

#[test]
fn energy_and_selection_flags_are_independent_and_other_selection_modes_are_retained() {
    for (reduce, off, mode) in [
        (false, false, 2),
        (false, true, 1),
        (true, false, 2),
        (true, true, 2),
    ] {
        let mut rules = SuddenDeathRules::new(0);
        let mut host = Host {
            mode,
            ..Host::default()
        };
        rules
            .settled_transition(16, reduce, off, &mut host)
            .unwrap();
        assert_eq!(host.events.contains(&0x419), reduce);
        assert_eq!(host.mode, if off && mode == 2 { 0 } else { mode });
        let mut expected = Trace::<u32, 16>::new();
        expected.push(0x3e);
        if reduce {
            expected.push(0x419);
        }
        if off && mode == 2 {
            expected.push(0x9d1c);
        }
        expected.extend([0x415d80, 0x415d60, 0x278, 50]);
        assert_eq!(host.events, expected);
    }
}

#[test]
fn actual_turn_start_rounds_the_remaining_counter_before_later_water_rearm() {
    let mut rules = SuddenDeathRules::new(60);
    rules.round_ms = 59020;
    rules.begin_next_turn();
    assert_eq!(rules.round_ms, 60000);
    assert!(!rules.water_pending);
    rules.round_ms = 0;
    rules.begin_next_turn();
    assert_eq!(rules.round_ms, 0);
    rules.active = true;
    rules.next_turn_selected();
    assert!(rules.water_pending);
}

#[test]
fn positive_round_expiry_activates_for_each_independent_water_energy_pair_including_zero_zero() {
    for water in [0, 16] {
        for reduce in [false, true] {
            let mut rules = SuddenDeathRules::new(1);
            let mut host = Host {
                draw: 0,
                teams: 2,
                ..Host::default()
            };
            for _ in 0..50 {
                rules.advance_round(eligible(), &mut host).unwrap();
            }
            assert_eq!(rules.round_ms, 0);
            assert_eq!(rules.transition_delay, 1);
            assert_eq!(host.events, [0x45ca70, 0x4158e0]);
            host.events.clear();
            assert_eq!(
                rules
                    .settled_transition(water, reduce, false, &mut host)
                    .unwrap(),
                SettledEnvironmentStep::Activated
            );
            assert_eq!(rules.words(), [0, 0, 1, 1]);
            assert_eq!(host.events.contains(&0x419), reduce);
            assert_eq!(host.events[0], 0x3e);
            assert_eq!(&host.events[host.events.len() - 2..], &[0x278, 50]);
            host.events.clear();
            assert_eq!(
                rules
                    .settled_transition(water, reduce, false, &mut host)
                    .unwrap(),
                SettledEnvironmentStep::WaterRequested
            );
            assert_eq!(host.events, [0x430, u32::from(water), 1]);
        }
    }
}
