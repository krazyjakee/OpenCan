//! Selected original worm state-entry edges at `0x4194f0`.
//!
//! Only full-word transitions 0x65/0x66 -> 0x7b and 0x7b -> 0x77 are
//! supported, with zero +0x22c/+0x2a0 tail words. Sprite, registry and free
//! operations remain caller-owned services. This is an explicit state-entry
//! boundary, without scheduling, airborne defaults or service implementations.

use core::fmt;

/// The actor words read or written by this selected entry profile.
///
/// All other actor storage remains owned and retained by the caller. Offset
/// names preserve raw words; `velocity_y` is the signed +0xdc word returned
/// by the bound +0x60 velocity getter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormStateEntryWords {
    pub word_78: u32,
    pub word_8c: u32,
    pub word_a0: u32,
    pub word_104: u32,
    pub word_130: u32,
    pub word_134: u32,
    pub word_138: u32,
    pub word_154: u32,
    pub word_18c: u32,
    pub word_210: u32,
    pub word_22c: u32,
    pub word_2a0: u32,
    pub velocity_y: i32,
}

/// Ordered requests to services owned by the enclosing actor/registry.
///
/// Each request observes the current actor words. Return values of original
/// services whose results are discarded are not interpreted here. A caller
/// may stop on its own error; earlier actor writes and external effects are
/// retained, with no assumed rollback. These services do not mutate the actor
/// words modeled by this API.
pub trait WormStateEntryServices {
    type Error;

    /// Read both sprite words before any actor mutation, even for entry 0x7b.
    fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], Self::Error>;
    fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error>;
    fn push_sprite(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error>;
    fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error>;
    fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error>;
    /// Forward +0x130 unchanged, including zero, before clearing 130/104.
    fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error>;
    fn register_state(
        &mut self,
        actor: &WormStateEntryWords,
        identity: [u32; 2],
        mode: u32,
    ) -> Result<(), Self::Error>;
    /// Retain the complete return word of the final original 415f00 request.
    fn state_flag(
        &mut self,
        actor: &WormStateEntryWords,
        identity: [u32; 2],
        flag: u32,
    ) -> Result<u32, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormStateEntryOutcome {
    pub state_flag_return: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WormStateEntryError<E> {
    UnsupportedEdge { old_mode: u32, new_mode: u32 },
    UnsupportedTailWord { offset: u16, word: u32 },
    Service(E),
}

impl<E> From<E> for WormStateEntryError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for WormStateEntryError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEdge { old_mode, new_mode } => write!(
                formatter,
                "unsupported worm entry {old_mode:#x} -> {new_mode:#x}"
            ),
            Self::UnsupportedTailWord { offset, word } => write!(
                formatter,
                "unsupported worm entry tail +{offset:#x}: {word:#x}"
            ),
            Self::Service(error) => write!(formatter, "worm entry service: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for WormStateEntryError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            _ => None,
        }
    }
}

