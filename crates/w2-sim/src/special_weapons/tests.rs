use super::*;
use crate::test_support::Trace;

#[test]
fn full_physical_ids_and_dispatch_words_never_alias_a_narrowed_selector() {
    let ids = [35, 36, 39, 40, 43, 44, 47, 48];
    for (id, raw) in SpecialId::ALL.into_iter().zip(ids) {
        assert_eq!(id.raw(), raw);
        assert_eq!(SpecialId::from_raw(raw), Some(id));
    }
    assert_eq!(SpecialId::MbBomb.dispatch_words(), [3, 260, 0]);
    assert_ne!(SpecialId::MbBomb.dispatch_words(), [3, 4, 0]);
    for raw in [0, 1, 33, 38, 49, 255, 256 + 48, 0x1_0030, u32::MAX] {
        assert_eq!(SpecialId::from_raw(raw), None);
    }
}

#[test]
fn special_category_and_scoped_terrain_gate_preserve_all_eight_and_the_separate_sentinel() {
    for raw in -3..=49 {
        assert_eq!(
            is_special_category(raw),
            [-1, 35, 36, 39, 40, 43, 44, 47, 48].contains(&raw)
        );
    }
    for id in SpecialId::ALL {
        assert_eq!(
            special_pool_entry(id.raw() as i32, 0, 0),
            Some(SpecialPoolEntry::Weapon(id))
        );
        assert_eq!(special_pool_entry(id.raw() as i32, 0x100, 0), None);
        assert_eq!(
            special_pool_entry(id.raw() as i32, 1, 0x100),
            Some(SpecialPoolEntry::Weapon(id))
        );
    }
    assert_eq!(
        special_pool_entry(-1, 1, 0),
        Some(SpecialPoolEntry::Sentinel)
    );
    for raw in [0, 33, 38, 49, 0x10030, i32::MIN] {
        assert_eq!(special_pool_entry(raw, 0, u32::MAX), None);
    }
}

#[derive(Default)]
struct Host {
    ec: bool,
    calls: Trace<(u32, u32, u32), 16>,
    fail: Option<u32>,
    position: [i32; 2],
    waterline: i32,
    entry_mode: u32,
}
impl NuclearHost for Host {
    type Error = u32;
    fn actor_ec(&mut self) -> Result<bool, u32> {
        self.calls.push((0xec, 0, 0));
        Ok(self.ec)
    }
    fn water_request(&mut self, mode: u32, step: u32) -> Result<(), u32> {
        self.calls.push((0x430, mode, step));
        if self.fail == Some(0x430) {
            Err(0x430)
        } else {
            Ok(())
        }
    }
    fn environmental_request(&mut self, value: u32) -> Result<(), u32> {
        self.calls.push((0x431, value, 0));
        if self.fail == Some(0x431) {
            Err(0x431)
        } else {
            Ok(())
        }
    }
    fn effect(&mut self, id: u32) -> Result<(), u32> {
        self.calls.push((9, id, 0));
        Ok(())
    }
    fn enter_actor_state(&mut self, id: u32) -> Result<(), u32> {
        self.calls.push((0x80, id, 0));
        if id == 0x73 {
            enter_nuclear73(self)?;
        }
        Ok(())
    }
    fn finish_factory(&mut self) -> Result<(), u32> {
        self.calls.push((0x64, 1, 0));
        Ok(())
    }
}

impl NuclearEntryHost for Host {
    fn begin_environmental_action(&mut self) -> Result<(), u32> {
        self.calls.push((0x3f7, 0, 0));
        if self.fail == Some(0x3f7) {
            Err(0x3f7)
        } else {
            Ok(())
        }
    }
    fn position(&mut self) -> Result<crate::ground_step::GroundPosition, u32> {
        self.calls.push((0x5c, 0, 0));
        Ok(crate::ground_step::GroundPosition::new(
            self.position[0],
            self.position[1],
        ))
    }
    fn waterline(&mut self) -> Result<i32, u32> {
        self.calls.push((0x27c, 0, 0));
        Ok(self.waterline)
    }
    fn focus_marker(&mut self, position: crate::ground_step::GroundPosition) -> Result<(), u32> {
        self.calls
            .push((0x45cc70, position.x as u32, position.y as u32));
        if self.fail == Some(0x45cc70) {
            Err(0x45cc70)
        } else {
            Ok(())
        }
    }
    fn selected_descriptor_mode(&mut self) -> Result<u32, u32> {
        self.calls.push((0x6c, 0, 0));
        Ok(self.entry_mode)
    }
}

