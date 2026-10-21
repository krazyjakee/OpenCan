use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Store(Class1ThrowField, u32),
    Velocity,
    Position,
    Dispatch(GroundPosition, MotionVelocity),
    Reset,
}
struct Host {
    words: AttachedFireWords,
    velocity: MotionVelocity,
    position: GroundPosition,
    calls: Trace<Call, 16>,
    post_kind: Option<u32>,
    fail_dispatch: bool,
}
impl Host {
    fn new(velocity: MotionVelocity) -> Self {
        Self {
            words: AttachedFireWords {
                selected_168: 34,
                input_260: 1,
                discriminators: [1, 2, 2],
                uses_258: u32::MAX,
                aim_lock_23c: 9,
                charge_21c: -123,
                word_264: 8,
                word_268: 9,
            },
            velocity,
            position: GroundPosition::new(i32::MAX - 3, i32::MIN + 7),
            calls: Trace::new(),
            post_kind: None,
            fail_dispatch: false,
        }
    }
}
impl Class1ThrowHost for Host {
    type Error = &'static str;
    fn words(&self) -> Result<AttachedFireWords, Self::Error> {
        Ok(self.words)
    }
    fn write_word(&mut self, field: Class1ThrowField, value: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Store(field, value));
        match field {
            Class1ThrowField::AimLock23c => self.words.aim_lock_23c = value,
            Class1ThrowField::Word264 => self.words.word_264 = value,
            Class1ThrowField::Uses258 => self.words.uses_258 = value,
            Class1ThrowField::Word268 => self.words.word_268 = value,
            Class1ThrowField::Charge21c => self.words.charge_21c = value as i32,
        }
        Ok(())
    }
    fn velocity_60(&mut self) -> Result<MotionVelocity, Self::Error> {
        self.calls.push(Call::Velocity);
        Ok(self.velocity)
    }
    fn position_5c(&mut self) -> Result<GroundPosition, Self::Error> {
        self.calls.push(Call::Position);
        if let Some(kind) = self.post_kind {
            self.words.discriminators[1] = kind;
        }
        Ok(self.position)
    }
    fn descriptor_kind(&self) -> Result<u32, Self::Error> {
        Ok(self.words.discriminators[1])
    }
    fn dispatch(
        &mut self,
        position: GroundPosition,
        direction: MotionVelocity,
    ) -> Result<(), Self::Error> {
        self.calls.push(Call::Dispatch(position, direction));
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
fn actual_throw_prelude_wraps_uses_before_velocity_and_does_not_enter_a_charge_or_stop_again() {
    let mut host = Host::new(MotionVelocity { x: 0, y: -0x180000 });
    assert_eq!(throw_attached_class1(&mut host), Ok(true));
    assert_eq!(
        host.calls,
        [
            Call::Store(Class1ThrowField::AimLock23c, 0),
            Call::Store(Class1ThrowField::Word264, 1),
            Call::Store(Class1ThrowField::Uses258, 0),
            Call::Store(Class1ThrowField::Word268, 1),
            Call::Velocity,
            Call::Store(Class1ThrowField::Charge21c, 0x10000),
            Call::Position,
            Call::Dispatch(host.position, MotionVelocity { x: 0, y: -0x10000 }),
            Call::Reset
        ]
    );
}

#[test]
fn threshold_replaces_only_direction_and_keeps_uncapped_signed_charge() {
    for (velocity, expected_charge, direction) in [
        (
            MotionVelocity { x: 0, y: 0 },
            0,
            MotionVelocity { x: 0, y: 0x10000 },
        ),
        (
            MotionVelocity { x: 15719, y: 0 },
            654,
            MotionVelocity { x: 0, y: 0x10000 },
        ),
        (
            MotionVelocity { x: 15720, y: 0 },
            655,
            MotionVelocity { x: 0x10000, y: 0 },
        ),
        (
            MotionVelocity { x: -15720, y: 0 },
            655,
            MotionVelocity { x: -0x10000, y: 0 },
        ),
        (
            MotionVelocity { x: i32::MAX, y: 0 },
            i32::MAX / 24,
            MotionVelocity { x: 0x10000, y: 0 },
        ),
        (
            MotionVelocity { x: i32::MIN, y: 0 },
            i32::MIN / 24,
            MotionVelocity { x: 0, y: 0x10000 },
        ),
    ] {
        let mut host = Host::new(velocity);
        assert_eq!(throw_attached_class1(&mut host), Ok(true));
        assert_eq!(host.words.charge_21c, expected_charge);
        assert!(
            host.calls
                .contains(&Call::Dispatch(host.position, direction))
        );
    }
}

#[test]
fn muzzle_kind_is_reread_after_position_and_only_full_three_or_seven_offset_with_wrapping() {
    for kind in [0, 2, 3, 7, 0x10003, u32::MAX] {
        let mut host = Host::new(MotionVelocity { x: 0x180000, y: 0 });
        host.post_kind = Some(kind);
        throw_attached_class1(&mut host).unwrap();
        let direction = MotionVelocity { x: 0x10000, y: 0 };
        let expected = if matches!(kind, 3 | 7) {
            GroundPosition::new(host.position.x.wrapping_add(14 << 16), host.position.y)
        } else {
            host.position
        };
        assert!(host.calls.contains(&Call::Dispatch(expected, direction)));
    }
}

#[test]
fn direct_guards_keep_full_words_and_failure_does_not_reset_or_claim_rollback() {
    for discriminators in [[0, 2, 2], [1, 2, 1], [0x10001, 2, 2], [1, 2, 0x10002]] {
        let mut host = Host::new(MotionVelocity { x: 1, y: 2 });
        host.words.discriminators = discriminators;
        assert_eq!(throw_attached_class1(&mut host), Ok(false));
        assert!(host.calls.is_empty());
    }
    for guard in [0, 1] {
        let mut host = Host::new(MotionVelocity { x: 1, y: 2 });
        if guard == 0 {
            host.words.selected_168 = 0;
        } else {
            host.words.input_260 = 0;
        }
        assert_eq!(throw_attached_class1(&mut host), Ok(false));
        assert!(host.calls.is_empty());
    }
    let mut host = Host::new(MotionVelocity { x: 0, y: 0 });
    host.fail_dispatch = true;
    assert_eq!(throw_attached_class1(&mut host), Err("factory"));
    assert!(!host.calls.contains(&Call::Reset));
    assert_eq!(
        host.words.uses_258, 0,
        "outer owner must discard provisional stores on failure"
    );
}
