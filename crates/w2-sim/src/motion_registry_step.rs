//! Ordered physical-slot visits from original `0x450fe0..=0x45108d`.
//!
//! This selected profile borrows a stable slot table, count and counter. The
//! original reloads its count/table after each body callback; mutation of that
//! registry structure is outside this API. Actor state and service effects may
//! change. No allocation, actor defaults, clock or event scheduler is supplied.

use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionRegistryStep {
    /// Number of non-null physical slots whose callbacks completed.
    pub visited: u32,
    /// Raw signed registry +0x330 after its one wrapping increment.
    pub counter_330: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionRegistryError<E> {
    /// Negative counts are outside the selected checked profile.
    UnsupportedCount {
        count: i32,
    },
    CountBeyondSlots {
        count: i32,
        available: usize,
    },
    /// Prior and current callback effects are retained, with no counter advance.
    Update {
        slot_index: i32,
        error: E,
    },
}

impl<E: fmt::Display> fmt::Display for MotionRegistryError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedCount { count } => {
                write!(formatter, "unsupported signed motion slot count {count}")
            }
            Self::CountBeyondSlots { count, available } => write!(
                formatter,
                "motion slot count {count} exceeds supplied storage {available}"
            ),
            Self::Update { slot_index, error } => {
                write!(formatter, "motion slot {slot_index}: {error}")
            }
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for MotionRegistryError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Update { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Visit supplied non-null body slots in their original ascending order.
///
/// `count` is the raw signed registry +0x20. `slots` models physical entries
/// at +0x24; only its first `count` entries belong to this visit. A callback
/// receives mutable caller-owned actor state, its actual physical index and the
/// unchanged raw +0x330 word. It is the boundary for original `4509f0`, not a
/// substitute body update. Holes are not compacted or renumbered.
///
/// Negative counts or counts outside the borrowed storage reject before any
/// callback or write. Supported indices fit signed i32. The selected profile
/// keeps slot occupancy, count, table identity and +0x330 unchanged through all
/// callbacks. It does not reproduce original callbacks that mutate those
/// registry words, resize the table or alias one actor through multiple slots.
///
/// A successful visit increments +0x330 once with wrapping arithmetic, including
/// zero-count and all-null tables. A callback error stops at that slot, keeps
/// previous/current actor and service mutations, and leaves +0x330 unchanged.
/// This error exit is explicit portable policy, not an original Boolean result.
pub fn motion_registry_step<T, E>(
    count: i32,
    slots: &mut [Option<T>],
    counter_330: &mut i32,
    mut update: impl FnMut(&mut T, i32, i32) -> Result<(), E>,
) -> Result<MotionRegistryStep, MotionRegistryError<E>> {
    if count < 0 {
        return Err(MotionRegistryError::UnsupportedCount { count });
    }
    let length = usize::try_from(count).map_err(|_| MotionRegistryError::CountBeyondSlots {
        count,
        available: slots.len(),
    })?;
    if length > slots.len() {
        return Err(MotionRegistryError::CountBeyondSlots {
            count,
            available: slots.len(),
        });
    }

    let observed_counter = *counter_330;
    let mut visited = 0;
    for (index, slot) in slots[..length].iter_mut().enumerate() {
        if let Some(actor) = slot.as_mut() {
            // The checked raw count is nonnegative and at most i32::MAX.
            let slot_index = index as i32;
            update(actor, slot_index, observed_counter)
                .map_err(|error| MotionRegistryError::Update { slot_index, error })?;
            visited += 1;
        }
    }
    *counter_330 = counter_330.wrapping_add(1);
    Ok(MotionRegistryStep {
        visited,
        counter_330: *counter_330,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::convert::Infallible;

    use crate::body_contact::BodyContactParameters;
    use crate::dry_motion_update::{
        DryMotionError, DryMotionOutcome, DryMotionRegistryWords, DryMotionServices, DryMotionSkip,
        DryMotionWords, dry_motion_update,
    };
    use crate::ground_step::GroundPosition;
    use crate::motion_step::MotionVelocity;
    use crate::worm_contact::WormContactWords;
    use crate::worm_landing::{WormLandingServices, WormLandingWords};
    use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

    #[test]
    fn physical_holes_preserve_order_and_storage_beyond_count() {
        let mut slots = [None, Some(20), None, Some(40), None, Some(60)];
        let mut counter = -7;
        let mut observations = [(0, 0, 0); 2];
        let mut calls = 0;
        let result = motion_registry_step(5, &mut slots, &mut counter, |actor, index, before| {
            observations[calls] = (*actor, index, before);
            calls += 1;
            *actor += 1;
            Ok::<(), Infallible>(())
        })
        .unwrap();
        assert_eq!(observations, [(20, 1, -7), (40, 3, -7)]);
        assert_eq!(slots, [None, Some(21), None, Some(41), None, Some(60)]);
        assert_eq!(
            result,
            MotionRegistryStep {
                visited: 2,
                counter_330: -6
            }
        );
        assert_eq!(counter, -6);
    }

    #[test]
    fn empty_and_all_null_visits_still_increment_once() {
        for (count, mut slots) in [(0, [Some(9), None]), (2, [None, None])] {
            let original = slots;
            let mut counter = 0;
            let result = motion_registry_step(
                count,
                &mut slots,
                &mut counter,
                |_, _, _| -> Result<(), Infallible> {
                    panic!("empty selected table must not call a body updater")
                },
            )
            .unwrap();
            assert_eq!(
                result,
                MotionRegistryStep {
                    visited: 0,
                    counter_330: 1
                }
            );
            assert_eq!(slots, original);
            assert_eq!(counter, 1);
        }
        let mut counter = 8;
        let mut slots: [Option<u32>; 0] = [];
        motion_registry_step(0, &mut slots, &mut counter, |_, _, _| {
            Ok::<(), Infallible>(())
        })
        .unwrap();
        assert_eq!(counter, 9);
    }

    #[test]
    fn counter_uses_the_complete_wrapping_signed_word() {
        for (before, after) in [(i32::MAX, i32::MIN), (-1, 0), (i32::MIN, i32::MIN + 1)] {
            let mut counter = before;
            let mut slots = [Some(0)];
            motion_registry_step(1, &mut slots, &mut counter, |actor, index, observed| {
                assert_eq!((index, observed), (0, before));
                *actor = observed;
                Ok::<(), Infallible>(())
            })
            .unwrap();
            assert_eq!(slots[0], Some(before));
            assert_eq!(counter, after);
        }
    }

    #[test]
    fn unsupported_counts_have_no_callback_or_storage_effects() {
        for count in [i32::MIN, -1, 3, i32::MAX] {
            let mut slots = [Some(7), Some(8)];
            let original = slots;
            let mut counter = i32::MAX;
            let mut calls = 0;
            let result = motion_registry_step(count, &mut slots, &mut counter, |actor, _, _| {
                calls += 1;
                *actor = 0;
                Ok::<(), Infallible>(())
            });
            let expected = if count < 0 {
                MotionRegistryError::UnsupportedCount { count }
            } else {
                MotionRegistryError::CountBeyondSlots {
                    count,
                    available: 2,
                }
            };
            assert_eq!(result, Err(expected));
            assert_eq!(calls, 0);
            assert_eq!(slots, original);
            assert_eq!(counter, i32::MAX);
        }
    }

    #[test]
    fn callback_error_retains_prior_and_failing_writes_without_counter_advance() {
        let mut slots = [Some(1), None, Some(3), Some(4)];
        let mut counter = 12;
        let mut calls = [None; 3];
        let mut length = 0;
        let result = motion_registry_step(4, &mut slots, &mut counter, |actor, index, observed| {
            calls[length] = Some((index, observed));
            length += 1;
            *actor += 100;
            if index == 2 { Err("stopped") } else { Ok(()) }
        });
        assert_eq!(
            result,
            Err(MotionRegistryError::Update {
                slot_index: 2,
                error: "stopped"
            })
        );
        assert_eq!(slots, [Some(101), None, Some(103), Some(4)]);
        assert_eq!(calls, [Some((0, 12)), Some((2, 12)), None]);
        assert_eq!(counter, 12);
    }

    /// Explicit no-contact service profile; no terrain algorithm is synthesized.
    struct ClearServices {
        prepares: usize,
        queries: usize,
    }

    impl WormStateEntryServices for ClearServices {
        type Error = Infallible;

        fn get_sprite_pair(&mut self, _: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
            panic!("this clear profile must not enter a landing state")
        }
        fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn push_sprite(&mut self, _: &WormStateEntryWords, _: u32) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn remove_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn insert_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn free_word(&mut self, _: &WormStateEntryWords, _: u32) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn register_state(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            _: u32,
        ) -> Result<(), Self::Error> {
            panic!("no landing")
        }
        fn state_flag(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            _: u32,
        ) -> Result<u32, Self::Error> {
            panic!("no landing")
        }
    }

    impl WormLandingServices for ClearServices {
        fn accept_position(
            &mut self,
            _: &WormLandingWords,
            _: GroundPosition,
        ) -> Result<u32, Self::Error> {
            panic!("clear motion does not request landing acceptance")
        }
    }

    impl DryMotionServices for ClearServices {
        type Contact = u8;

        fn prepare_contacts(&mut self, _: &DryMotionWords) -> Result<(), Self::Error> {
            self.prepares += 1;
            Ok(())
        }
        fn query_contact(
            &mut self,
            _: &DryMotionWords,
            _: GroundPosition,
        ) -> Result<Option<u8>, Self::Error> {
            self.queries += 1;
            Ok(None)
        }
        fn contact_velocity(&self, _: u8) -> MotionVelocity {
            panic!("no contact was returned")
        }
        fn set_contact_velocity(&mut self, _: u8, _: MotionVelocity) {
            panic!("no contact was returned")
        }
    }

    fn sleeping_actor(x: i32) -> DryMotionWords {
        DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 9,
                        word_8c: 0x7b,
                        word_a0: 0x1_0000,
                        word_104: 0,
                        word_130: 0,
                        word_134: 0x1234_5678,
                        word_138: 0x9abc_def0,
                        word_154: 0,
                        word_18c: 0,
                        word_210: 0,
                        word_22c: 0,
                        word_2a0: 0,
                        velocity_y: 0,
                    },
                    position: GroundPosition { x, y: 0 },
                    velocity_x: 0,
                    angle_d4: 0x1234,
                    angular_velocity_e0: -5,
                    wake_f4: 5,
                    word_224: 0,
                    word_228: 0,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: 0x1_0000,
                    vertical_scale: 0x1_0000,
                    tangent_scale: 0x1_0000,
                },
                response_word_88: 1,
                contact_velocity: MotionVelocity { x: 0, y: 0 },
                word_19c: 0,
                word_1a0: 1,
            },
            word_84: 1,
            word_90: 0,
            word_98: 0,
            word_a4: 0,
            word_a8: 0x1_0000,
            word_7c: 0xe4_6200,
            word_128: 0x1234,
            word_f8: 0,
            word_fc: 0,
            word_100: 0,
        }
    }

    #[test]
    fn actual_dry_update_wakes_by_physical_index_and_repeats_identical_state() {
        let initial = [
            Some(sleeping_actor(0)),
            None,
            Some(sleeping_actor(0x4_0000)),
        ];
        let run = || {
            let mut slots = initial;
            let mut counter = 11;
            let mut services = ClearServices {
                prepares: 0,
                queries: 0,
            };
            let mut outcomes = [None; 3];
            let result =
                motion_registry_step(3, &mut slots, &mut counter, |actor, index, observed| {
                    let outcome = dry_motion_update(
                        actor,
                        DryMotionRegistryWords {
                            word_330: observed,
                            waterline_334: 64,
                            word_338: 0x1_0000,
                            word_33c: 0,
                            slot_index: index,
                            accepted_counter_268: 100,
                            context_9d1d: 0,
                        },
                        &mut services,
                    )?;
                    outcomes[index as usize] = Some(outcome);
                    Ok::<(), DryMotionError<Infallible>>(())
                })
                .unwrap();
            assert_eq!(
                result,
                MotionRegistryStep {
                    visited: 2,
                    counter_330: 12
                }
            );
            assert_eq!(slots[0], initial[0]);
            assert_eq!(
                outcomes[0],
                Some(DryMotionOutcome::Skipped(DryMotionSkip::Sleeping))
            );
            assert_eq!(outcomes[1], None);
            assert!(matches!(outcomes[2], Some(DryMotionOutcome::Updated(_))));
            let awake = slots[2].unwrap();
            assert_eq!(
                awake.contact.landing.position,
                GroundPosition::new(0x4_0000, 0x1_0000)
            );
            assert_eq!(awake.contact.landing.entry.velocity_y, 0x1_0000);
            assert_eq!(awake.contact.landing.wake_f4, 0);
            assert_eq!(awake.word_100, 1);
            assert_eq!(services.prepares, 1);
            assert_eq!(services.queries, 3);
            (slots, counter, outcomes)
        };
        assert_eq!(run(), run());
    }
}
