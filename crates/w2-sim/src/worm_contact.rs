//! Complete selected mode-0x7b/edge-3 worm contact composition.
//!
//! The original landing prefix at `0x418f60` can return before base response.
//! Its clear path performs the supported base response and raw +0x19c/+0x1a0
//! suffix. Contact discovery, other states/edges, scheduling and contacted-body
//! ownership remain with the caller.

use core::fmt;

use crate::body_contact::{BodyContactError, BodyContactParameters, body_contact};
use crate::motion_step::MotionVelocity;
use crate::worm_landing::{
    WormLandingDisposition, WormLandingError, WormLandingServices, WormLandingWords, worm_landing,
};
use crate::worm_state_entry::WormStateEntryOutcome;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormContactWords {
    pub landing: WormLandingWords,
    pub parameters: BodyContactParameters,
    pub response_word_88: u32,
    /// The distinct contacted body's raw +0xd8/+0xdc pair.
    pub contact_velocity: MotionVelocity,
    pub word_19c: u32,
    pub word_1a0: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WormContactOutcome {
    Landed {
        entry_outcome: WormStateEntryOutcome,
    },
    Reflected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WormContactError<E> {
    Landing(WormLandingError<E>),
    Base(BodyContactError),
}

impl<E: fmt::Display> fmt::Display for WormContactError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Landing(error) => write!(formatter, "worm contact landing: {error}"),
            Self::Base(error) => write!(formatter, "worm contact base response: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for WormContactError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Landing(error) => Some(error),
            Self::Base(error) => Some(error),
        }
    }
}

