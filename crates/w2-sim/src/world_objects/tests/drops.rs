fn empty_state() -> CrateDropState {
    CrateDropState {
        ordinary_count: 0,
        special_count: 0,
        last_special_counter: 0,
        health_bag: CrateHealthBag::default(),
    }
}

use super::*;

struct Host {
    draws: Log<u32>,
    calls: Log<&'static str>,
    health: [i32; 2],
    ordinary: CrateCandidates,
    special: CrateCandidates,
    assisted: Option<GroundPosition>,
    allocation: bool,
    contents: Log<CrateContents>,
}
impl Host {
    fn new(draws: &[u32]) -> Self {
        let mut ordinary = CrateCandidates::default();
        ordinary.insert(CrateChoice::Weapon(1), 1).unwrap();
        Self {
            draws: draws.iter().copied().collect(),
            calls: Log::default(),
            health: [100, 100],
            ordinary,
            special: CrateCandidates::special(|raw| matches!(raw, 35 | 43)),
            assisted: None,
            allocation: true,
            contents: Log::default(),
        }
    }
}
impl CrateDropHost for Host {
    type Error = &'static str;
    fn draw_1138(&mut self) -> Result<u32, Self::Error> {
        self.calls.push("draw");
        self.draws.pop_front().ok_or("unexpected extra random draw")
    }
    fn registered_teams(&self) -> u32 {
        2
    }
    fn team_health(&self, team: u32) -> i32 {
        self.health[team as usize - 1]
    }
    fn assisted_position(&mut self, _team: u32) -> Result<Option<GroundPosition>, Self::Error> {
        self.calls.push("assisted");
        Ok(self.assisted)
    }
    fn random_position(&mut self) -> Result<Option<GroundPosition>, Self::Error> {
        self.calls.push("random_position");
        Ok(Some(GroundPosition::new(100 << 16, -128 << 16)))
    }
    fn ordinary_candidates(&self, _team: u32) -> Result<CrateCandidates, CrateCandidateError> {
        Ok(self.ordinary)
    }
    fn special_candidates(&self) -> CrateCandidates {
        self.special
    }
    fn is_special(&self, selector: i32) -> bool {
        [-1, 35, 43].contains(&selector)
    }
    fn quantity(&self, choice: CrateChoice) -> u32 {
        if choice == CrateChoice::Sentinel {
            0
        } else if choice == CrateChoice::Weapon(1) {
            3
        } else {
            1
        }
    }
    fn announce_weapon_crate(&mut self, _team: u32, _selector: i32) -> Result<(), Self::Error> {
        self.calls.push("announce");
        Ok(())
    }
    fn construct_crate(
        &mut self,
        _position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Result<bool, Self::Error> {
        self.calls.push(if forced {
            "construct_forced"
        } else {
            "construct"
        });
        self.contents.push(contents);
        Ok(self.allocation)
    }
    fn finish_drop(&mut self) -> Result<(), Self::Error> {
        self.calls.push("finish");
        Ok(())
    }
}
impl ForcedCrateHost for Host {
    fn forced_position(&mut self) -> Result<Option<GroundPosition>, Self::Error> {
        self.calls.push("forced_position");
        Ok(self.assisted)
    }
}
fn settings() -> CrateDropSettings {
    CrateDropSettings {
        chance: 100,
        intelligence_chance: 0,
        health_difference: 10,
        secrets_enabled: 1,
    }
}
fn context() -> CrateDropContext {
    CrateDropContext {
        team: 1,
        live_crates: 0,
        accepted_counter: 0,
        team_guard: 0,
        sudden_death: false,
    }
}

#[test]
fn absent_team_or_five_live_crates_skip_all_draws_and_failed_chance_keeps_both_chance_draws() {
    for context in [
        CrateDropContext {
            team: 0,
            ..context()
        },
        CrateDropContext {
            live_crates: 5,
            ..context()
        },
    ] {
        let mut host = Host::new(&[]);
        assert_eq!(
            drop_turn_crate(&mut empty_state(), settings(), context, &mut host),
            Ok(CrateDropOutcome::None)
        );
        assert!(host.calls.is_empty());
    }
    let mut host = Host::new(&[0, 0]);
    assert_eq!(
        drop_turn_crate(
            &mut empty_state(),
            CrateDropSettings {
                chance: 0,
                ..settings()
            },
            context(),
            &mut host
        ),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(host.calls, ["draw", "draw"]);
}

#[test]
fn ordinary_weapon_drop_draws_and_announces_before_failed_allocation_without_reverting_attempt() {
    let mut host = Host::new(&[0, 0, 0, 0]);
    host.allocation = false;
    let mut state = empty_state();
    assert_eq!(
        drop_turn_crate(&mut state, settings(), context(), &mut host),
        Ok(CrateDropOutcome::Attempted {
            position: GroundPosition::new(100 << 16, -128 << 16),
            contents: CrateContents {
                selector: 1,
                quantity: 3
            },
            allocated: false
        })
    );
    assert_eq!(
        host.calls,
        [
            "draw",
            "draw",
            "random_position",
            "draw",
            "draw",
            "announce",
            "construct",
            "finish"
        ]
    );
    assert_eq!(state.ordinary_count, 1);
    assert_eq!(state.special_count, 0);
    assert!(host.draws.is_empty());
}

#[test]
fn assistance_doubles_threshold_tries_target_then_random_and_forces_only_ordinary_health() {
    let mut host = Host::new(&[0, 99, 0, 0]);
    host.health = [100, 500];
    let mut state = empty_state();
    let outcome = drop_turn_crate(
        &mut state,
        CrateDropSettings {
            chance: 50,
            intelligence_chance: 100,
            ..settings()
        },
        context(),
        &mut host,
    )
    .unwrap();
    assert!(matches!(
        outcome,
        CrateDropOutcome::Attempted {
            contents: CrateContents {
                selector: 0,
                quantity: 1
            },
            ..
        }
    ));
    assert_eq!(
        host.calls,
        [
            "draw",
            "draw",
            "assisted",
            "random_position",
            "draw",
            "draw",
            "construct",
            "finish"
        ]
    );
    assert_eq!(state.ordinary_count, 0);
    let mut negative = Host::new(&[0, 99]);
    negative.health = [100, 500];
    assert_eq!(
        drop_turn_crate(
            &mut empty_state(),
            CrateDropSettings {
                chance: 50,
                intelligence_chance: 100,
                ..settings()
            },
            CrateDropContext {
                team_guard: -1,
                ..context()
            },
            &mut negative
        ),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(negative.calls, ["draw", "draw"]);
}

#[test]
fn secret_cooldown_is_strict_and_success_preserves_special_payload_through_health_ticket() {
    let mut host = Host::new(&[0, 0, 0, 0x00ffff00, 5]);
    let mut state = CrateDropState {
        ordinary_count: 5,
        last_special_counter: 1,
        ..empty_state()
    };
    let outcome = drop_turn_crate(
        &mut state,
        settings(),
        CrateDropContext {
            accepted_counter: 9002,
            ..context()
        },
        &mut host,
    )
    .unwrap();
    assert!(matches!(
        outcome,
        CrateDropOutcome::Attempted {
            contents: CrateContents {
                selector: 43,
                quantity: 1
            },
            ..
        }
    ));
    assert_eq!(state.special_count, 1);
    assert_eq!(state.ordinary_count, 5);
    assert_eq!(state.last_special_counter, 9002);
    assert!(host.draws.is_empty());
    let mut at_boundary = Host::new(&[0, 0, 0, 0]);
    let mut before = CrateDropState {
        ordinary_count: 5,
        last_special_counter: 1,
        ..empty_state()
    };
    drop_turn_crate(
        &mut before,
        settings(),
        CrateDropContext {
            accepted_counter: 9001,
            ..context()
        },
        &mut at_boundary,
    )
    .unwrap();
    assert_eq!(before.special_count, 0);
    assert_eq!(before.ordinary_count, 6);
    assert_eq!(
        at_boundary
            .calls
            .iter()
            .filter(|call| **call == "draw")
            .count(),
        4
    );
}

#[test]
fn empty_candidate_selection_draw_is_retained_and_sudden_death_rejects_health_before_ticket() {
    let mut host = Host::new(&[0, 0, 123, 0]);
    host.ordinary = CrateCandidates::default();
    let result = drop_turn_crate(&mut empty_state(), settings(), context(), &mut host).unwrap();
    assert!(matches!(
        result,
        CrateDropOutcome::Attempted {
            contents: CrateContents {
                selector: 0,
                quantity: 1
            },
            ..
        }
    ));
    assert!(host.draws.is_empty());
    let mut scripted = Host::new(&[0, 0, 123]);
    scripted.ordinary = CrateCandidates::default();
    assert_eq!(
        drop_turn_crate(
            &mut empty_state(),
            settings(),
            CrateDropContext {
                sudden_death: true,
                ..context()
            },
            &mut scripted
        ),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(scripted.calls, ["draw", "draw", "random_position", "draw"]);
    assert!(scripted.contents.is_empty());
}

#[test]
fn forced_special_drop_uses_separate_shifted_bag_and_constructor_mode_after_exact_timer() {
    let mut state = ForcedCrateState {
        remaining: 2,
        delay_ms: 40,
        bag: SpecialCrateBag::new(|raw| matches!(raw, 35 | 43)),
    };
    let mut host = Host::new(&[0x200]);
    host.assisted = Some(GroundPosition::new(10 << 16, 20 << 16));
    host.allocation = false;
    assert_eq!(
        advance_forced_crates(&mut state, &mut host),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(state.delay_ms, 20);
    assert_eq!(host.calls, ["finish"]);
    let outcome = advance_forced_crates(&mut state, &mut host).unwrap();
    assert_eq!(
        outcome,
        CrateDropOutcome::Attempted {
            position: GroundPosition::new(10 << 16, 20 << 16),
            contents: CrateContents {
                selector: 43,
                quantity: 1
            },
            allocated: false
        }
    );
    assert_eq!(state.remaining, 1);
    assert_eq!(state.delay_ms, 4000);
    assert_eq!(state.bag.dealt(), [CrateChoice::Weapon(43)]);
    assert_eq!(
        host.calls,
        [
            "finish",
            "finish",
            "draw",
            "forced_position",
            "construct_forced",
            "finish"
        ]
    );
}

#[test]
fn failed_forced_position_consumes_ticket_and_stops_schedule_without_constructing() {
    let mut state = ForcedCrateState {
        remaining: 2,
        delay_ms: 0,
        bag: SpecialCrateBag::new(|raw| raw == 35),
    };
    let mut host = Host::new(&[0x100]);
    assert_eq!(
        advance_forced_crates(&mut state, &mut host),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(state.remaining, 0);
    assert_eq!(state.delay_ms, 4000);
    assert_eq!(state.bag.dealt(), [CrateChoice::Weapon(35)]);
    assert_eq!(host.calls, ["finish", "draw", "forced_position"]);
    assert!(host.contents.is_empty());
    assert_eq!(
        advance_forced_crates(&mut state, &mut host),
        Ok(CrateDropOutcome::None)
    );
    assert_eq!(host.calls, ["finish", "draw", "forced_position"]);
}

#[test]
fn special_bag_recycles_dealt_order_and_constructor_capacity_is_strictly_less_than_sixteen() {
    let mut bag = SpecialCrateBag::new(|raw| matches!(raw, 35 | 43));
    assert_eq!(bag.draw(0x200), Some(CrateChoice::Weapon(43)));
    assert_eq!(bag.draw(0), Some(CrateChoice::Sentinel));
    assert_eq!(bag.draw(0), Some(CrateChoice::Weapon(35)));
    assert!(bag.dealt().is_empty());
    assert_eq!(
        bag.available(),
        [
            CrateChoice::Weapon(43),
            CrateChoice::Sentinel,
            CrateChoice::Weapon(35)
        ]
    );
    assert_eq!(SpecialCrateBag::new(|_| true).available().len(), 15);
}

/// 43c1fd: during sudden death the health bag is never drawn, so neither a
/// ticket nor team assistance turns the chosen weapon into a health crate.
#[test]
fn sudden_death_keeps_the_weapon_crate_and_skips_the_health_bag() {
    let mut host = Host::new(&[0, 99, 0]);
    host.health = [100, 500];
    let mut state = empty_state();
    let outcome = drop_turn_crate(
        &mut state,
        CrateDropSettings {
            chance: 50,
            intelligence_chance: 100,
            ..settings()
        },
        CrateDropContext {
            sudden_death: true,
            ..context()
        },
        &mut host,
    )
    .unwrap();
    assert!(matches!(
        outcome,
        CrateDropOutcome::Attempted {
            contents: CrateContents {
                selector: 1,
                quantity: 3
            },
            ..
        }
    ));
    assert_eq!(state.health_bag, empty_state().health_bag);
    assert_eq!(state.ordinary_count, 1);
    assert!(host.draws.is_empty());
}