/// Enter a selected state using explicit context +0x9d1d byte and services.
///
/// Unsupported edges or nonzero tail words reject before any callback or
/// write. Supported requests first read the sprite pair, then conditionally
/// update 154/free/clear 130 and 104. Category removal precedes storing 9 and
/// insertion. The 0x10000 scale and zero 210 precede sprite operations, which
/// precede the mode store and registry notifications. The last return word is
/// opaque. Service errors stop at their request, retaining prior effects.
pub fn worm_state_entry<S: WormStateEntryServices>(
    actor: &mut WormStateEntryWords,
    new_mode: u32,
    context_9d1d: u8,
    services: &mut S,
) -> Result<WormStateEntryOutcome, WormStateEntryError<S::Error>> {
    if !matches!(
        (actor.word_8c, new_mode),
        (0x65 | 0x66, 0x7b) | (0x7b, 0x77)
    ) {
        return Err(WormStateEntryError::UnsupportedEdge {
            old_mode: actor.word_8c,
            new_mode,
        });
    }
    for (offset, word) in [(0x22c, actor.word_22c), (0x2a0, actor.word_2a0)] {
        if word != 0 {
            return Err(WormStateEntryError::UnsupportedTailWord { offset, word });
        }
    }

    let sprite_pair = services.get_sprite_pair(actor)?;
    if actor.word_104 != 0 {
        actor.word_154 = u32::from(context_9d1d);
        services.free_word(actor, actor.word_130)?;
        actor.word_130 = 0;
    }
    actor.word_104 = 0;
    actor.word_a0 = 0x1_0000;
    if actor.word_78 != 9 {
        services.remove_registry(actor)?;
        actor.word_78 = 9;
        services.insert_registry(actor)?;
    }
    actor.word_210 = 0;
    services.clear_sprite(actor)?;
    let sprite = if new_mode == 0x7b {
        0x2e
    } else if sprite_pair[0] == 0x14a {
        0x14b
    } else if actor.velocity_y.wrapping_abs() >= 0x6_0000 {
        0x22
    } else {
        0x1f
    };
    services.push_sprite(actor, sprite)?;
    if new_mode == 0x77 {
        actor.word_18c = 1;
    }
    actor.word_8c = new_mode;
    let identity = [actor.word_134, actor.word_138];
    services.register_state(actor, identity, new_mode)?;
    let state_flag_return = services.state_flag(actor, identity, 0)?;
    Ok(WormStateEntryOutcome { state_flag_return })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Trace;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Call {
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
    struct Observation {
        call: Call,
        actor: WormStateEntryWords,
    }

    struct Services {
        observations: Trace<Observation, 8>,
        pair: [u32; 2],
        fail_at: Option<usize>,
    }

    impl Services {
        fn new(pair: [u32; 2]) -> Self {
            Self {
                observations: Trace::new(),
                pair,
                fail_at: None,
            }
        }

        fn record(&mut self, actor: &WormStateEntryWords, call: Call) -> Result<(), &'static str> {
            self.observations.push(Observation {
                call,
                actor: *actor,
            });
            if self.fail_at == Some(self.observations.len() - 1) {
                Err("service stopped")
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
            self.record(actor, Call::Pair)?;
            Ok(self.pair)
        }

        fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.record(actor, Call::Clear)
        }

        fn push_sprite(
            &mut self,
            actor: &WormStateEntryWords,
            word: u32,
        ) -> Result<(), Self::Error> {
            self.record(actor, Call::Push(word))
        }

        fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.record(actor, Call::Remove)
        }

        fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.record(actor, Call::Insert)
        }

        fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
            self.record(actor, Call::Free(word))
        }

        fn register_state(
            &mut self,
            actor: &WormStateEntryWords,
            identity: [u32; 2],
            mode: u32,
        ) -> Result<(), Self::Error> {
            self.record(actor, Call::Register(identity, mode))
        }

        fn state_flag(
            &mut self,
            actor: &WormStateEntryWords,
            identity: [u32; 2],
            flag: u32,
        ) -> Result<u32, Self::Error> {
            self.record(actor, Call::Flag(identity, flag))?;
            Ok(0xfedc_ba98)
        }
    }

    fn words(mode: u32) -> WormStateEntryWords {
        WormStateEntryWords {
            word_78: 0x8000_0009,
            word_8c: mode,
            word_a0: 0x8765_4321,
            word_104: 0x8000_0000,
            word_130: 0xdead_beef,
            word_134: 0x1234_5678,
            word_138: 0x9abc_def0,
            word_154: u32::MAX,
            word_18c: 0x8000_0001,
            word_210: 0x7654_3210,
            word_22c: 0,
            word_2a0: 0,
            velocity_y: -0x1234,
        }
    }

    #[test]
    fn airborne_entry_orders_services_and_exposes_each_store_boundary() {
        for mode in [0x65, 0x66] {
            let original = words(mode);
            let mut actor = original;
            let mut services = Services::new([0x14a, u32::MAX]);
            let result = worm_state_entry(&mut actor, 0x7b, 0x85, &mut services).unwrap();
            assert_eq!(result.state_flag_return, 0xfedc_ba98);
            assert_eq!(services.observations.len(), 8);
            assert_eq!(
                services.observations[0],
                Observation {
                    call: Call::Pair,
                    actor: original
                }
            );
            let freeing = WormStateEntryWords {
                word_154: 0x85,
                ..original
            };
            assert_eq!(
                services.observations[1],
                Observation {
                    call: Call::Free(original.word_130),
                    actor: freeing
                }
            );
            let removing = WormStateEntryWords {
                word_104: 0,
                word_130: 0,
                word_a0: 0x1_0000,
                ..freeing
            };
            assert_eq!(
                services.observations[2],
                Observation {
                    call: Call::Remove,
                    actor: removing
                }
            );
            let inserted = WormStateEntryWords {
                word_78: 9,
                ..removing
            };
            assert_eq!(
                services.observations[3],
                Observation {
                    call: Call::Insert,
                    actor: inserted
                }
            );
            let clearing = WormStateEntryWords {
                word_210: 0,
                ..inserted
            };
            assert_eq!(
                services.observations[4],
                Observation {
                    call: Call::Clear,
                    actor: clearing
                }
            );
            assert_eq!(
                services.observations[5],
                Observation {
                    call: Call::Push(0x2e),
                    actor: clearing
                }
            );
            let finished = WormStateEntryWords {
                word_8c: 0x7b,
                ..clearing
            };
            let identity = [original.word_134, original.word_138];
            assert_eq!(
                services.observations[6],
                Observation {
                    call: Call::Register(identity, 0x7b),
                    actor: finished
                }
            );
            assert_eq!(
                services.observations[7],
                Observation {
                    call: Call::Flag(identity, 0),
                    actor: finished
                }
            );
            assert_eq!(actor, finished);
        }
    }

    #[test]
    fn landing_sprite_precedence_and_mode_store_follow_sprite_operations() {
        let mut actor = WormStateEntryWords {
            word_78: 9,
            word_104: 0,
            velocity_y: i32::MAX,
            ..words(0x7b)
        };
        let original = actor;
        let mut services = Services::new([0x14a, 0x7654_3210]);
        worm_state_entry(&mut actor, 0x77, 0xff, &mut services).unwrap();
        assert_eq!(services.observations.len(), 5);
        assert_eq!(services.observations[0].actor, original);
        assert_eq!(services.observations[1].call, Call::Clear);
        assert_eq!(services.observations[2].call, Call::Push(0x14b));
        for index in [1, 2] {
            assert_eq!(services.observations[index].actor.word_8c, 0x7b);
            assert_eq!(
                services.observations[index].actor.word_18c,
                original.word_18c
            );
        }
        assert_eq!(services.observations[3].actor.word_8c, 0x77);
        assert_eq!(services.observations[3].actor.word_18c, 1);
        assert_eq!(
            services.observations[4].call,
            Call::Flag([original.word_134, original.word_138], 0)
        );
        assert_eq!(actor.word_130, original.word_130);
        assert_eq!(actor.word_154, original.word_154);
        assert_eq!(actor.velocity_y, original.velocity_y);
    }

    #[test]
    fn landing_abs_comparison_is_signed_wrapping_and_uses_exact_full_sprite_word() {
        for (velocity_y, sprite) in [
            (i32::MIN, 0x1f),
            (-0x6_0001, 0x22),
            (-0x6_0000, 0x22),
            (-0x5_ffff, 0x1f),
            (0, 0x1f),
            (0x5_ffff, 0x1f),
            (0x6_0000, 0x22),
            (i32::MAX, 0x22),
        ] {
            let mut actor = WormStateEntryWords {
                word_78: 9,
                word_104: 0,
                velocity_y,
                ..words(0x7b)
            };
            let mut services = Services::new([0x8000_014a, 0x14a]);
            worm_state_entry(&mut actor, 0x77, 0, &mut services).unwrap();
            assert_eq!(services.observations[2].call, Call::Push(sprite));
        }
    }

    #[test]
    fn any_nonzero_flag_frees_even_zero_and_context_byte_is_zero_extended() {
        for word_104 in [1, 0x100, 0x8000_0000, u32::MAX] {
            for context in [0, 1, 0x80, 0xff] {
                let mut actor = WormStateEntryWords {
                    word_104,
                    word_130: 0,
                    ..words(0x66)
                };
                let mut services = Services::new([0, 0]);
                worm_state_entry(&mut actor, 0x7b, context, &mut services).unwrap();
                assert_eq!(services.observations[1].call, Call::Free(0));
                assert_eq!(services.observations[1].actor.word_104, word_104);
                assert_eq!(services.observations[1].actor.word_154, u32::from(context));
                assert_eq!(actor.word_154, u32::from(context));
                assert_eq!(actor.word_104, 0);
            }
        }
    }

    #[test]
    fn zero_flag_and_existing_category_skip_services_and_preserve_opaque_words() {
        let mut actor = WormStateEntryWords {
            word_78: 9,
            word_104: 0,
            ..words(0x65)
        };
        let original = actor;
        let mut services = Services::new([u32::MAX, u32::MAX]);
        worm_state_entry(&mut actor, 0x7b, 0, &mut services).unwrap();
        assert_eq!(services.observations.len(), 5);
        assert_eq!(services.observations[0].call, Call::Pair);
        assert_eq!(services.observations[1].call, Call::Clear);
        assert_eq!(services.observations[2].call, Call::Push(0x2e));
        assert_eq!(
            actor,
            WormStateEntryWords {
                word_8c: 0x7b,
                word_a0: 0x1_0000,
                word_210: 0,
                ..original
            }
        );
    }

    #[test]
    fn unsupported_full_word_edges_and_tail_profiles_reject_without_effects() {
        for (old_mode, new_mode) in [
            (0, 0x7b),
            (0x65, 0x77),
            (0x66, 0x77),
            (0x7b, 0x7b),
            (0x8000_0065, 0x7b),
            (0x65, 0x1_007b),
            (u32::MAX, u32::MAX),
        ] {
            let mut actor = words(old_mode);
            let original = actor;
            let mut services = Services::new([0, 0]);
            assert_eq!(
                worm_state_entry(&mut actor, new_mode, 0, &mut services),
                Err(WormStateEntryError::UnsupportedEdge { old_mode, new_mode })
            );
            assert_eq!(actor, original);
            assert!(services.observations.is_empty());
        }
        for (offset, word) in [(0x22c, 1), (0x22c, 0x8000_0000), (0x2a0, u32::MAX)] {
            let mut actor = words(0x65);
            if offset == 0x22c {
                actor.word_22c = word;
            } else {
                actor.word_2a0 = word;
            }
            let original = actor;
            let mut services = Services::new([0, 0]);
            assert_eq!(
                worm_state_entry(&mut actor, 0x7b, 0, &mut services),
                Err(WormStateEntryError::UnsupportedTailWord { offset, word })
            );
            assert_eq!(actor, original);
            assert!(services.observations.is_empty());
        }
    }

    #[test]
    fn service_errors_stop_without_rolling_back_prior_stores_or_requests() {
        for failed_request in [0, 1, 2, 3, 4, 5, 6, 7] {
            let mut actor = words(0x66);
            let original = actor;
            let mut services = Services::new([0, 0]);
            services.fail_at = Some(failed_request);
            assert_eq!(
                worm_state_entry(&mut actor, 0x7b, 0x80, &mut services),
                Err(WormStateEntryError::Service("service stopped"))
            );
            assert_eq!(services.observations.len(), failed_request + 1);
            assert_eq!(actor, services.observations[failed_request].actor);
            if failed_request == 0 {
                assert_eq!(actor, original);
            }
            if failed_request == 1 {
                assert_eq!(actor.word_154, 0x80);
                assert_eq!(actor.word_130, original.word_130);
                assert_eq!(actor.word_104, original.word_104);
            }
            if failed_request >= 6 {
                assert_eq!(actor.word_8c, 0x7b);
            } else {
                assert_eq!(actor.word_8c, 0x66);
            }
        }
    }
}
