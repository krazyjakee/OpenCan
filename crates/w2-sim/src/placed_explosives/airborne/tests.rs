use super::*;
use crate::ground_step::GroundPosition;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Stop,
    Publish(Class2DropWords),
    Dispatch([u32; 11]),
    Repeat(u32, u32),
    Reset,
}

struct Host {
    words: Class2DropWords,
    input: DeploymentInput,
    /// One invocation emits at most stop, publish, dispatch, repeat and reset;
    /// an unexpected sixth event fails rather than truncating.
    calls: Trace<Call, 5>,
    after: Option<Class2DropWords>,
    fail_dispatch: bool,
}
impl Host {
    fn new(family: PlacedFamily) -> Self {
        Self {
            words: Class2DropWords {
                selected_168: 7,
                input_260: 1,
                descriptor_64: 2,
                descriptor_68: 0,
                word_298: 6,
                aim_lock_23c: 9,
                charge_21c: 123,
                uses_258: u32::MAX,
                word_264: 8,
                word_268: 9,
            },
            input: DeploymentInput {
                family,
                position: GroundPosition::new(0x1234567, -0x2345678),
                facing: 1,
                identity: [3, 4],
                auxiliary: [5, 6],
                fixed_power_percent: 999,
                fuse_selector: 2,
                bounce_selector: 1,
            },
            calls: Trace::new(),
            after: None,
            fail_dispatch: false,
        }
    }
}
impl Class2DropHost for Host {
    type Error = &'static str;
    fn words(&self) -> Result<Class2DropWords, Self::Error> {
        Ok(self.words)
    }
    fn stop_sound(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Stop);
        Ok(())
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), Self::Error> {
        self.words = words;
        self.calls.push(Call::Publish(words));
        Ok(())
    }
    fn deployment_input(&self, family: PlacedFamily) -> Result<DeploymentInput, Self::Error> {
        assert_eq!(family, self.input.family);
        Ok(self.input)
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), Self::Error> {
        self.calls.push(Call::Dispatch(packet));
        if self.fail_dispatch {
            return Err("factory failed");
        }
        if let Some(after) = self.after {
            self.words = after;
        }
        Ok(())
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Repeat(selected, count));
        Ok(())
    }
    fn reset_419480(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Reset);
        Ok(())
    }
}

#[test]
fn immediate_class2_rope_drop_uses_the_actual_origin_and_no_charge_or_rope_clock() {
    for family in [
        PlacedFamily::Dynamite,
        PlacedFamily::DeployableMine,
        PlacedFamily::MingVase,
    ] {
        let mut host = Host::new(family);
        let expected = deployment_packet(DeploymentInput {
            fixed_power_percent: 5,
            ..host.input
        })
        .unwrap();
        assert!(drop_class2(&mut host, family, 5).unwrap());
        let Call::Publish(words) = host.calls[1] else {
            panic!("missing actor prelude")
        };
        assert_eq!(
            (
                words.aim_lock_23c,
                words.charge_21c,
                words.uses_258,
                words.word_264,
                words.word_268
            ),
            (0, 0xccc, 0, 1, 1)
        );
        assert_eq!(
            host.calls,
            [
                Call::Stop,
                Call::Publish(words),
                Call::Dispatch(expected),
                Call::Reset
            ]
        );
        assert_eq!(
            [expected[2] as i32, expected[3] as i32],
            [host.input.position.x, host.input.position.y]
        );
    }
}

#[test]
fn full_raw_guard_words_block_without_sound_packets_or_use_changes() {
    for field in [0x168, 0x260, 0x64] {
        let family = PlacedFamily::DeployableMine;
        let mut host = Host::new(family);
        match field {
            0x168 => host.words.selected_168 = 0,
            0x260 => host.words.input_260 = 0,
            _ => host.words.descriptor_64 = 4,
        }
        let before = host.words;
        assert!(!drop_class2(&mut host, family, 5000).unwrap());
        assert_eq!(host.words, before);
        assert!(host.calls.is_empty());
    }
    let mut host = Host::new(PlacedFamily::HolyGrenade);
    assert!(!drop_class2(&mut host, PlacedFamily::HolyGrenade, 5).unwrap());
    assert!(host.calls.is_empty(), "Holy keeps its actual class1 route");
}

#[test]
fn synchronous_factory_changes_control_post_dispatch_repeat_and_reset_reads() {
    let family = PlacedFamily::Dynamite;
    let mut host = Host::new(family);
    let mut after = host.words;
    after.selected_168 = u32::MAX;
    after.descriptor_68 = 5;
    after.word_298 = 255;
    after.word_268 = 2;
    host.after = Some(after);
    assert!(drop_class2(&mut host, family, 5).unwrap());
    assert_eq!(host.calls.last(), Some(&Call::Repeat(u32::MAX, 255)));
    assert!(!host.calls.contains(&Call::Reset));
    let mut host = Host::new(family);
    after.selected_168 = 0;
    after.word_268 = 1;
    host.after = Some(after);
    assert!(drop_class2(&mut host, family, 5).unwrap());
    assert_eq!(host.calls.last(), Some(&Call::Reset));
    assert!(
        !host
            .calls
            .iter()
            .any(|call| matches!(call, Call::Repeat(_, _)))
    );
}

#[test]
fn mine_charge_never_reads_arming_setting_and_mode2_retains_wrapped_fixed_power() {
    for fixed in [i32::MIN, -101, -1, 0, 5, 255, i32::MAX] {
        for family in [PlacedFamily::Dynamite, PlacedFamily::DeployableMine] {
            let mut host = Host::new(family);
            assert!(drop_class2(&mut host, family, fixed).unwrap());
            let Call::Publish(words) = host.calls[1] else {
                panic!("prelude")
            };
            assert_eq!(
                words.charge_21c,
                if family == PlacedFamily::DeployableMine {
                    0xccc
                } else {
                    fixed.wrapping_shl(16) / 100
                }
            );
        }
    }
}

#[test]
fn factory_failure_never_runs_completion_and_requires_the_real_outer_owner_rollback() {
    let family = PlacedFamily::DeployableMine;
    let mut host = Host::new(family);
    host.fail_dispatch = true;
    assert_eq!(drop_class2(&mut host, family, 5), Err("factory failed"));
    assert_eq!(
        host.words.uses_258, 0,
        "provisional state belongs to outer rollback"
    );
    assert!(!host.calls.contains(&Call::Reset));
    assert_eq!(host.calls.len(), 3);
}

#[test]
fn direct423190_entry_after_attached_stop_never_stops_twice_and_keeps_its_own_guards() {
    for family in [
        PlacedFamily::Dynamite,
        PlacedFamily::DeployableMine,
        PlacedFamily::MingVase,
    ] {
        let mut host = Host::new(family);
        assert_eq!(deploy_class2(&mut host, family, 5), Ok(true));
        assert!(!host.calls.contains(&Call::Stop));
        assert!(matches!(host.calls[0], Call::Publish(_)));
        assert!(matches!(host.calls[1], Call::Dispatch(_)));
        let mut blocked = Host::new(family);
        blocked.words.input_260 = 0;
        assert_eq!(deploy_class2(&mut blocked, family, 5), Ok(false));
        assert!(blocked.calls.is_empty());
    }
}
