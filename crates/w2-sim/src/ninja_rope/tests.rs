use super::*;
use crate::test_support::Trace;

#[derive(Default)]
struct Host {
    calls: Trace<u32, 3>,
    fail_at: Option<usize>,
    phase: i32,
}
impl Host {
    fn record(&mut self, value: u32) -> Result<(), usize> {
        self.calls.push(value);
        if self.fail_at == Some(self.calls.len()) {
            Err(self.calls.len())
        } else {
            Ok(())
        }
    }
}
impl RopeEntryHost for Host {
    type Error = usize;
    fn provider(&mut self, resource: u32, aim: i32) -> Result<(), usize> {
        assert_eq!(resource, ENTRY_RESOURCE);
        self.phase = aim;
        self.record(1)
    }
    fn request_turn_busy(&mut self) -> Result<(), usize> {
        self.record(2)
    }
    fn publish_word(&mut self, _: RopeField, _: i32) -> Result<(), usize> {
        Ok(())
    }
    fn firing_sound(&mut self) -> Result<(), usize> {
        self.record(3)
    }
}
impl RopeAirborneHost for Host {
    fn stop_sound(&mut self) -> Result<(), usize> {
        self.record(4)
    }
}
fn words() -> RopeWords {
    RopeWords {
        word_224: 0,
        word_228: 91,
        word_22c: 81,
        word_230: 71,
        word_234: 420,
        word_238: 61,
        word_23c: 51,
    }
}
fn input(aim: i32, facing: i32, repeat: i8) -> RopeEntryInput {
    RopeEntryInput {
        aim_220: aim,
        facing_1a0: facing,
        repeat_setting: repeat,
    }
}

