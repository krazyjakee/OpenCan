//! Ordered contacts from original `0x450140` and `0x44ff60`.
//!
//! A fresh immutable registry snapshot prepares current-overlap exclusions once
//! and reuses them for proposed positions. This does not port the original
//! mutable registry/cache lifecycle or assign meaning to category numbers.
//! The caller supplies the separately verified ordinary mono-holder predicate.

use core::fmt;

use crate::ground_step::GroundPosition;

pub const MAX_REGISTRY_BODIES: usize = 256;
pub const MAX_REGISTRY_BUCKET_SLOTS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegistryActor {
    /// Owned stable identity, used only for original pointer-equality filtering.
    pub id: u32,
    pub current_position: GroundPosition,
    /// The actor's current baseline category mask, separate from a query mask.
    pub categories: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegistryBody {
    pub id: u32,
    pub position: GroundPosition,
    /// Original nonzero +0x84 predicate; this snapshot stores its boolean form.
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactRegistryError<E> {
    TooManyBodies {
        bodies: usize,
        maximum: usize,
    },
    TooManyBucketSlots {
        maximum: usize,
    },
    InitialFlagsMismatch {
        bodies: usize,
        flags: usize,
    },
    InvalidBucketReference {
        category: u8,
        slot: usize,
        index: usize,
    },
    DuplicateBodyId {
        id: u32,
    },
    BaselineNotPrepared,
    Overlap(E),
}

impl<E: fmt::Display> fmt::Display for ContactRegistryError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyBodies { bodies, maximum } => {
                write!(
                    f,
                    "Contact registry has {bodies} bodies; limit is {maximum}"
                )
            }
            Self::TooManyBucketSlots { maximum } => {
                write!(f, "Contact registry exceeds {maximum} bucket slots")
            }
            Self::InitialFlagsMismatch { bodies, flags } => {
                write!(
                    f,
                    "Contact registry has {bodies} bodies but {flags} initial exclusion flags"
                )
            }
            Self::InvalidBucketReference {
                category,
                slot,
                index,
            } => {
                write!(
                    f,
                    "Contact category {category}, slot {slot} references missing body {index}"
                )
            }
            Self::DuplicateBodyId { id } => write!(f, "Contact body identity {id} is duplicated"),
            Self::BaselineNotPrepared => {
                f.write_str("A nonzero contact query requires a prepared current baseline")
            }
            Self::Overlap(error) => write!(f, "Contact holder comparison failed: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for ContactRegistryError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Overlap(error) => Some(error),
            _ => None,
        }
    }
}

/// Caller-borrowed records/buckets and an owned bounded boolean exclusion table.
///
/// Buckets are categories 0..31; each contains ordered optional body indices.
/// Null slots and repeated references remain in that order. Distinct records
/// must have distinct identities, so repeated references share one flag.
/// Initial flags represent whether original +0x124 was nonzero, preserving
/// unselected entries without claiming their exact nonzero word values.
#[derive(Clone, Debug)]
pub struct PreparedContacts<'a> {
    actor: RegistryActor,
    bodies: &'a [RegistryBody],
    buckets: &'a [&'a [Option<usize>]; 32],
    flags: [bool; MAX_REGISTRY_BODIES],
    baseline_prepared: bool,
}

