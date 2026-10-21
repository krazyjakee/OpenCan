//! Selected mode-0x7b, edge-3 landing prefix from original `0x418f60`.
//!
//! Position acceptance is an ordered caller-owned service. Hard landing uses
//! the existing state-entry implementation before stopping velocity. A clear
//! path returns an explicit continuation; base contact response and the later
//! +0x19c/+0x1a0 suffix are not executed by this module.

use core::fmt;

use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::worm_state_entry::{
    WormStateEntryError, WormStateEntryOutcome, WormStateEntryServices, WormStateEntryWords,
    worm_state_entry,
};

const ONE: i32 = 0x1_0000;

/// Explicit current actor words; no constructor or airborne defaults are supplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormLandingWords {
    pub entry: WormStateEntryWords,
    /// Original +0xcc/+0xd0, supplied from the bound position getter.
    pub position: GroundPosition,
    /// Original +0xd8; the Y word is `entry.velocity_y` (+0xdc).
    pub velocity_x: i32,
    /// Complete +0xd4 word, retained even on hard landing.
    pub angle_d4: u32,
    /// Original +0xe0, cleared only after successful entry 0x77.
    pub angular_velocity_e0: i32,
    /// Complete +0xf4 word, cleared only by an accepted position request.
    pub wake_f4: u32,
    pub word_224: u32,
    pub word_228: u32,
}

impl WormLandingWords {
    /// The +0xd8/+0xdc velocity pair.
    pub const fn velocity(&self) -> MotionVelocity {
        MotionVelocity::new(self.velocity_x, self.entry.velocity_y)
    }

    pub fn set_velocity(&mut self, velocity: MotionVelocity) {
        self.velocity_x = velocity.x;
        self.entry.velocity_y = velocity.y;
    }

    /// Virtual114's wrapping addition of a 16.16-scaled impulse.
    pub fn add_scaled_velocity(&mut self, velocity: MotionVelocity, scale: i32) {
        use crate::fixed_word::fixed_mul;
        self.velocity_x = self.velocity_x.wrapping_add(fixed_mul(velocity.x, scale));
        self.entry.velocity_y = self
            .entry
            .velocity_y
            .wrapping_add(fixed_mul(velocity.y, scale));
    }
}

