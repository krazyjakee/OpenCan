use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Stop,
    Throw,
    Deploy,
    Tool,
    Words(AttachedFireWords),
    Dispatch,
    Reset,
}
struct Host {
    words: AttachedFireWords,
    after_stop: Option<AttachedFireWords>,
    calls: Trace<Call, 8>,
    fail_dispatch: bool,
}
impl Host {
    fn new(discriminators: [u32; 3]) -> Self {
        Self {
            words: AttachedFireWords {
                selected_168: u32::MAX,
                input_260: 0x100,
                discriminators,
                uses_258: u32::MAX,
                aim_lock_23c: 99,
                charge_21c: -123,
                word_264: 8,
                word_268: 9,
            },
            after_stop: None,
            calls: Trace::new(),
            fail_dispatch: false,
        }
    }
}
impl AttachedFireHost for Host {
    type Error = &'static str;
    fn words(&self) -> Result<AttachedFireWords, Self::Error> {
        Ok(self.words)
    }
    fn stop_sound(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Stop);
        if let Some(words) = self.after_stop {
            self.words = words;
        }
        Ok(())
    }
    fn throw_423060(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Throw);
        Ok(())
    }
    fn deploy_423190(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Deploy);
        Ok(())
    }
    fn tool_4232d0(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Tool);
        Ok(())
    }
    fn class3_words(&mut self, words: AttachedFireWords) -> Result<(), Self::Error> {
        self.calls.push(Call::Words(words));
        self.words = words;
        Ok(())
    }
    fn dispatch_class3(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Dispatch);
        if self.fail_dispatch {
            Err("factory")
        } else {
            Ok(())
        }
    }
    fn reset_419480(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Reset);
        Ok(())
    }
}

#[test]
fn exact_selector_tables_route_only_admitted_full_word_classes_modes_and_tool_kinds() {
    for class in [0, 1, 2, 3, 4, 5, 0x10004, u32::MAX] {
        for kind in 0..=20 {
            for mode in [0, 1, 2, 0x10002, u32::MAX] {
                let mut host = Host::new([class, kind, mode]);
                let outcome = attached_fire(&mut host).unwrap();
                let expected = match (class, kind, mode) {
                    (1, _, 2) => AttachedFireOutcome::ThrownClass1,
                    (2, _, _) => AttachedFireOutcome::DeployedClass2,
                    (3, _, _) => AttachedFireOutcome::DispatchedClass3,
                    (4, 7 | 10 | 15 | 16, _) => AttachedFireOutcome::UsedClass4,
                    _ => AttachedFireOutcome::Ignored,
                };
                assert_eq!(outcome, expected);
                if outcome == AttachedFireOutcome::Ignored {
                    assert!(host.calls.is_empty());
                } else {
                    assert_eq!(host.calls[0], Call::Stop);
                    assert_eq!(
                        host.calls
                            .iter()
                            .filter(|call| **call == Call::Stop)
                            .count(),
                        1
                    );
                }
            }
        }
    }
}

#[test]
fn current_rope_and_bungee_fire_are_noops_and_zero_guards_emit_nothing() {
    for dispatch in [[4, 5, 0], [4, 6, 0], [4, 12, 0], [1, 2, 1]] {
        let mut host = Host::new(dispatch);
        assert_eq!(attached_fire(&mut host), Ok(AttachedFireOutcome::Ignored));
        assert!(host.calls.is_empty());
    }
    for selector in [true, false] {
        let mut host = Host::new([2, 0, 1]);
        if selector {
            host.words.selected_168 = 0;
        } else {
            host.words.input_260 = 0;
        }
        assert_eq!(attached_fire(&mut host), Ok(AttachedFireOutcome::Ignored));
        assert!(host.calls.is_empty());
    }
}

#[test]
fn class3_rereads_after_stop_wraps_uses_and_dispatches_before_unconditional_reset() {
    let mut host = Host::new([3, 70, 501]);
    assert_eq!(
        attached_fire(&mut host),
        Ok(AttachedFireOutcome::DispatchedClass3)
    );
    let expected = AttachedFireWords {
        uses_258: 0,
        aim_lock_23c: 0,
        charge_21c: 0,
        word_264: 1,
        word_268: 1,
        ..host.words
    };
    assert_eq!(
        host.calls,
        [
            Call::Stop,
            Call::Words(expected),
            Call::Dispatch,
            Call::Reset
        ]
    );
    for operand in [0, 1, 2] {
        let mut host = Host::new([3, 0, 500]);
        let mut changed = host.words;
        match operand {
            0 => changed.selected_168 = 0,
            1 => changed.input_260 = 0,
            _ => changed.discriminators[0] = 2,
        }
        host.after_stop = Some(changed);
        assert_eq!(attached_fire(&mut host), Ok(AttachedFireOutcome::Ignored));
        assert_eq!(host.calls, [Call::Stop]);
    }
}

#[test]
fn synchronous_class3_failure_never_resets_or_detaches_and_requires_whole_owner_rollback() {
    let mut host = Host::new([3, 0, 500]);
    host.fail_dispatch = true;
    assert_eq!(attached_fire(&mut host), Err("factory"));
    assert_eq!(host.calls.last(), Some(&Call::Dispatch));
    assert!(!host.calls.contains(&Call::Reset));
    assert_eq!(
        host.words.uses_258, 0,
        "provisional cells are discarded by the outer owner"
    );
}