/// Resolve the supported contact through actual landing and base-response APIs.
///
/// `worm_landing` checks full mode 0x7b, full edge 3 and zero +0x2a0 before
/// effects. Its hard landing retains the entry outcome and returns immediately:
/// no contact-velocity threshold or 19c/1a0 update runs. Its clear path uses
/// actual current velocity after position requests, applies `body_contact` to
/// both bodies, then compares unsigned wrapping counter268-minus-19c with 10.
/// Only a strictly larger elapsed word permits the signed X comparisons:
/// below -0x6666 writes 1a0=0xffffffff; above 0x6666 writes 1a0=1. Either write
/// stores the supplied counter in 19c. Equality retains both words.
///
/// The caller guarantees distinct bodies and contacted-body +0x28 returning
/// zero, as required by `body_contact`, and commits returned contact velocity
/// to that body. These are explicit profile obligations, not inferred identity
/// or collision rules. Service errors retain preceding mutations/effects.
pub fn worm_contact<S: WormLandingServices>(
    words: &mut WormContactWords,
    raw_edge: u32,
    context_9d1d: u8,
    accepted_counter_268: u32,
    services: &mut S,
) -> Result<WormContactOutcome, WormContactError<S::Error>> {
    match worm_landing(&mut words.landing, raw_edge, context_9d1d, services)
        .map_err(WormContactError::Landing)?
    {
        WormLandingDisposition::Landed { entry_outcome } => {
            Ok(WormContactOutcome::Landed { entry_outcome })
        }
        WormLandingDisposition::ContinueBase { raw_edge, .. } => {
            let response = body_contact(
                words.landing.velocity(),
                words.contact_velocity,
                raw_edge,
                words.response_word_88,
                words.parameters,
            )
            .map_err(WormContactError::Base)?;
            words.landing.set_velocity(response.velocity);
            words.contact_velocity = response.contact_velocity;
            if accepted_counter_268.wrapping_sub(words.word_19c) > 10 {
                if response.velocity.x < -0x6666 {
                    words.word_1a0 = u32::MAX;
                    words.word_19c = accepted_counter_268;
                }
                if response.velocity.x > 0x6666 {
                    words.word_1a0 = 1;
                    words.word_19c = accepted_counter_268;
                }
            }
            Ok(WormContactOutcome::Reflected)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_step::GroundPosition;
    use crate::test_support::UNIT_CONTACT as IDENTITY;
    use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

    const ONE: i32 = 0x1_0000;

    struct Services {
        answers: [Result<u32, &'static str>; 2],
        position_count: usize,
        positions: [Option<(WormLandingWords, GroundPosition)>; 2],
        entry_count: usize,
        pair_velocity: Option<i32>,
        pushed: Option<u32>,
        fail_pair: bool,
    }

    impl Services {
        fn new(first: u32, second: u32) -> Self {
            Self {
                answers: [Ok(first), Ok(second)],
                position_count: 0,
                positions: [None; 2],
                entry_count: 0,
                pair_velocity: None,
                pushed: None,
                fail_pair: false,
            }
        }

        fn entry(&mut self) -> Result<(), &'static str> {
            self.entry_count += 1;
            Ok(())
        }
    }

    impl WormStateEntryServices for Services {
        type Error = &'static str;

        fn get_sprite_pair(
            &mut self,
            actor: &WormStateEntryWords,
        ) -> Result<[u32; 2], Self::Error> {
            self.entry_count += 1;
            self.pair_velocity = Some(actor.velocity_y);
            if self.fail_pair {
                Err("pair stopped")
            } else {
                Ok([0, u32::MAX])
            }
        }

        fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry()
        }

        fn push_sprite(&mut self, _: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
            self.pushed = Some(word);
            self.entry()
        }

        fn remove_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry()
        }

        fn insert_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry()
        }

        fn free_word(&mut self, _: &WormStateEntryWords, _: u32) -> Result<(), Self::Error> {
            self.entry()
        }

        fn register_state(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            _: u32,
        ) -> Result<(), Self::Error> {
            self.entry()
        }

        fn state_flag(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            _: u32,
        ) -> Result<u32, Self::Error> {
            self.entry_count += 1;
            Ok(0xdead_beef)
        }
    }

    impl WormLandingServices for Services {
        fn accept_position(
            &mut self,
            actor: &WormLandingWords,
            requested: GroundPosition,
        ) -> Result<u32, Self::Error> {
            let index = self.position_count;
            self.positions[index] = Some((*actor, requested));
            self.position_count += 1;
            self.answers[index]
        }
    }

    fn words() -> WormContactWords {
        WormContactWords {
            landing: WormLandingWords {
                entry: WormStateEntryWords {
                    word_78: 9,
                    word_8c: 0x7b,
                    word_a0: 0x8765_4321,
                    word_104: 0,
                    word_130: u32::MAX,
                    word_134: 0x1234_5678,
                    word_138: 0x9abc_def0,
                    word_154: 0x8000_0000,
                    word_18c: u32::MAX,
                    word_210: 0xfeed_cafe,
                    word_22c: 0x8000_0000,
                    word_2a0: 0,
                    velocity_y: 2 * ONE,
                },
                position: GroundPosition::new(-0x12345, 0x56789),
                velocity_x: 3 * ONE,
                angle_d4: 0xfedc_ba98,
                angular_velocity_e0: -0x1234,
                wake_f4: u32::MAX,
                word_224: 0x1234_5678,
                word_228: 0x9abc_def0,
            },
            parameters: IDENTITY,
            response_word_88: 1,
            contact_velocity: MotionVelocity { x: 0x6665, y: 0 },
            word_19c: 7,
            word_1a0: 0x8000_0000,
        }
    }

    fn prefix_only(mut words: WormContactWords) -> WormContactWords {
        words.landing.word_224 = 0;
        words.landing.word_228 = 0;
        words.landing.entry.word_22c = 0;
        words
    }

    #[test]
    fn blocked_landing_skips_contact_threshold_and_counter_suffix() {
        let mut actor = words();
        actor.landing.entry.velocity_y = 0x6_0000;
        actor.parameters = BodyContactParameters {
            horizontal_scale: 0,
            vertical_scale: 0,
            tangent_scale: 0,
        };
        let original = actor;
        let mut services = Services::new(0, 0);
        let outcome = worm_contact(&mut actor, 3, 0xff, 1000, &mut services).unwrap();
        assert_eq!(
            outcome,
            WormContactOutcome::Landed {
                entry_outcome: WormStateEntryOutcome {
                    state_flag_return: 0xdead_beef
                }
            }
        );
        assert_eq!(services.position_count, 1);
        assert_eq!(services.entry_count, 5);
        assert_eq!(services.pair_velocity, Some(0x6_0000));
        assert_eq!(services.pushed, Some(0x22));
        assert_eq!(actor.landing.entry.word_8c, 0x77);
        assert_eq!(actor.landing.velocity_x, 0);
        assert_eq!(actor.landing.entry.velocity_y, 0);
        assert_eq!(actor.landing.angular_velocity_e0, 0);
        assert_eq!(actor.contact_velocity, original.contact_velocity);
        assert_eq!(actor.word_19c, original.word_19c);
        assert_eq!(actor.word_1a0, original.word_1a0);
        assert_eq!(actor.landing.angle_d4, original.landing.angle_d4);
        assert_eq!(actor.landing.wake_f4, original.landing.wake_f4);
    }

    #[test]
    fn accepted_path_reflects_both_bodies_and_suffix_uses_post_response_x() {
        let mut actor = words();
        actor.landing.velocity_x = -3 * ONE;
        actor.parameters.tangent_scale = -0x8000;
        actor.parameters.vertical_scale = 0x1_8000;
        let original = actor;
        let mut services = Services::new(0x8000_0000, u32::MAX);
        assert_eq!(
            worm_contact(&mut actor, 3, 0, 18, &mut services),
            Ok(WormContactOutcome::Reflected)
        );
        assert_eq!(actor.landing.velocity_x, ONE + 0x8000);
        assert_eq!(actor.landing.entry.velocity_y, -3 * ONE);
        assert_eq!(actor.contact_velocity, MotionVelocity { x: 0, y: 0 });
        assert_eq!(actor.word_19c, 18);
        assert_eq!(actor.word_1a0, 1);
        assert_eq!(services.entry_count, 0);
        assert_eq!(services.position_count, 2);
        assert_eq!(actor.landing.position, original.landing.position);
        assert_eq!(actor.landing.wake_f4, 0);
        assert_eq!(actor.landing.angle_d4, original.landing.angle_d4);
        assert_eq!(
            actor.landing.angular_velocity_e0,
            original.landing.angular_velocity_e0
        );
        assert_eq!(
            actor.landing.entry.word_130,
            original.landing.entry.word_130
        );
    }

    #[test]
    fn rejected_restoration_retains_shifted_pose_and_still_runs_real_base_response() {
        for response_word in [0, 1, 0x100, 0x8000_0000, u32::MAX] {
            let mut actor = words();
            actor.response_word_88 = response_word;
            let original = actor;
            let mut services = Services::new(u32::MAX, 0);
            assert_eq!(
                worm_contact(&mut actor, 3, 0, 7, &mut services),
                Ok(WormContactOutcome::Reflected)
            );
            assert_eq!(
                actor.landing.position,
                GroundPosition::new(
                    original.landing.position.x,
                    original.landing.position.y.wrapping_add(ONE)
                )
            );
            assert_eq!(actor.landing.velocity_x, original.landing.velocity_x);
            assert_eq!(
                actor.landing.entry.velocity_y,
                -original.landing.entry.velocity_y
            );
            assert_eq!(actor.contact_velocity, MotionVelocity { x: 0, y: 0 });
            assert_eq!(actor.word_19c, original.word_19c);
            assert_eq!(actor.word_1a0, original.word_1a0);
        }
    }

    #[test]
    fn actor_and_contact_stop_thresholds_are_independent() {
        let mut actor = words();
        actor.parameters.tangent_scale = 0;
        actor.parameters.vertical_scale = 0;
        actor.contact_velocity = MotionVelocity { x: -0x6666, y: 0 };
        let original = actor;
        let mut services = Services::new(1, 1);
        worm_contact(&mut actor, 3, 0, u32::MAX, &mut services).unwrap();
        assert_eq!(actor.landing.velocity_x, 0);
        assert_eq!(actor.landing.entry.velocity_y, 0);
        assert_eq!(actor.contact_velocity, original.contact_velocity);
        assert_eq!(actor.word_19c, original.word_19c);
        assert_eq!(actor.word_1a0, original.word_1a0);
    }

    #[test]
    fn suffix_thresholds_are_strict_signed_and_elapsed_is_unsigned_wrapping() {
        for velocity_x in [-0x6667, -0x6666, -0x6665, 0, 0x6665, 0x6666, 0x6667] {
            for elapsed in [0_u32, 10, 11, 0x8000_0000, u32::MAX] {
                let mut actor = words();
                actor.landing.velocity_x = velocity_x;
                actor.word_19c = 0xffff_fff8;
                let original = actor;
                let counter = actor.word_19c.wrapping_add(elapsed);
                let mut services = Services::new(1, 1);
                worm_contact(&mut actor, 3, 0, counter, &mut services).unwrap();
                let flag = if elapsed > 10 && velocity_x < -0x6666 {
                    Some(u32::MAX)
                } else if elapsed > 10 && velocity_x > 0x6666 {
                    Some(1)
                } else {
                    None
                };
                assert_eq!(actor.word_1a0, flag.unwrap_or(original.word_1a0));
                assert_eq!(
                    actor.word_19c,
                    if flag.is_some() {
                        counter
                    } else {
                        original.word_19c
                    }
                );
            }
        }
        // Wrapping abs/sum stops this MIN velocity in the base leaf, so the
        // suffix must inspect zero rather than the supplied negative word.
        let mut actor = words();
        actor.landing.velocity_x = i32::MIN;
        let original = actor;
        worm_contact(&mut actor, 3, 0, 0x8000_0000, &mut Services::new(1, 1)).unwrap();
        assert_eq!(actor.landing.velocity_x, 0);
        assert_eq!(actor.word_19c, original.word_19c);
        assert_eq!(actor.word_1a0, original.word_1a0);
    }

    #[test]
    fn unsupported_profiles_reject_without_mutating_contact_or_actor_words() {
        for (mode, edge, tail) in [
            (0x65, 3, 0),
            (0x1_007b, 3, 0),
            (0x7b, 0x8000_0003, 0),
            (0x7b, 2, 0),
            (0x7b, 3, 1),
            (0x7b, 3, u32::MAX),
        ] {
            let mut actor = words();
            actor.landing.entry.word_8c = mode;
            actor.landing.entry.word_2a0 = tail;
            let original = actor;
            let mut services = Services::new(0, 0);
            let result = worm_contact(&mut actor, edge, 0, 1000, &mut services);
            assert!(matches!(result, Err(WormContactError::Landing(_))));
            assert_eq!(actor, original);
            assert_eq!(services.position_count, 0);
            assert_eq!(services.entry_count, 0);
        }
    }

    #[test]
    fn callback_errors_retain_prefix_or_accepted_pose_without_running_base_or_suffix() {
        for failed_request in [0, 1] {
            let mut actor = words();
            let original = actor;
            let mut services = Services::new(1, 1);
            services.answers[failed_request] = Err("position stopped");
            assert_eq!(
                worm_contact(&mut actor, 3, 0, 1000, &mut services),
                Err(WormContactError::Landing(WormLandingError::Position(
                    "position stopped"
                )))
            );
            let mut expected = prefix_only(original);
            if failed_request == 1 {
                expected.landing.position.y = expected.landing.position.y.wrapping_add(ONE);
                expected.landing.wake_f4 = 0;
            }
            assert_eq!(actor, expected);
            assert_eq!(services.position_count, failed_request + 1);
            assert_eq!(services.entry_count, 0);
        }
        let mut actor = words();
        let original = actor;
        let mut services = Services::new(0, 0);
        services.fail_pair = true;
        assert!(matches!(
            worm_contact(&mut actor, 3, 0, 1000, &mut services),
            Err(WormContactError::Landing(WormLandingError::Entry(_)))
        ));
        assert_eq!(actor, prefix_only(original));
        assert_eq!(services.position_count, 1);
        assert_eq!(services.entry_count, 1);
    }
}