pub trait WormLandingServices: WormStateEntryServices {
    /// Observe current words and return the raw position-acceptance result.
    ///
    /// Zero rejects; any complete nonzero word accepts. This callback does not
    /// mutate actor storage. The prefix commits position and clears +0xf4 on
    /// acceptance. Registry/cache effects remain caller-owned; this is not a
    /// read-only geometric support test. Earlier effects survive an error.
    fn accept_position(
        &mut self,
        actor: &WormLandingWords,
        requested: GroundPosition,
    ) -> Result<u32, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WormLandingDisposition {
    Landed {
        entry_outcome: WormStateEntryOutcome,
    },
    /// Continue with the original contact payload and edge, then the enclosing
    /// handler's suffix. These saved words are not a forced pose restoration.
    ContinueBase {
        original_position: GroundPosition,
        original_velocity: MotionVelocity,
        raw_edge: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WormLandingError<E> {
    UnsupportedMode(u32),
    UnsupportedEdge(u32),
    UnsupportedWord2a0(u32),
    Position(E),
    Entry(WormStateEntryError<E>),
}

impl<E: fmt::Display> fmt::Display for WormLandingError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedMode(word) => write!(formatter, "unsupported landing mode {word:#x}"),
            Self::UnsupportedEdge(word) => write!(formatter, "unsupported landing edge {word:#x}"),
            Self::UnsupportedWord2a0(word) => {
                write!(formatter, "unsupported landing word +0x2a0: {word:#x}")
            }
            Self::Position(error) => write!(formatter, "landing position service: {error}"),
            Self::Entry(error) => write!(formatter, "landing state entry: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for WormLandingError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Position(error) => Some(error),
            Self::Entry(error) => Some(error),
            _ => None,
        }
    }
}

/// Execute only the supported landing prefix, with at most two position requests.
///
/// Full mode 0x7b, full edge 3 and zero +0x2a0 are checked before any write or
/// service request. Initial +0x22c may be nonzero: 224/228/22c are cleared before
/// the first request at saved (X, wrapping Y+65536). A blocked request enters
/// 0x77 using the impact velocity, then clears X/Y velocity and +0xe0. It keeps
/// +0xd4 and +0xf4 and returns without base response.
///
/// An accepted first request commits the new pose and clears +0xf4. Request the
/// saved original pose next; zero leaves the shifted pose intact, and nonzero
/// commits restoration. Both results continue to base response. The caller
/// retains the contact payload and owns that response and the later suffix.
/// Callback errors stop immediately without rolling back prior writes/effects.
pub fn worm_landing<S: WormLandingServices>(
    actor: &mut WormLandingWords,
    raw_edge: u32,
    context_9d1d: u8,
    services: &mut S,
) -> Result<WormLandingDisposition, WormLandingError<S::Error>> {
    if actor.entry.word_8c != 0x7b {
        return Err(WormLandingError::UnsupportedMode(actor.entry.word_8c));
    }
    if raw_edge != 3 {
        return Err(WormLandingError::UnsupportedEdge(raw_edge));
    }
    if actor.entry.word_2a0 != 0 {
        return Err(WormLandingError::UnsupportedWord2a0(actor.entry.word_2a0));
    }

    let original_position = actor.position;
    let original_velocity = actor.velocity();
    actor.word_224 = 0;
    actor.word_228 = 0;
    actor.entry.word_22c = 0;
    let requested = GroundPosition::new(original_position.x, original_position.y.wrapping_add(ONE));
    let accepted = services
        .accept_position(actor, requested)
        .map_err(WormLandingError::Position)?;
    if accepted == 0 {
        let entry_outcome = worm_state_entry(&mut actor.entry, 0x77, context_9d1d, services)
            .map_err(WormLandingError::Entry)?;
        actor.velocity_x = 0;
        actor.entry.velocity_y = 0;
        actor.angular_velocity_e0 = 0;
        return Ok(WormLandingDisposition::Landed { entry_outcome });
    }
    commit_position(actor, requested);
    let restored = services
        .accept_position(actor, original_position)
        .map_err(WormLandingError::Position)?;
    if restored != 0 {
        commit_position(actor, original_position);
    }
    Ok(WormLandingDisposition::ContinueBase {
        original_position,
        original_velocity,
        raw_edge,
    })
}

fn commit_position(actor: &mut WormLandingWords, position: GroundPosition) {
    actor.position = position;
    actor.wake_f4 = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Trace;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum EntryCall {
        Pair,
        Clear,
        Push(u32),
        Remove,
        Insert,
        Free(u32),
        Register([u32; 2], u32),
        Flag([u32; 2], u32),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Observation {
        Position(WormLandingWords, GroundPosition),
        Entry(WormStateEntryWords, EntryCall),
    }

    struct Services {
        observations: Trace<Observation, 9>,
        position_count: usize,
        acceptance: [Result<u32, &'static str>; 2],
        entry_failure: Option<EntryCall>,
        pair: [u32; 2],
    }

    impl Services {
        fn new(first: u32, second: u32) -> Self {
            Self {
                observations: Trace::new(),
                position_count: 0,
                acceptance: [Ok(first), Ok(second)],
                entry_failure: None,
                pair: [0, u32::MAX],
            }
        }

        fn record(&mut self, observation: Observation) {
            self.observations.push(observation);
        }

        fn entry(
            &mut self,
            actor: &WormStateEntryWords,
            call: EntryCall,
        ) -> Result<(), &'static str> {
            self.record(Observation::Entry(*actor, call));
            if self.entry_failure == Some(call) {
                Err("entry stopped")
            } else {
                Ok(())
            }
        }
    }

    impl WormStateEntryServices for Services {
        type Error = &'static str;

        fn get_sprite_pair(
            &mut self,
            actor: &WormStateEntryWords,
        ) -> Result<[u32; 2], Self::Error> {
            self.entry(actor, EntryCall::Pair)?;
            Ok(self.pair)
        }

        fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Clear)
        }

        fn push_sprite(
            &mut self,
            actor: &WormStateEntryWords,
            word: u32,
        ) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Push(word))
        }

        fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Remove)
        }

        fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Insert)
        }

        fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Free(word))
        }

        fn register_state(
            &mut self,
            actor: &WormStateEntryWords,
            identity: [u32; 2],
            mode: u32,
        ) -> Result<(), Self::Error> {
            self.entry(actor, EntryCall::Register(identity, mode))
        }

        fn state_flag(
            &mut self,
            actor: &WormStateEntryWords,
            identity: [u32; 2],
            flag: u32,
        ) -> Result<u32, Self::Error> {
            self.entry(actor, EntryCall::Flag(identity, flag))?;
            Ok(0x8000_0001)
        }
    }

    impl WormLandingServices for Services {
        fn accept_position(
            &mut self,
            actor: &WormLandingWords,
            requested: GroundPosition,
        ) -> Result<u32, Self::Error> {
            self.record(Observation::Position(*actor, requested));
            let result = self.acceptance[self.position_count];
            self.position_count += 1;
            result
        }
    }

    fn actor() -> WormLandingWords {
        WormLandingWords {
            entry: WormStateEntryWords {
                word_78: 0x8000_0009,
                word_8c: 0x7b,
                word_a0: 0xfedc_ba98,
                word_104: 0x8000_0000,
                word_130: 0,
                word_134: 0x1234_5678,
                word_138: 0x9abc_def0,
                word_154: u32::MAX,
                word_18c: 0x8000_0000,
                word_210: 0x8765_4321,
                word_22c: u32::MAX,
                word_2a0: 0,
                velocity_y: 0x6_0000,
            },
            position: GroundPosition::new(-0x1_2345, 0x5_6789),
            velocity_x: i32::MIN,
            angle_d4: 0xfedc_1234,
            angular_velocity_e0: -0x1234,
            wake_f4: u32::MAX,
            word_224: 0x8000_0000,
            word_228: 0xdead_beef,
        }
    }

    fn cleared_prefix(mut words: WormLandingWords) -> WormLandingWords {
        words.word_224 = 0;
        words.word_228 = 0;
        words.entry.word_22c = 0;
        words
    }

    #[test]
    fn hard_landing_runs_actual_entry_with_impact_velocity_before_stopping() {
        let original = actor();
        let prefix = cleared_prefix(original);
        let mut words = original;
        let mut services = Services::new(0, 0);
        let result = worm_landing(&mut words, 3, 0x85, &mut services).unwrap();
        assert_eq!(
            result,
            WormLandingDisposition::Landed {
                entry_outcome: WormStateEntryOutcome {
                    state_flag_return: 0x8000_0001
                }
            }
        );
        assert_eq!(services.observations.len(), 9);
        assert_eq!(services.position_count, 1);
        assert_eq!(
            services.observations[0],
            Observation::Position(
                prefix,
                GroundPosition::new(original.position.x, original.position.y.wrapping_add(ONE))
            )
        );
        assert_eq!(
            services.observations[1],
            Observation::Entry(prefix.entry, EntryCall::Pair)
        );
        for index in 1..services.observations.len() {
            let Observation::Entry(entry, _) = services.observations[index] else {
                panic!("entry request expected")
            };
            assert_eq!(entry.velocity_y, original.entry.velocity_y);
        }
        let Observation::Entry(before_push, call) = services.observations[6] else {
            panic!("sprite push expected")
        };
        assert_eq!(call, EntryCall::Push(0x22));
        assert_eq!(before_push.word_8c, 0x7b);
        assert_eq!(words.entry.word_8c, 0x77);
        assert_eq!(words.entry.word_154, 0x85);
        assert_eq!(words.velocity_x, 0);
        assert_eq!(words.entry.velocity_y, 0);
        assert_eq!(words.angular_velocity_e0, 0);
        assert_eq!(words.angle_d4, original.angle_d4);
        assert_eq!(words.wake_f4, original.wake_f4);
        assert_eq!(words.position, original.position);
        assert_eq!(words.entry.word_134, original.entry.word_134);
        assert_eq!(words.entry.word_138, original.entry.word_138);
    }

    #[test]
    fn any_full_nonzero_accepts_with_wrapping_coordinates_and_second_commit() {
        for first in [1, 0x100, 0x8000_0000, u32::MAX] {
            for second in [1, 0x8000_0000, u32::MAX] {
                let original = WormLandingWords {
                    position: GroundPosition::new(i32::MIN, i32::MAX - 1),
                    ..actor()
                };
                let mut words = original;
                let mut services = Services::new(first, second);
                let result = worm_landing(&mut words, 3, 0, &mut services).unwrap();
                assert_eq!(
                    result,
                    WormLandingDisposition::ContinueBase {
                        original_position: original.position,
                        original_velocity: original.velocity(),
                        raw_edge: 3,
                    }
                );
                let shifted = GroundPosition::new(i32::MIN, original.position.y.wrapping_add(ONE));
                assert_eq!(
                    services.observations[0],
                    Observation::Position(cleared_prefix(original), shifted)
                );
                assert_eq!(
                    services.observations[1],
                    Observation::Position(
                        WormLandingWords {
                            position: shifted,
                            wake_f4: 0,
                            ..cleared_prefix(original)
                        },
                        original.position
                    )
                );
                assert_eq!(services.observations.len(), 2);
                assert_eq!(
                    words,
                    WormLandingWords {
                        wake_f4: 0,
                        ..cleared_prefix(original)
                    }
                );
            }
        }
    }

    #[test]
    fn rejected_second_commit_retains_shifted_pose_but_still_continues_base() {
        let original = actor();
        let mut words = original;
        let mut services = Services::new(u32::MAX, 0);
        let result = worm_landing(&mut words, 3, 0, &mut services).unwrap();
        assert!(matches!(
            result,
            WormLandingDisposition::ContinueBase { raw_edge: 3, .. }
        ));
        assert_eq!(
            words,
            WormLandingWords {
                position: GroundPosition::new(
                    original.position.x,
                    original.position.y.wrapping_add(ONE)
                ),
                wake_f4: 0,
                ..cleared_prefix(original)
            }
        );
        assert_eq!(services.observations.len(), 2);
    }

    #[test]
    fn edge_three_has_no_velocity_threshold_and_preserves_wrapping_abs_sprite_rule() {
        for (velocity_y, sprite) in [(i32::MIN, 0x1f), (-0x6_0000, 0x22), (-ONE, 0x1f), (0, 0x1f)] {
            let mut words = actor();
            words.entry.velocity_y = velocity_y;
            words.entry.word_104 = 0;
            words.entry.word_78 = 9;
            let mut services = Services::new(0, 0);
            worm_landing(&mut words, 3, 0, &mut services).unwrap();
            let Observation::Entry(entry, call) = services.observations[3] else {
                panic!("sprite push expected")
            };
            assert_eq!(call, EntryCall::Push(sprite));
            assert_eq!(entry.velocity_y, velocity_y);
            assert_eq!(words.entry.velocity_y, 0);
        }
    }

    #[test]
    fn unsupported_full_modes_edges_or_tail_words_reject_before_prefix_and_callbacks() {
        for mode in [0, 0x65, 0x77, 0x1_007b, 0x8000_007b, u32::MAX] {
            let mut words = actor();
            words.entry.word_8c = mode;
            let original = words;
            let mut services = Services::new(0, 0);
            assert_eq!(
                worm_landing(&mut words, 3, 0, &mut services),
                Err(WormLandingError::UnsupportedMode(mode))
            );
            assert_eq!(words, original);
            assert!(services.observations.is_empty());
        }
        for edge in [0, 1, 2, 4, 0x1_0003, 0x8000_0003, u32::MAX] {
            let mut words = actor();
            let original = words;
            let mut services = Services::new(0, 0);
            assert_eq!(
                worm_landing(&mut words, edge, 0, &mut services),
                Err(WormLandingError::UnsupportedEdge(edge))
            );
            assert_eq!(words, original);
            assert!(services.observations.is_empty());
        }
        for word in [1, 0x8000_0000, u32::MAX] {
            let mut words = actor();
            words.entry.word_2a0 = word;
            let original = words;
            let mut services = Services::new(0, 0);
            assert_eq!(
                worm_landing(&mut words, 3, 0, &mut services),
                Err(WormLandingError::UnsupportedWord2a0(word))
            );
            assert_eq!(words, original);
            assert!(services.observations.is_empty());
        }
    }

    #[test]
    fn position_errors_keep_prefix_and_prior_accepted_pose_effects() {
        for failed_request in [0, 1] {
            let original = actor();
            let mut words = original;
            let mut services = Services::new(1, 1);
            services.acceptance[failed_request] = Err("position stopped");
            assert_eq!(
                worm_landing(&mut words, 3, 0, &mut services),
                Err(WormLandingError::Position("position stopped"))
            );
            assert_eq!(services.observations.len(), failed_request + 1);
            let expected = if failed_request == 0 {
                cleared_prefix(original)
            } else {
                WormLandingWords {
                    position: GroundPosition::new(
                        original.position.x,
                        original.position.y.wrapping_add(ONE),
                    ),
                    wake_f4: 0,
                    ..cleared_prefix(original)
                }
            };
            assert_eq!(words, expected);
        }
    }

    #[test]
    fn entry_failure_keeps_completed_mode_effects_without_stopping_velocity() {
        let original = actor();
        let mut words = original;
        let mut services = Services::new(0, 0);
        let identity = [original.entry.word_134, original.entry.word_138];
        services.entry_failure = Some(EntryCall::Flag(identity, 0));
        assert_eq!(
            worm_landing(&mut words, 3, 0xff, &mut services),
            Err(WormLandingError::Entry(WormStateEntryError::Service(
                "entry stopped"
            )))
        );
        assert_eq!(services.observations.len(), 9);
        assert_eq!(words.entry.word_8c, 0x77);
        assert_eq!(words.entry.word_18c, 1);
        assert_eq!(words.entry.word_154, 0xff);
        assert_eq!(words.velocity_x, original.velocity_x);
        assert_eq!(words.entry.velocity_y, original.entry.velocity_y);
        assert_eq!(words.angular_velocity_e0, original.angular_velocity_e0);
        assert_eq!(words.angle_d4, original.angle_d4);
        assert_eq!(words.wake_f4, original.wake_f4);
        assert_eq!(words.position, original.position);
        assert_eq!(words.word_224, 0);
        assert_eq!(words.word_228, 0);
        assert_eq!(words.entry.word_22c, 0);
    }
}