#[test]
fn nuclear_requests_and_alternate_entry_have_exact_order_and_full_mode_word() {
    let mut h = Host {
        ec: true,
        ..Host::default()
    };
    assert_eq!(
        dispatch_nuclear(0x10040, &mut h),
        Ok(NuclearDispatch::Requests)
    );
    assert_eq!(
        h.calls,
        [
            (0xec, 0, 0),
            (0x430, 0x10040, 10),
            (0x431, 10, 0),
            (9, 5, 0),
            (0x64, 1, 0)
        ]
    );
    let mut h = Host {
        entry_mode: 64,
        position: [13 << 16, 27 << 16],
        waterline: 696,
        ..Host::default()
    };
    assert_eq!(
        dispatch_nuclear(64, &mut h),
        Ok(NuclearDispatch::AlternateActor73)
    );
    assert_eq!(
        h.calls,
        [
            (0xec, 0, 0),
            (0x80, 0x73, 0),
            (0x3f7, 0, 0),
            (0x5c, 0, 0),
            (0x27c, 0, 0),
            (0x45cc70, 13 << 16, 696 << 16),
            (0x6c, 0, 0),
            (0x430, 64, 10),
            (0x431, 10, 0),
            (9, 5, 0),
            (0x64, 1, 0)
        ]
    );
}

#[test]
fn nuclear73_entry_uses_waterline_not_actor_y_and_retains_shift_and_full_mode_words() {
    for (waterline, expected_y) in [(-1, 0xffff0000), (0x10000, 0), (696, 696 << 16)] {
        let mut h = Host {
            position: [-13 << 16, 27 << 16],
            waterline,
            entry_mode: 0x10040,
            ..Host::default()
        };
        enter_nuclear73(&mut h).unwrap();
        assert_eq!(
            h.calls,
            [
                (0x3f7, 0, 0),
                (0x5c, 0, 0),
                (0x27c, 0, 0),
                (0x45cc70, (-13_i32 << 16) as u32, expected_y),
                (0x6c, 0, 0),
                (0x430, 0x10040, 10),
                (0x431, 10, 0),
                (9, 5, 0)
            ]
        );
        //Entry itself neither invokes common64(1) nor publishes the label.
        //Those belong to the outer factory and later73 principal respectively.
    }
}

#[test]
fn nuclear73_entry_failures_stop_before_later_receivers_and_factory_completion() {
    let mut h = Host {
        fail: Some(0x3f7),
        entry_mode: 64,
        ..Host::default()
    };
    assert_eq!(dispatch_nuclear(64, &mut h), Err(0x3f7));
    assert_eq!(h.calls, [(0xec, 0, 0), (0x80, 0x73, 0), (0x3f7, 0, 0)]);
    let mut h = Host {
        fail: Some(0x45cc70),
        entry_mode: 64,
        waterline: 696,
        ..Host::default()
    };
    assert_eq!(dispatch_nuclear(64, &mut h), Err(0x45cc70));
    assert_eq!(
        h.calls,
        [
            (0xec, 0, 0),
            (0x80, 0x73, 0),
            (0x3f7, 0, 0),
            (0x5c, 0, 0),
            (0x27c, 0, 0),
            (0x45cc70, 0, 696 << 16)
        ]
    );
}

#[test]
fn nuclear_admission_uses_full_current_action_words_without_making_ec_an_extra_gate() {
    let admitted = NuclearAdmission {
        selected_physical: 47,
        actor_mode: 0x65,
        action_enabled: 1,
        roster_guard: 0,
    };
    for mode in [0x65, 0x66, 0x67] {
        assert!(
            NuclearAdmission {
                actor_mode: mode,
                ..admitted
            }
            .accepts()
        );
    }
    for mode in [0, 0x64, 0x68, 0x69, 0x6a, 0x73, 0x83, 0x10065] {
        assert!(
            !NuclearAdmission {
                actor_mode: mode,
                ..admitted
            }
            .accepts()
        );
    }
    for selected in [0, 35, 44, 48, 0x1002f, u32::MAX] {
        assert!(
            !NuclearAdmission {
                selected_physical: selected,
                ..admitted
            }
            .accepts()
        );
    }
    assert!(
        !NuclearAdmission {
            action_enabled: 0,
            ..admitted
        }
        .accepts()
    );
    assert!(
        NuclearAdmission {
            action_enabled: 0x80000000,
            ..admitted
        }
        .accepts()
    );
    for guard in [-1, 1, i32::MAX] {
        assert!(
            !NuclearAdmission {
                roster_guard: guard,
                ..admitted
            }
            .accepts()
        );
    }
    //Both EC values reach42542d after this same admission; inventory quantity
    //and global special-pool policy are separate actual consuming owners.
}