#[test]
fn final_entry_store_does_not_overwrite_an_immediate_receivers_changed_actor_words() {
    struct Immediate {
        live: RopeWords,
    }
    impl RopeEntryHost for Immediate {
        type Error = ();
        fn provider(&mut self, _: u32, _: i32) -> Result<(), ()> {
            Ok(())
        }
        fn request_turn_busy(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn publish_word(&mut self, field: RopeField, value: i32) -> Result<(), ()> {
            match field {
                RopeField::Word224 => self.live.word_224 = value,
                RopeField::Word228 => self.live.word_228 = value,
                RopeField::Word22c => self.live.word_22c = value,
                RopeField::Word230 => self.live.word_230 = value,
                RopeField::Word238 => self.live.word_238 = value,
                RopeField::Word23c => self.live.word_23c = value,
            }
            Ok(())
        }
        fn firing_sound(&mut self) -> Result<(), ()> {
            self.live.word_224 = -1;
            self.live.word_228 = -2;
            self.live.word_22c = -3;
            self.live.word_238 = -4;
            Ok(())
        }
    }
    let mut projected = words();
    let mut host = Immediate { live: projected };
    enter_rope(&mut projected, input(32768, 1, 2), &mut host).unwrap();
    assert_eq!(
        (
            host.live.word_224,
            host.live.word_228,
            host.live.word_22c,
            host.live.word_238
        ),
        (-1, -2, -3, -4)
    );
    assert_eq!(
        host.live.word_23c, 0,
        "only the original final23c store follows the receiver"
    );
}

#[test]
fn entry_preserves_signed_full_width_repeat_byte_and_weapon_override() {
    for byte in 0..=255_u8 {
        for weapon_override in [0, 1, -1, i32::MIN] {
            let mut state = words();
            state.word_224 = weapon_override;
            let mut host = Host::default();
            enter_rope(&mut state, input(7, 0, byte as i8), &mut host).unwrap();
            let signed = i32::from(byte as i8);
            assert_eq!(
                state.word_228,
                if weapon_override != 0 {
                    91
                } else if signed < 0 {
                    signed
                } else {
                    signed + 1
                }
            );
            assert_eq!(state.word_224, weapon_override);
            assert_eq!((state.word_22c, state.word_230, state.word_23c), (1, 0, 0));
            assert_eq!(host.calls, [1, 2, 3]);
        }
    }
}

#[test]
fn entry_reflects_before_signed_truncating_half_but_provider_uses_original_aim() {
    for aim in [i32::MIN, -131073, -3, -1, 0, 1, 3, 131071, 131072, i32::MAX] {
        for facing in [i32::MIN, -1, 0, 1, i32::MAX] {
            let mut state = words();
            let mut host = Host::default();
            enter_rope(&mut state, input(aim, facing, 0), &mut host).unwrap();
            assert_eq!(host.phase, aim);
            let direction = if facing < 0 {
                131072_i32.wrapping_sub(aim)
            } else {
                aim
            };
            assert_eq!(state.word_238, direction / 2, "aim={aim}, facing={facing}");
        }
    }
}

#[test]
fn airborne_refire_has_no_provider_clear_and_keeps_the_existing_23c_word() {
    let mut state = words();
    state.word_22c = 0;
    let mut host = Host::default();
    assert!(refire_airborne(&mut state, input(3, -1, 4), &mut host).unwrap());
    assert_eq!(host.calls, [4, 2, 3]);
    assert_eq!(
        (
            state.word_228,
            state.word_22c,
            state.word_230,
            state.word_238,
            state.word_23c
        ),
        (5, 1, 0, 65534, 51)
    );
}

#[test]
fn airborne_refire_guard_uses_full_zero_tests_without_spending_or_resetting() {
    for gate in [1, -1, i32::MIN, i32::MAX] {
        for offset in [0x224, 0x22c] {
            let mut state = words();
            state.word_22c = 0;
            if offset == 0x224 {
                state.word_224 = gate;
            } else {
                state.word_22c = gate;
            }
            let before = state;
            let mut host = Host::default();
            assert!(!refire_airborne(&mut state, input(0, 0, 1), &mut host).unwrap());
            assert_eq!(state, before);
            assert!(host.calls.is_empty());
        }
    }
}

#[test]
fn failed_entry_and_airborne_callbacks_retain_owned_words_and_report_exact_prefix() {
    for failed in 1..=3 {
        let mut state = words();
        let before = state;
        let mut host = Host {
            fail_at: Some(failed),
            ..Host::default()
        };
        assert_eq!(
            enter_rope(&mut state, input(1, 0, 0), &mut host),
            Err(failed)
        );
        assert_eq!(state, before);
        assert_eq!(&host.calls[..], &[1, 2, 3][..failed]);
    }
    for failed in 1..=3 {
        let mut state = words();
        state.word_22c = 0;
        let before = state;
        let mut host = Host {
            fail_at: Some(failed),
            ..Host::default()
        };
        assert_eq!(
            refire_airborne(&mut state, input(1, 0, 0), &mut host),
            Err(failed)
        );
        assert_eq!(state, before);
        assert_eq!(&host.calls[..], &[4, 2, 3][..failed]);
    }
    //Host side effects are explicitly provisional; the caller must roll back
    //its own movement/provider/journal/controller transaction on this error.
}

#[test]
fn remaining_shot_text_is_enabled_only_by_positive_original_signed_setting() {
    for byte in 0..=255_u8 {
        let setting = byte as i8;
        let state = words();
        assert_eq!(
            state.remaining_shot_text(setting),
            if setting > 0 { Some(91) } else { None }
        );
    }
}

#[test]
fn principal_uses_full_flying_and_selection_zero_tests_without_a_drop_dispatch() {
    for flying in [0, 1, -1, i32::MIN, i32::MAX] {
        for selected in [0, 1, u32::MAX] {
            let mut state = words();
            state.word_22c = flying;
            let before = state;
            assert_eq!(
                state.principal_mode(selected),
                if flying != 0 {
                    None
                } else if selected != 0 {
                    Some(0x67)
                } else {
                    Some(0x65)
                }
            );
            assert_eq!(state, before);
        }
    }
}