impl<'a> PreparedContacts<'a> {
    /// Explicit fresh `0x450140` baseline pass for the actor's current position.
    ///
    /// All counts, references and identities are validated before callbacks.
    /// Each selected nonnull slot clears its shared body flag, including self
    /// and disabled records. Enabled nonself overlaps then set it. Duplicate
    /// references invoke the predicate repeatedly as the original does.
    /// Callback errors discard this snapshot; external observations remain.
    pub fn prepare<E>(
        actor: RegistryActor,
        bodies: &'a [RegistryBody],
        buckets: &'a [&'a [Option<usize>]; 32],
        initial_flags: &[bool],
        overlap: impl FnMut(usize, i32, i32) -> Result<bool, E>,
    ) -> Result<Self, ContactRegistryError<E>> {
        Self::prepare_for_query(actor, bodies, buckets, initial_flags, u32::MAX, overlap)
    }

    /// Prepare a snapshot for a known initial query category mask.
    ///
    /// A zero query mask skips baseline work, matching the original wrapper's
    /// early return. Such a snapshot accepts only zero queries; a later nonzero
    /// query needs a fresh prepared baseline. Baseline selection always uses
    /// `actor.categories`, even when `query_mask` differs from that value.
    pub fn prepare_for_query<E>(
        actor: RegistryActor,
        bodies: &'a [RegistryBody],
        buckets: &'a [&'a [Option<usize>]; 32],
        initial_flags: &[bool],
        query_mask: u32,
        mut overlap: impl FnMut(usize, i32, i32) -> Result<bool, E>,
    ) -> Result<Self, ContactRegistryError<E>> {
        validate(bodies, buckets, initial_flags)?;
        let mut flags = [false; MAX_REGISTRY_BODIES];
        flags[..bodies.len()].copy_from_slice(initial_flags);
        if query_mask != 0 {
            for (category, bucket) in buckets.iter().enumerate() {
                if actor.categories & (1_u32 << category) == 0 {
                    continue;
                }
                for &slot in *bucket {
                    let Some(index) = slot else { continue };
                    flags[index] = false;
                    let body = bodies[index];
                    if body.id == actor.id || !body.enabled {
                        continue;
                    }
                    let (dx, dy) = translation(body.position, actor.current_position);
                    if overlap(index, dx, dy).map_err(ContactRegistryError::Overlap)? {
                        flags[index] = true;
                    }
                }
            }
        }
        Ok(Self {
            actor,
            bodies,
            buckets,
            flags,
            baseline_prepared: query_mask != 0,
        })
    }

    pub fn exclusion_flags(&self) -> &[bool] {
        &self.flags[..self.bodies.len()]
    }

    /// Return the first body index hit in category/slot order.
    ///
    /// Zero query masks return before any baseline/predicate work. Self,
    /// disabled and current-overlap-excluded bodies are skipped in that order.
    /// The current baseline and borrowed records do not change between queries.
    /// Holder identity/shape and source orientation remain caller-owned and
    /// must stay within this immutable snapshot's supported holder profile.
    pub fn first_contact<E>(
        &self,
        query_position: GroundPosition,
        query_mask: u32,
        overlap: impl FnMut(usize, i32, i32) -> Result<bool, E>,
    ) -> Result<Option<usize>, ContactRegistryError<E>> {
        if query_mask == 0 {
            return Ok(None);
        }
        if !self.baseline_prepared {
            return Err(ContactRegistryError::BaselineNotPrepared);
        }
        first_contact_with_exclusions(
            self.actor.id,
            self.bodies,
            self.buckets,
            &self.flags,
            query_position,
            query_mask,
            overlap,
        )
    }
}

/// The candidate scan of [`PreparedContacts::first_contact`] over records,
/// buckets and exclusion flags a nonzero-mask snapshot already validated and
/// prepared (`flags` from its [`PreparedContacts::exclusion_flags`]). Callers
/// that retain those for one baseline repeat queries without re-preparing.
pub fn first_contact_with_exclusions<B: AsRef<[Option<usize>]>, E>(
    actor_id: u32,
    bodies: &[RegistryBody],
    buckets: &[B; 32],
    flags: &[bool],
    query_position: GroundPosition,
    query_mask: u32,
    mut overlap: impl FnMut(usize, i32, i32) -> Result<bool, E>,
) -> Result<Option<usize>, ContactRegistryError<E>> {
    if query_mask == 0 {
        return Ok(None);
    }
    for (category, bucket) in buckets.iter().enumerate() {
        if query_mask & (1_u32 << category) == 0 {
            continue;
        }
        for &slot in bucket.as_ref() {
            let Some(index) = slot else { continue };
            let body = bodies[index];
            if body.id == actor_id || !body.enabled || flags[index] {
                continue;
            }
            let (dx, dy) = translation(body.position, query_position);
            if overlap(index, dx, dy).map_err(ContactRegistryError::Overlap)? {
                return Ok(Some(index));
            }
        }
    }
    Ok(None)
}

