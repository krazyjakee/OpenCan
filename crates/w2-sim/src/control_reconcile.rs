//! Selected post-branch control reconciliation from original41e08c..41e18b.
//! Predicate, entry and ground-angle services are explicit caller-owned inputs.

use crate::ground_step::GroundPosition;
use crate::worm_movement::{WormMovementServices, WormMovementWords};
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReconcileWords {
    pub word_188: i32,
    pub word_1a4: i32,
}

pub trait ReconcileServices: WormMovementServices {
    /// Observe actual current words at the original virtual+f0 boundary.
    /// No velocity, awake-state or supplied flag meaning is inferred here.
    fn active(&mut self, words: &WormMovementWords) -> Result<bool, Self::Error>;
    /// Virtual+44's raw successful output, or its zero-result/unused output.
    /// The position is the caller's saved pre-principal-branch getter result.
    fn ground_angle(
        &mut self,
        position: GroundPosition,
        limit: i32,
    ) -> Result<Option<i32>, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconcileError<E> {
    UnsupportedMode(u32),
    Service(E),
}
impl<E> From<E> for ReconcileError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for ReconcileError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedMode(mode) => {
                write!(f, "unsupported control reconciliation mode {mode:#x}")
            }
            Self::Service(error) => write!(f, "control reconciliation service: {error}"),
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for ReconcileError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            _ => None,
        }
    }
}

