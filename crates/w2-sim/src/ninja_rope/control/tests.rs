use super::*;
use crate::test_support::Trace;

struct Host {
    words: RopeControlWords,
    blocked: bool,
    calls: Trace<u32, 8>,
    fail_enter: bool,
}
impl Host {
    fn new() -> Self {
        Self {
            words: RopeControlWords {
                mode_8c: 0x65,
                selected_168: 29,
                input_260: 1,
                discriminators: DISCRIMINATORS,
            },
            blocked: false,
            calls: Trace::new(),
            fail_enter: false,
        }
    }
}
impl RopeControlHost for Host {
    type Error = &'static str;
    fn words(&self) -> Result<RopeControlWords, Self::Error> {
        Ok(self.words)
    }
    fn roster_blocked(&mut self) -> Result<bool, Self::Error> {
        self.calls.push(0x415ed0);
        Ok(self.blocked)
    }
    fn fire_words(&mut self, values: [u32; 3]) -> Result<(), Self::Error> {
        assert_eq!(values, [0, 1, 1]);
        self.calls.push(0x21c);
        Ok(())
    }
    fn stop_sound(&mut self) -> Result<(), Self::Error> {
        self.calls.push(0x45bee0);
        Ok(())
    }
    fn enter(&mut self, mode: u32) -> Result<(), Self::Error> {
        self.calls.push(mode);
        if self.fail_enter {
            Err("entry failure")
        } else {
            Ok(())
        }
    }
}
impl RopeEntryHost for Host {
    type Error = &'static str;
    fn provider(&mut self, _: u32, _: i32) -> Result<(), Self::Error> {
        panic!("repeat must retain provider")
    }
    fn request_turn_busy(&mut self) -> Result<(), Self::Error> {
        self.calls.push(0x45bf10);
        Ok(())
    }
    fn publish_word(&mut self, field: RopeField, _: i32) -> Result<(), Self::Error> {
        self.calls.push(match field {
            RopeField::Word230 => 0x230,
            RopeField::Word22c => 0x22c,
            _ => panic!("unrelated repeat store"),
        });
        Ok(())
    }
    fn firing_sound(&mut self) -> Result<(), Self::Error> {
        self.calls.push(0x36);
        Ok(())
    }
}

#[test]
fn ordinary_fire_proves_current_guards_before_roster_and_has_no_launch_debit() {
    for mode in 0x60..=0x7b {
        for selected in [0, 1, u32::MAX] {
            for input in [0, 1, 0x100] {
                let mut host = Host::new();
                host.words.mode_8c = mode;
                host.words.selected_168 = selected;
                host.words.input_260 = input;
                let admitted = matches!(mode, 0x65..=0x67) && selected != 0 && input != 0;
                assert_eq!(begin_rope_use(&mut host), Ok(admitted));
                if admitted {
                    assert_eq!(host.calls, [0x415ed0, 0x21c, 0x45bee0, 0x70]);
                } else {
                    assert!(host.calls.is_empty());
                }
            }
        }
    }
    let mut host = Host::new();
    host.blocked = true;
    assert_eq!(begin_rope_use(&mut host), Ok(false));
    assert_eq!(host.calls, [0x415ed0]);
    for dispatch in [[4, 6, 0], [4, 5, 1], [2, 0, 1], [1, 5, 0]] {
        let mut host = Host::new();
        host.words.discriminators = dispatch;
        assert_eq!(begin_rope_use(&mut host), Ok(false));
        assert!(host.calls.is_empty());
    }
}

#[test]
fn repeated_swing_retains_direction_provider_and_signed_count_without_selected_input_guards() {
    for count in [i32::MIN, -1, 0, 1, i32::MAX] {
        for active in [0, 1, -1] {
            for flying in [0, 1, -1] {
                let mut words = RopeWords {
                    word_224: active,
                    word_228: count,
                    word_22c: flying,
                    word_230: 399,
                    word_238: -7,
                    word_23c: 99,
                    ..RopeWords::new()
                };
                let before = words;
                let mut host = Host::new();
                host.words.selected_168 = 0;
                host.words.input_260 = 0;
                let admitted = active != 0 && count != 0 && flying == 0;
                assert_eq!(repeat_swing_shot(&mut words, 0x72, &mut host), Ok(admitted));
                if admitted {
                    assert_eq!(host.calls, [0x45bf10, 0x230, 0x22c, 0x36]);
                    assert_eq!(
                        words,
                        RopeWords {
                            word_230: 0,
                            word_22c: 1,
                            ..before
                        }
                    );
                } else {
                    assert_eq!(words, before);
                    assert!(host.calls.is_empty());
                }
            }
        }
    }
}

#[test]
fn common_entry_failure_returns_before_any_later_control_work_and_needs_outer_rollback() {
    let mut host = Host::new();
    host.fail_enter = true;
    assert_eq!(begin_rope_use(&mut host), Err("entry failure"));
    assert_eq!(host.calls, [0x415ed0, 0x21c, 0x45bee0, 0x70]);
}
