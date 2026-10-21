use super::*;
use crate::{
    ground_step::GroundPosition,
    hotseat_match::PlacementPool,
    random::{GameRandomStates, GameRandomStreams},
    test_support::Trace as Log,
};

#[derive(Default)]
struct Hazards {
    objects: Log<InitialHazard>,
    allocation_fails: bool,
}
impl InitialHazardHost for Hazards {
    type Error = ();
    fn construct_initial(&mut self, hazard: InitialHazard) -> Result<bool, ()> {
        self.objects.push(hazard);
        Ok(!self.allocation_fails)
    }
}

fn hazard_options(count: u8, delay_byte: u8, oil_drums: u8) -> InitialHazardOptions {
    InitialHazardOptions {
        count,
        delay_byte,
        oil_drums,
    }
}

#[test]
fn initial_empty_pool_consumes_one_30c8_draw_but_zero_count_consumes_none() {
    let mut pool = PlacementPool::new(&[]).unwrap();
    let mut random = GameRandomStreams::new(0);
    let mut host = Hazards::default();
    assert_eq!(
        spawn_initial_hazards(hazard_options(0, 255, 0), &mut pool, &mut random, &mut host),
        Ok(0)
    );
    assert_eq!(random.states(), GameRandomStreams::new(0).states());
    assert_eq!(
        spawn_initial_hazards(hazard_options(1, 255, 0), &mut pool, &mut random, &mut host),
        Ok(0)
    );
    assert_eq!(
        random.states(),
        GameRandomStates {
            state_30c8: 1_013_904_223,
            state_113c: 0,
            state_1138: 0
        }
    );
    assert!(host.objects.is_empty());
}

#[test]
fn initial_negative_delay_uses_full_draw_modulo_and_empty_next_attempt_keeps_chronology() {
    for delay_byte in [128, 254, 255] {
        let mut pool = PlacementPool::new(&[0x0010_0020]).unwrap();
        let mut random = GameRandomStreams::new(0);
        let mut host = Hazards::default();
        assert_eq!(
            spawn_initial_hazards(
                hazard_options(2, delay_byte, 0),
                &mut pool,
                &mut random,
                &mut host
            ),
            Ok(1)
        );
        assert_eq!(
            host.objects,
            [InitialHazard {
                kind: InitialHazardKind::Mine,
                position: GroundPosition::new(16 << 16, 32 << 16),
                fuse_ms: 2762
            }]
        );
        assert_eq!(
            random.states(),
            GameRandomStates {
                state_30c8: 3_519_870_697,
                state_113c: 0,
                state_1138: 0
            }
        );
        assert!(pool.remaining().is_empty());
        let state = host.objects[0].mine_state().unwrap();
        assert_eq!(state.dud_protected, 0);
        assert_eq!(state.profile.trigger_radius, 48);
        assert_eq!(state.profile.proximity_mask, 0x1600);
        assert_eq!(state.profile.blast_power, 50);
        assert_eq!(state.profile.arming_ms, 0);
        assert_eq!(state.response_88, 1);
    }
}