/// Reconcile only full current modes65/66/75/76/77/7b after their principal work.
///
/// Modes65/66/75/77 request7b when the active predicate is true;76/7b request65
/// when it is false. The common predicate is called AGAIN, using post-entry
/// actual words, only if full18c is nonzero. If then inactive, ask ground-angle
/// at the supplied saved snapshot position with limit8. Some(angle) clears18c
/// and stores188; None stores188=0 but retains18c. It never rereads current pose
/// to replace that saved argument after an entry changes the actor position.
///
/// Finally multiply raw facing1a0 by188 with low32 wrapping. Exact1a4=-1 resets
/// at product>=0; exact1 resets at<=0; exact0 changes only at signed strict
/// +/-0x547a. Every other complete1a4 word is retained. Scope ends before
/// original41e18c's context-boundary work; no provider phase or clock advances.
/// Both owners publish together on success. Earlier external service effects
/// survive errors unless the enclosing owner stages those services too.
pub fn control_reconcile<S: ReconcileServices>(
    words: &mut WormMovementWords,
    extra: &mut ReconcileWords,
    snapshot_position: GroundPosition,
    services: &mut S,
) -> Result<(), ReconcileError<S::Error>> {
    let mode = words.body.contact.landing.entry.word_8c;
    if !matches!(mode, 0x65..=0x7e) {
        return Err(ReconcileError::UnsupportedMode(mode));
    }
    let mut next = *words;
    let mut next_extra = *extra;
    let active = if matches!(mode, 0x6f | 0x78 | 0x79) {
        false
    } else {
        services.active(&next)?
    };
    let requested = match mode {
        0x72 | 0x76 | 0x7a | 0x7b | 0x7c..=0x7e if !active => Some(0x65),
        0x65 | 0x66 | 0x74 | 0x75 | 0x77 if active => Some(0x7b),
        _ => None,
    };
    if let Some(mode) = requested {
        services.enter(&mut next, mode)?;
    }
    if next.body.contact.landing.entry.word_18c != 0 && !services.active(&next)? {
        match services.ground_angle(snapshot_position, 8)? {
            Some(angle) => {
                next.body.contact.landing.entry.word_18c = 0;
                next_extra.word_188 = angle;
            }
            None => next_extra.word_188 = 0,
        }
    }
    let slope = (next.body.contact.word_1a0 as i32).wrapping_mul(next_extra.word_188);
    match next_extra.word_1a4 {
        -1 if slope >= 0 => next_extra.word_1a4 = 0,
        1 if slope <= 0 => next_extra.word_1a4 = 0,
        0 if slope > 0x547a => next_extra.word_1a4 = 1,
        0 if slope < -0x547a => next_extra.word_1a4 = -1,
        _ => {}
    }
    *words = next;
    *extra = next_extra;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_contact::BodyContactParameters;
    use crate::dry_motion_update::DryMotionWords;
    use crate::ground_step::GroundStep;
    use crate::motion_step::MotionVelocity;
    use crate::provider_phase::{ProviderPhaseEntry, ProviderPhaseState};
    use crate::test_support::ZERO_RECONCILE;
    use crate::worm_contact::WormContactWords;
    use crate::worm_landing::WormLandingWords;
    use crate::worm_movement::WormControlWords;
    use crate::worm_state_entry::WormStateEntryWords;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Call {
        Active(WormMovementWords),
        Enter(WormMovementWords, u32),
        Ground(GroundPosition, i32),
    }
    struct Services {
        calls: [Option<Call>; 4],
        count: usize,
        active: [Result<bool, &'static str>; 2],
        active_count: usize,
        angle: Result<Option<i32>, &'static str>,
        fail_entry: bool,
        entry_position: Option<GroundPosition>,
    }
    impl Services {
        fn new(first: bool, second: bool) -> Self {
            Self {
                calls: [None; 4],
                count: 0,
                active: [Ok(first), Ok(second)],
                active_count: 0,
                angle: Ok(Some(0)),
                fail_entry: false,
                entry_position: None,
            }
        }
        fn record(&mut self, call: Call) {
            self.calls[self.count] = Some(call);
            self.count += 1;
        }
    }
    impl WormMovementServices for Services {
        type Error = &'static str;
        fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error> {
            self.record(Call::Enter(*words, mode));
            // Explicit synthetic service: tests the reconciliation caller's
            // ordering/ownership, not the original state-entry implementation.
            words.body.contact.landing.entry.word_8c = mode;
            if let Some(position) = self.entry_position {
                words.body.contact.landing.position = position;
            }
            if self.fail_entry {
                words.control.word_274 = u32::MAX;
                Err("entry")
            } else {
                Ok(())
            }
        }
        fn ground(&mut self, _: GroundPosition, _: i32, _: i32) -> Result<GroundStep, Self::Error> {
            panic!("unexpected ground search")
        }
        fn accept_position(&mut self, _: GroundPosition) -> Result<bool, Self::Error> {
            panic!("unexpected position setter")
        }
        fn coefficients(&mut self, _: u32) -> Result<[i32; 2], Self::Error> {
            panic!("unexpected coefficients")
        }
        fn queue_resource(&mut self, _: &mut WormMovementWords, _: u32) -> Result<(), Self::Error> {
            panic!("unexpected resource queue")
        }
    }
    impl ReconcileServices for Services {
        fn active(&mut self, words: &WormMovementWords) -> Result<bool, Self::Error> {
            self.record(Call::Active(*words));
            let index = self.active_count;
            self.active_count += 1;
            self.active[index]
        }
        fn ground_angle(
            &mut self,
            position: GroundPosition,
            limit: i32,
        ) -> Result<Option<i32>, Self::Error> {
            self.record(Call::Ground(position, limit));
            self.angle
        }
    }
    fn words(mode: u32) -> WormMovementWords {
        let row = ProviderPhaseEntry {
            phase_c: 0x87654321,
            resource_8: 0,
            rate_10: -7,
            loop_14: u32::MAX,
            divisor_18: 0,
        };
        WormMovementWords {
            body: DryMotionWords {
                contact: WormContactWords {
                    landing: WormLandingWords {
                        entry: WormStateEntryWords {
                            word_78: 9,
                            word_8c: mode,
                            word_a0: 0x10000,
                            word_104: 0,
                            word_130: 0x12345678,
                            word_134: 2,
                            word_138: 3,
                            word_154: 0x85,
                            word_18c: 0,
                            word_210: 0xdeadbeef,
                            word_22c: 0,
                            word_2a0: 0,
                            velocity_y: -0x222,
                        },
                        position: GroundPosition::new(0x12345, -0x56789),
                        velocity_x: 0x111,
                        angle_d4: 0x80000000,
                        angular_velocity_e0: -7,
                        wake_f4: 0x87654321,
                        word_224: 7,
                        word_228: 9,
                    },
                    parameters: BodyContactParameters {
                        horizontal_scale: 0x10000,
                        vertical_scale: 0,
                        tangent_scale: -1,
                    },
                    response_word_88: 1,
                    contact_velocity: MotionVelocity { x: 0x6666, y: -1 },
                    word_19c: u32::MAX,
                    word_1a0: 1,
                },
                word_84: 1,
                word_90: 0,
                word_98: 0xf333,
                word_a4: 0,
                word_a8: 0x10000,
                word_7c: 0xe46200,
                word_128: 1,
                word_f8: 0,
                word_fc: 5,
                word_100: 7,
            },
            control: WormControlWords {
                word_94: 0x10000,
                word_13c: 0,
                word_144: 0,
                word_14c: 0,
                word_1cc: 0,
                word_1dc: -1,
                word_1e0: u32::MAX,
                word_1e4: 0x12345,
                word_214: -7,
                word_218: i32::MIN,
                word_270: 1,
                word_274: 0,
            },
            provider: ProviderPhaseState {
                current: row,
                pending_tail_1c: 15,
                cursor_20: 3,
                entries: [row; 16],
            },
        }
    }

    #[test]
    fn exact_selected_mode_routes_and_zero18c_skip_the_second_predicate() {
        for mode in [0x65, 0x66, 0x75, 0x76, 0x77, 0x7b] {
            for active in [false, true] {
                let mut actor = words(mode);
                let before = actor;
                let mut extra = ZERO_RECONCILE;
                let mut service = Services::new(active, false);
                control_reconcile(
                    &mut actor,
                    &mut extra,
                    before.body.contact.landing.position,
                    &mut service,
                )
                .unwrap();
                let requested = if matches!(mode, 0x76 | 0x7b) {
                    if !active { Some(0x65) } else { None }
                } else if active {
                    Some(0x7b)
                } else {
                    None
                };
                assert_eq!(service.calls[0], Some(Call::Active(before)));
                assert_eq!(service.active_count, 1);
                let mut expected = before;
                if let Some(next) = requested {
                    assert_eq!(service.count, 2);
                    assert_eq!(service.calls[1], Some(Call::Enter(before, next)));
                    expected.body.contact.landing.entry.word_8c = next;
                } else {
                    assert_eq!(service.count, 1);
                }
                assert_eq!(actor, expected);
                assert_eq!(extra, ZERO_RECONCILE);
            }
        }
    }

    #[test]
    fn common_predicate_observes_post_entry_mode_and_ground_uses_saved_position() {
        for angle in [Some(0x547b), None] {
            let mut actor = words(0x75);
            actor.body.contact.landing.entry.word_18c = 0x80000000;
            let before = actor;
            let saved = GroundPosition::new(-0x1234567, 0x7654321);
            let moved = GroundPosition::new(0x77777777, i32::MIN);
            let mut extra = ReconcileWords {
                word_188: 0x76543210,
                word_1a4: 0,
            };
            let mut service = Services::new(true, false);
            service.entry_position = Some(moved);
            service.angle = Ok(angle);
            control_reconcile(&mut actor, &mut extra, saved, &mut service).unwrap();
            let mut post_entry = before;
            post_entry.body.contact.landing.entry.word_8c = 0x7b;
            post_entry.body.contact.landing.position = moved;
            assert_eq!(
                service.calls,
                [
                    Some(Call::Active(before)),
                    Some(Call::Enter(before, 0x7b)),
                    Some(Call::Active(post_entry)),
                    Some(Call::Ground(saved, 8))
                ]
            );
            assert_eq!(actor.body.contact.landing.position, moved);
            assert_eq!(
                actor.body.contact.landing.entry.word_18c,
                if angle.is_some() { 0 } else { 0x80000000 }
            );
            assert_eq!(extra.word_188, angle.unwrap_or(0));
            assert_eq!(extra.word_1a4, if angle.is_some() { 1 } else { 0 });
        }
        let mut actor = words(0x76);
        actor.body.contact.landing.entry.word_18c = u32::MAX;
        let mut extra = ReconcileWords {
            word_188: 1,
            word_1a4: 1,
        };
        let mut service = Services::new(true, true);
        control_reconcile(
            &mut actor,
            &mut extra,
            GroundPosition { x: 0, y: 0 },
            &mut service,
        )
        .unwrap();
        assert_eq!(service.count, 2);
        assert_eq!(actor.body.contact.landing.entry.word_18c, u32::MAX);
        assert_eq!(
            extra,
            ReconcileWords {
                word_188: 1,
                word_1a4: 1
            }
        );
    }

    #[test]
    fn facing_product_wraps_and_only_exact_raw_sign_states_use_strict_thresholds() {
        for facing in [i32::MIN, -1, 0, 1, i32::MAX] {
            for angle in [-0x547b, -0x547a, -1, 0, 1, 0x547a, 0x547b, i32::MAX] {
                for state in [-1, 0, 1, 2, i32::MIN] {
                    let mut actor = words(0x65);
                    actor.body.contact.word_1a0 = facing as u32;
                    let before = actor;
                    let mut extra = ReconcileWords {
                        word_188: angle,
                        word_1a4: state,
                    };
                    let product = (i64::from(facing) * i64::from(angle)) as i32;
                    let expected = match state {
                        -1 if product >= 0 => 0,
                        1 if product <= 0 => 0,
                        0 if product > 0x547a => 1,
                        0 if product < -0x547a => -1,
                        _ => state,
                    };
                    control_reconcile(
                        &mut actor,
                        &mut extra,
                        GroundPosition { x: 0, y: 0 },
                        &mut Services::new(false, false),
                    )
                    .unwrap();
                    assert_eq!(actor, before);
                    assert_eq!(
                        extra,
                        ReconcileWords {
                            word_188: angle,
                            word_1a4: expected
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn early_and_late_errors_retain_full_owners_while_service_prefix_survives() {
        for failure in 0..4 {
            let mut actor = words(0x75);
            actor.body.contact.landing.entry.word_18c = 1;
            let before = actor;
            let mut extra = ReconcileWords {
                word_188: i32::MIN,
                word_1a4: 0x10001,
            };
            let before_extra = extra;
            let mut service = Services::new(true, false);
            match failure {
                0 => service.active[0] = Err("active"),
                1 => service.fail_entry = true,
                2 => service.active[1] = Err("active"),
                _ => service.angle = Err("angle"),
            }
            assert!(matches!(
                control_reconcile(
                    &mut actor,
                    &mut extra,
                    GroundPosition { x: 0, y: 0 },
                    &mut service
                ),
                Err(ReconcileError::Service(_))
            ));
            assert_eq!(actor, before);
            assert_eq!(extra, before_extra);
            assert_eq!(service.count, failure + 1);
        }
        // Full modes65..=7e, including73/78, are supported. Their full-word
        //aliases and both immediate range boundaries must still fail early.
        for mode in [
            0,
            0x64,
            0x7f,
            0x1006c,
            0x10073,
            0x10078,
            0x10065,
            0x8000007b,
            u32::MAX,
        ] {
            let mut actor = words(mode);
            let before = actor;
            let mut extra = ReconcileWords {
                word_188: 7,
                word_1a4: -1,
            };
            let before_extra = extra;
            let mut service = Services::new(false, false);
            assert_eq!(
                control_reconcile(
                    &mut actor,
                    &mut extra,
                    GroundPosition { x: 0, y: 0 },
                    &mut service
                ),
                Err(ReconcileError::UnsupportedMode(mode))
            );
            assert_eq!(actor, before);
            assert_eq!(extra, before_extra);
            assert_eq!(service.count, 0);
        }
    }
}