#[test]
fn nuclear_receiver_failure_stops_before_later_requests_and_common_finalization() {
    let mut h = Host {
        ec: true,
        fail: Some(0x431),
        ..Host::default()
    };
    assert_eq!(dispatch_nuclear(64, &mut h), Err(0x431));
    assert_eq!(h.calls, [(0xec, 0, 0), (0x430, 64, 10), (0x431, 10, 0)]);
    // The host's containing tick stages these earlier provisional calls. The
    // pure dispatcher does not pretend it can commit or undo that owner.
}

#[test]
fn donkey_contact_blast_repeats_without_retiring_body_and_draws_at_zero_variation() {
    use crate::{
        ground_step::GroundPosition,
        random::{GameRandomStream, GameRandomStreams},
    };
    let profile = DonkeyContactProfile {
        edge_mask: 8,
        impulse_percent: 100,
        power: 100,
        variation_percent: 0,
    };
    let position = GroundPosition::new(13 << 16, 27 << 16);
    let mut random = GameRandomStreams::new(7);
    let initial = random;
    assert_eq!(profile.after_base_contact(2, position, &mut random), None);
    assert_eq!(random, initial);
    for _ in 0..3 {
        let mut expected = random;
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(
            profile.after_base_contact(3, position, &mut random),
            Some(DonkeyContactBlast {
                position,
                power: 100,
                impulse_percent: 100,
            })
        );
        assert_eq!(random, expected);
    }
    let before = random;
    assert_eq!(
        DonkeyContactProfile {
            power: 0,
            ..profile
        }
        .after_base_contact(3, position, &mut random),
        None
    );
    assert_eq!(random, before);
}

#[test]
fn nuclear73_waits_for_the_actual_predicate_then_enters_idle_before_its_label() {
    struct Principal {
        pending: bool,
        calls: Trace<u32, 3>,
    }
    impl Nuclear73Host for Principal {
        type Error = ();
        fn action_pending(&mut self) -> Result<bool, ()> {
            self.calls.push(0x45cd10);
            Ok(self.pending)
        }
        fn enter_idle65(&mut self) -> Result<(), ()> {
            self.calls.push(0x65);
            Ok(())
        }
        fn publish_actor_label(&mut self) -> Result<(), ()> {
            self.calls.push(0x418a80);
            Ok(())
        }
    }
    let mut host = Principal {
        pending: true,
        calls: Trace::new(),
    };
    assert_eq!(advance_nuclear73(&mut host), Ok(false));
    assert_eq!(host.calls, [0x45cd10]);
    host.pending = false;
    host.calls.clear();
    assert_eq!(advance_nuclear73(&mut host), Ok(true));
    assert_eq!(host.calls, [0x45cd10, 0x65, 0x418a80]);
}

#[test]
fn magic_reuses_the_ordinary_fixed_class1_action_with_its_target_and_two_ordered_draws() {
    use crate::{
        ground_step::GroundPosition,
        hotseat_match::{ShootingState, ShotEffect},
        random::{GameRandomStream, GameRandomStreams},
    };
    for facing in [-1, 1] {
        let mut shooting = ShootingState::new(2, false).unwrap();
        let mut random = GameRandomStreams::new(7);
        let mut expected = random;
        let voice = expected.next_u32(GameRandomStream::State1138);
        assert_eq!(
            shooting.begin_with_voice(66, &mut random),
            Some(if voice & 0x10000 == 0 { 0x34 } else { 0xe })
        );
        let position = GroundPosition::new(100 << 16, 50 << 16);
        let target = [900 << 16, 100 << 16];
        assert_eq!(
            shooting.advance_weapon(48, target, position, facing, [1, 2], &mut random),
            ShotEffect::None
        );
        let ShotEffect::Launch(packet) =
            shooting.advance_weapon(48, target, position, facing, [1, 2], &mut random)
        else {
            panic!("Magic Bullet must use the ordinary old-zero prefire boundary");
        };
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(random, expected);
        let charge = (66 << 16) / 100;
        assert_eq!(
            packet,
            [
                1,
                2,
                ((100 + 14 * facing) << 16) as u32,
                50 << 16,
                (charge * 24 * facing) as u32,
                0,
                target[0],
                target[1],
                0,
                30,
                3000
            ]
        );
        //This is only the accepted shared action/packet boundary. It neither
        //grants48stock nor substitutes another weapon's body or steering.
        assert_eq!(SpecialId::MagicBullet.dispatch_words(), [1, 7, 2]);
    }
}