#[test]
fn oil_allocation_failure_still_removes_key_and_draws_unused_negative_timer() {
    let mut pool = PlacementPool::new(&[0x0010_0020, 0x0030_0040]).unwrap();
    let mut random = GameRandomStreams::new(0);
    let mut host = Hazards {
        allocation_fails: true,
        ..Default::default()
    };
    assert_eq!(
        spawn_initial_hazards(hazard_options(1, 128, 2), &mut pool, &mut random, &mut host),
        Ok(0)
    );
    assert_eq!(host.objects[0].kind, InitialHazardKind::OilDrum);
    assert_eq!(host.objects[0].fuse_ms, 2762);
    assert!(host.objects[0].mine_state().is_none());
    assert_eq!(
        host.objects[0].packet(),
        [0, 0, 16 << 16, 32 << 16, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(pool.remaining(), [0x0030_0040]);
    assert_eq!(
        random.states(),
        GameRandomStates {
            state_30c8: 1_196_435_762,
            state_113c: 0,
            state_1138: 0
        }
    );
}

#[test]
fn ordinary_crate_weights_skip_signed_negative_stock_and_priority_replaces_even_zero_weight() {
    let mut inventory = [0_u8; 49];
    inventory[1] = 128;
    inventory[2] = 255;
    let mut weights = [0; 49];
    weights[1] = 100;
    weights[2] = 100;
    weights[3] = 1;
    weights[4] = 2;
    let mut flags = [false; 49];
    flags[5] = true;
    let pool = CrateCandidates::ordinary(CrateCandidateInputs {
        inventory: &inventory,
        weights: &weights,
        priority_flags: &flags,
        priority_phase: false,
    })
    .unwrap();
    assert_eq!(
        pool.entries(),
        [(CrateChoice::Weapon(3), 1), (CrateChoice::Weapon(4), 2)]
    );
    assert_eq!(pool.select(21844), Ok(Some(CrateChoice::Weapon(3))));
    assert_eq!(pool.select(21845), Ok(Some(CrateChoice::Weapon(4))));
    let boosted = CrateCandidates::ordinary(CrateCandidateInputs {
        inventory: &inventory,
        weights: &weights,
        priority_flags: &flags,
        priority_phase: true,
    })
    .unwrap();
    assert_eq!(
        boosted.entries().last(),
        Some(&(CrateChoice::Weapon(5), 400))
    );
}

#[test]
fn special_candidate_sentinel_is_distinct_and_thresholds_mask_argument() {
    let pool = CrateCandidates::special(|raw| matches!(raw, 35 | 43));
    assert_eq!(
        pool.entries(),
        [
            (CrateChoice::Sentinel, 1),
            (CrateChoice::Weapon(35), 1),
            (CrateChoice::Weapon(43), 1)
        ]
    );
    assert_eq!(pool.select(0xffff_5554), Ok(Some(CrateChoice::Sentinel)));
    assert_eq!(pool.select(21845), Ok(Some(CrateChoice::Weapon(35))));
    assert_eq!(pool.select(43690), Ok(Some(CrateChoice::Weapon(43))));
    assert_eq!(pool.select(u32::MAX), Ok(Some(CrateChoice::Weapon(43))));
    let mut invalid = CrateCandidates::default();
    assert_eq!(
        invalid.insert(CrateChoice::Weapon(0), 1),
        Err(CrateCandidateError::InvalidWeapon(0))
    );
    assert_eq!(
        invalid.insert(CrateChoice::Weapon(49), 1),
        Err(CrateCandidateError::InvalidWeapon(49))
    );
    assert_eq!(invalid.insert(CrateChoice::Weapon(1), 0), Ok(false));
    assert_eq!(invalid.insert(CrateChoice::Weapon(1), 2), Ok(true));
    assert_eq!(invalid.insert(CrateChoice::Weapon(1), 9), Ok(false));
    assert_eq!(invalid.select(0), Ok(Some(CrateChoice::Weapon(1))));
}

#[test]
fn crate_health_bag_deals_without_replacement_then_recycles_in_dealt_order() {
    let mut bag = CrateHealthBag::default();
    let mut result: Log<_> = Log::new();
    for draw in [5, 0, 0, 0, 0, 0] {
        result.push(bag.draw(draw));
    }
    assert_eq!(result, [1, 0, 0, 0, 0, 0]);
    assert_eq!(bag.words()[..7], [1, 0, 0, 0, 0, 0, 6]);
    assert_eq!(bag.draw(0), 1);
}

mod bodies;
mod breakup;
mod drops;
mod lifecycle;
mod pickup;
mod points;
mod position;

#[test]
fn original_priority_switch_uses_physical_ids_including39_without_special_aliases() {
    for (physical, flag) in CRATE_PRIORITY_FLAGS.into_iter().enumerate() {
        assert_eq!(flag, matches!(physical, 19 | 20 | 39 | 43));
    }
    let mut weights = [0; 49];
    weights[35] = 9;
    let candidates = CrateCandidates::ordinary(CrateCandidateInputs {
        inventory: &[0; 49],
        weights: &weights,
        priority_flags: &CRATE_PRIORITY_FLAGS,
        priority_phase: true,
    })
    .unwrap();
    assert_eq!(
        candidates.entries(),
        [
            (CrateChoice::Weapon(19), 400),
            (CrateChoice::Weapon(20), 400),
            (CrateChoice::Weapon(35), 9),
            (CrateChoice::Weapon(39), 400),
            (CrateChoice::Weapon(43), 400)
        ]
    );
}