fn translation(body: GroundPosition, query: GroundPosition) -> (i32, i32) {
    // Original SAR16 is applied to each word before the wrapping subtraction.
    // Subtracting fixed-point words first would overflow at wide separations.
    (
        (body.x >> 16).wrapping_sub(query.x >> 16),
        (body.y >> 16).wrapping_sub(query.y >> 16),
    )
}

fn validate<E>(
    bodies: &[RegistryBody],
    buckets: &[&[Option<usize>]; 32],
    initial_flags: &[bool],
) -> Result<(), ContactRegistryError<E>> {
    if bodies.len() > MAX_REGISTRY_BODIES {
        return Err(ContactRegistryError::TooManyBodies {
            bodies: bodies.len(),
            maximum: MAX_REGISTRY_BODIES,
        });
    }
    if initial_flags.len() != bodies.len() {
        return Err(ContactRegistryError::InitialFlagsMismatch {
            bodies: bodies.len(),
            flags: initial_flags.len(),
        });
    }
    let mut slots = 0_usize;
    for (category, bucket) in buckets.iter().enumerate() {
        slots =
            slots
                .checked_add(bucket.len())
                .ok_or(ContactRegistryError::TooManyBucketSlots {
                    maximum: MAX_REGISTRY_BUCKET_SLOTS,
                })?;
        if slots > MAX_REGISTRY_BUCKET_SLOTS {
            return Err(ContactRegistryError::TooManyBucketSlots {
                maximum: MAX_REGISTRY_BUCKET_SLOTS,
            });
        }
        for (slot, &index) in bucket.iter().enumerate() {
            if let Some(index) = index
                && index >= bodies.len()
            {
                return Err(ContactRegistryError::InvalidBucketReference {
                    category: category as u8,
                    slot,
                    index,
                });
            }
        }
    }
    if bodies.len() > 16 {
        let mut ids = [0_u32; MAX_REGISTRY_BODIES];
        for (dst, body) in ids.iter_mut().zip(bodies) {
            *dst = body.id;
        }
        let sorted = &mut ids[..bodies.len()];
        sorted.sort_unstable();
        if !sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Ok(());
        }
    }
    for (index, body) in bodies.iter().enumerate() {
        if bodies[..index].iter().any(|prior| prior.id == body.id) {
            return Err(ContactRegistryError::DuplicateBodyId { id: body.id });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    mod acceptance_tests;
    use super::*;

    fn actor(categories: u32) -> RegistryActor {
        RegistryActor {
            id: 0,
            current_position: GroundPosition { x: 0, y: 0 },
            categories,
        }
    }

    fn body(id: u32, enabled: bool, x: i32, y: i32) -> RegistryBody {
        RegistryBody {
            id,
            enabled,
            position: GroundPosition { x, y },
        }
    }

    fn buckets(first: &[Option<usize>]) -> [&[Option<usize>]; 32] {
        let mut buckets: [&[Option<usize>]; 32] = [&[]; 32];
        buckets[0] = first;
        buckets
    }

    #[test]
    fn baseline_clears_selected_self_disabled_and_stale_flags_only() {
        let bodies = [
            body(0, true, 0, 0),
            body(1, false, 0, 0),
            body(2, true, 0, 0),
            body(3, true, 0, 0),
            body(4, true, 0, 0),
        ];
        let slots = [None, Some(0), Some(1), Some(2), None, Some(3)];
        let outside = [Some(4)];
        let mut buckets = buckets(&slots);
        buckets[1] = &outside;
        let initial = [true, true, false, true, true];
        let mut trace = [usize::MAX; 2];
        let mut count = 0;
        let prepared =
            PreparedContacts::prepare(actor(1), &bodies, &buckets, &initial, |index, _, _| {
                trace[count] = index;
                count += 1;
                Ok::<_, &str>(index == 2)
            })
            .unwrap();
        assert_eq!(trace, [2, 3]);
        assert_eq!(
            prepared.exclusion_flags(),
            [false, false, true, false, true]
        );
        assert_eq!(initial, [true, true, false, true, true]);
    }

    #[test]
    fn retained_exclusion_flags_answer_queries_like_their_snapshot() {
        let bodies = [
            body(1, true, 0, 0),
            body(2, true, 0, 0),
            body(3, false, 0, 0),
            body(0, true, 0, 0),
        ];
        let first = [Some(0), None, Some(1)];
        let later = [Some(2), Some(3), Some(1)];
        let mut buckets = buckets(&first);
        buckets[5] = &later;
        let prepared =
            PreparedContacts::prepare(actor(0), &bodies, &buckets, &[false; 4], |index, _, _| {
                Ok::<_, &str>(index == 1)
            })
            .unwrap();
        let flags = prepared.exclusion_flags().to_vec();
        for mask in [0, 1, 0x20, 0x21, u32::MAX] {
            for hits in [[true; 4], [false, true, true, true], [false; 4]] {
                let mut fresh_trace = [usize::MAX; 8];
                let mut retained_trace = [usize::MAX; 8];
                let mut count = 0;
                let fresh = prepared
                    .first_contact(GroundPosition { x: 0, y: 0 }, mask, |index, _, _| {
                        fresh_trace[count] = index;
                        count += 1;
                        Ok::<_, &str>(hits[index])
                    })
                    .unwrap();
                count = 0;
                let retained = first_contact_with_exclusions(
                    0,
                    &bodies,
                    &buckets,
                    &flags,
                    GroundPosition { x: 0, y: 0 },
                    mask,
                    |index, _, _| {
                        retained_trace[count] = index;
                        count += 1;
                        Ok::<_, &str>(hits[index])
                    },
                )
                .unwrap();
                assert_eq!((retained, retained_trace), (fresh, fresh_trace));
            }
        }
    }

    #[test]
    fn query_scans_category_then_slot_order_and_stops_on_first_hit() {
        let bodies = [
            body(1, true, 0, 0),
            body(2, true, 0, 0),
            body(3, true, 0, 0),
        ];
        let first = [None, Some(2), Some(0)];
        let later = [Some(1)];
        let mut buckets = buckets(&first);
        buckets[31] = &later;
        let prepared =
            PreparedContacts::prepare(actor(0), &bodies, &buckets, &[false; 3], |_, _, _| {
                Ok::<_, &str>(false)
            })
            .unwrap();
        let mut trace = [usize::MAX; 3];
        let mut count = 0;
        let hit = prepared
            .first_contact(GroundPosition { x: 0, y: 0 }, 0x8000_0001, |index, _, _| {
                trace[count] = index;
                count += 1;
                Ok::<_, &str>(index == 0)
            })
            .unwrap();
        assert_eq!(hit, Some(0));
        assert_eq!((count, trace), (2, [2, 0, usize::MAX]));
    }

    #[test]
    fn current_baseline_and_candidate_masks_positions_are_distinct() {
        let bodies = [body(1, true, 0x18000, -1), body(2, true, 0, 0)];
        let first = [Some(0)];
        let second = [Some(1)];
        let mut buckets = buckets(&first);
        buckets[1] = &second;
        let mut calls = 0;
        let prepared = PreparedContacts::prepare_for_query(
            RegistryActor {
                current_position: GroundPosition::new(0x8000, 0x8000),
                ..actor(1)
            },
            &bodies,
            &buckets,
            &[false, false],
            2,
            |index, dx, dy| {
                calls += 1;
                assert_eq!((index, dx, dy), (0, 1, -1));
                Ok::<_, &str>(true)
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        let hit = prepared
            .first_contact(GroundPosition { x: 0x18000, y: -1 }, 2, |index, dx, dy| {
                assert_eq!((index, dx, dy), (1, -1, 1));
                Ok::<_, &str>(true)
            })
            .unwrap();
        assert_eq!(hit, Some(1));
        assert_eq!(prepared.exclusion_flags(), [true, false]);
    }

    #[test]
    fn repeated_bucket_references_repeat_callbacks_and_share_one_exclusion_flag() {
        let bodies = [body(1, true, 0, 0)];
        let slots = [Some(0), None, Some(0)];
        let other = [Some(0)];
        let mut buckets = buckets(&slots);
        buckets[1] = &other;
        let mut calls = 0;
        let prepared =
            PreparedContacts::prepare(actor(3), &bodies, &buckets, &[true], |_, _, _| {
                calls += 1;
                Ok::<_, &str>(calls == 3)
            })
            .unwrap();
        assert_eq!(calls, 3);
        assert_eq!(prepared.exclusion_flags(), [true]);
        assert_eq!(
            prepared
                .first_contact(
                    GroundPosition { x: 0, y: 0 },
                    3,
                    |_, _, _| -> Result<bool, &str> { panic!("excluded duplicate") }
                )
                .unwrap(),
            None
        );
        let prepared =
            PreparedContacts::prepare(actor(0), &bodies, &buckets, &[false], |_, _, _| {
                Ok::<_, &str>(false)
            })
            .unwrap();
        let mut calls = 0;
        assert_eq!(
            prepared
                .first_contact(GroundPosition { x: 0, y: 0 }, 3, |_, _, _| {
                    calls += 1;
                    Ok::<_, &str>(false)
                })
                .unwrap(),
            None
        );
        assert_eq!(calls, 3);
    }

    #[test]
    fn candidate_filter_skips_self_disabled_and_current_overlaps() {
        let bodies = [
            body(0, true, 0, 0),
            body(1, false, 0, 0),
            body(2, true, 0, 0),
            body(3, true, 0, 0),
        ];
        let slots = [Some(0), Some(1), Some(2), Some(3)];
        let buckets = buckets(&slots);
        let prepared = PreparedContacts::prepare(
            actor(0),
            &bodies,
            &buckets,
            &[false, false, true, false],
            |_, _, _| Ok::<_, &str>(false),
        )
        .unwrap();
        let mut calls = 0;
        assert_eq!(
            prepared
                .first_contact(GroundPosition { x: 0, y: 0 }, 1, |index, _, _| {
                    calls += 1;
                    assert_eq!(index, 3);
                    Ok::<_, &str>(true)
                })
                .unwrap(),
            Some(3)
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn zero_query_skips_baseline_and_candidate_callbacks() {
        let bodies = [body(1, true, 0, 0)];
        let slots = [Some(0)];
        let buckets = buckets(&slots);
        let prepared = PreparedContacts::prepare_for_query::<&str>(
            actor(1),
            &bodies,
            &buckets,
            &[true],
            0,
            |_, _, _| panic!("zero query baseline"),
        )
        .unwrap();
        assert_eq!(prepared.exclusion_flags(), [true]);
        assert_eq!(
            prepared
                .first_contact::<&str>(GroundPosition { x: 0, y: 0 }, 0, |_, _, _| panic!(
                    "zero query candidate"
                ))
                .unwrap(),
            None
        );
        assert_eq!(
            prepared.first_contact::<&str>(GroundPosition { x: 0, y: 0 }, 1, |_, _, _| panic!(
                "missing baseline"
            )),
            Err(ContactRegistryError::BaselineNotPrepared)
        );
    }

    #[test]
    fn signed_words_shift_before_subtract_without_losing_fractional_or_wide_deltas() {
        let bodies = [body(1, true, i32::MAX, i32::MIN)];
        let slots = [Some(0)];
        let buckets = buckets(&slots);
        let prepared =
            PreparedContacts::prepare(actor(0), &bodies, &buckets, &[false], |_, _, _| {
                Ok::<_, &str>(false)
            })
            .unwrap();
        prepared
            .first_contact(GroundPosition::new(i32::MIN, i32::MAX), 1, |_, dx, dy| {
                assert_eq!((dx, dy), (65535, -65535));
                Ok::<_, &str>(false)
            })
            .unwrap();
        prepared
            .first_contact(GroundPosition { x: 65535, y: -1 }, 1, |_, dx, dy| {
                assert_eq!((dx, dy), (32767, -32767));
                Ok::<_, &str>(false)
            })
            .unwrap();
    }

    #[test]
    fn empty_buckets_and_empty_registry_need_no_overlap_calls() {
        let buckets = [&[][..]; 32];
        let prepared =
            PreparedContacts::prepare::<&str>(actor(u32::MAX), &[], &buckets, &[], |_, _, _| {
                panic!("empty baseline")
            })
            .unwrap();
        assert_eq!(prepared.exclusion_flags(), []);
        assert_eq!(
            prepared
                .first_contact::<&str>(GroundPosition { x: 0, y: 0 }, u32::MAX, |_, _, _| panic!(
                    "empty candidate"
                ))
                .unwrap(),
            None
        );
    }

    #[test]
    fn invalid_references_identities_flags_and_caps_fail_before_callbacks() {
        let bodies = [body(1, true, 0, 0)];
        let invalid = [Some(1)];
        let buckets = buckets(&invalid);
        assert!(matches!(
            PreparedContacts::prepare::<&str>(
                actor(0),
                &bodies,
                &buckets,
                &[false],
                |_, _, _| panic!("invalid reference")
            ),
            Err(ContactRegistryError::InvalidBucketReference { .. })
        ));
        let empty = [&[][..]; 32];
        assert!(matches!(
            PreparedContacts::prepare::<&str>(actor(0), &bodies, &empty, &[], |_, _, _| panic!(
                "flag mismatch"
            )),
            Err(ContactRegistryError::InitialFlagsMismatch { .. })
        ));
        let duplicate = [bodies[0], bodies[0]];
        assert!(matches!(
            PreparedContacts::prepare::<&str>(
                actor(0),
                &duplicate,
                &empty,
                &[false; 2],
                |_, _, _| panic!("duplicate identity")
            ),
            Err(ContactRegistryError::DuplicateBodyId { .. })
        ));
        let excess = [bodies[0]; MAX_REGISTRY_BODIES + 1];
        assert!(matches!(
            PreparedContacts::prepare::<&str>(
                actor(0),
                &excess,
                &empty,
                &[false; MAX_REGISTRY_BODIES + 1],
                |_, _, _| panic!("body cap")
            ),
            Err(ContactRegistryError::TooManyBodies { .. })
        ));
        let many_slots = [None; MAX_REGISTRY_BUCKET_SLOTS + 1];
        let buckets = super::tests::buckets(&many_slots);
        assert!(matches!(
            PreparedContacts::prepare::<&str>(
                actor(0),
                &bodies,
                &buckets,
                &[false],
                |_, _, _| panic!("slot cap")
            ),
            Err(ContactRegistryError::TooManyBucketSlots { .. })
        ));
    }

    #[test]
    fn overlap_errors_preserve_initial_and_prepared_exclusions() {
        let bodies = [body(1, true, 0, 0)];
        let slots = [Some(0)];
        let buckets = buckets(&slots);
        let initial = [true];
        assert!(matches!(
            PreparedContacts::prepare(actor(1), &bodies, &buckets, &initial, |_, _, _| Err(
                "baseline"
            )),
            Err(ContactRegistryError::Overlap("baseline"))
        ));
        assert_eq!(initial, [true]);
        let prepared =
            PreparedContacts::prepare(actor(0), &bodies, &buckets, &[false], |_, _, _| {
                Ok::<_, &str>(false)
            })
            .unwrap();
        assert_eq!(
            prepared.first_contact(GroundPosition { x: 0, y: 0 }, 1, |_, _, _| Err("candidate")),
            Err(ContactRegistryError::Overlap("candidate"))
        );
        assert_eq!(prepared.exclusion_flags(), [false]);
    }

    #[test]
    fn large_body_set_checks_uniqueness_and_reports_earliest_duplicate() {
        let empty = [&[][..]; 32];
        let unique: [RegistryBody; 20] = core::array::from_fn(|i| body(100 - i as u32, true, 0, 0));
        PreparedContacts::prepare::<&str>(actor(0), &unique, &empty, &[false; 20], |_, _, _| {
            Ok(false)
        })
        .unwrap();

        let mut dup = unique;
        // Earliest duplicate in scan order is index 5 (id 99, matching index 1),
        // even though a numerically smaller duplicate (id 5) appears later.
        dup[1] = body(99, true, 0, 0);
        dup[5] = body(99, true, 0, 0);
        dup[10] = body(5, true, 0, 0);
        dup[15] = body(5, true, 0, 0);
        assert_eq!(
            PreparedContacts::prepare::<&str>(actor(0), &dup, &empty, &[false; 20], |_, _, _| {
                panic!("duplicate identity")
            })
            .unwrap_err(),
            ContactRegistryError::DuplicateBodyId { id: 99 }
        );
    }
}
