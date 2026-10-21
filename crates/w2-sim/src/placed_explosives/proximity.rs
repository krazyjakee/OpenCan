use crate::ground_step::GroundPosition;

///One actual physical entry yielded NOW by the sole live registry iterator.
///No enabled, sleeping, owner, team or self-exclusion filter is present in
///4523a0. The registry owns its own admission; this predicate adds only mask
///and distance checks. Identity zero is a valid Rust physical slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineCandidate {
    pub identity: u32,
    ///Full virtual50 word; x86 SHL consumes only its low five bits.
    pub category: u32,
    pub position: GroundPosition,
}

///4523a0: first matching physical entry in live virtual38/3c iteration order.
///Sample a candidate after every preceding synchronous receiver. This owns
///neither a copied candidate list nor a second registry. Errors belong to the
///outer transaction and do not turn into a successful empty query.
pub fn mine_proximity<E>(
    origin: GroundPosition,
    radius: i32,
    category_mask: u32,
    mut next: impl FnMut() -> Result<Option<MineCandidate>, E>,
) -> Result<Option<u32>, E> {
    while let Some(candidate) = next()? {
        if category_mask & 1_u32.wrapping_shl(candidate.category) == 0 {
            continue;
        }
        //SUB before SAR16 matters for negative fractional displacement.
        //Native absolute/add/CMP preserve full signed wrapping semantics.
        let dx = (origin.x.wrapping_sub(candidate.position.x) >> 16).wrapping_abs();
        let dy = (origin.y.wrapping_sub(candidate.position.y) >> 16).wrapping_abs();
        if dx.wrapping_add(dy) <= radius {
            return Ok(Some(candidate.identity));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(identity: u32, category: u32, x: i32, y: i32) -> MineCandidate {
        MineCandidate {
            identity,
            category,
            position: GroundPosition { x, y },
        }
    }
    fn query(
        origin: GroundPosition,
        radius: i32,
        mask: u32,
        candidates: &[MineCandidate],
    ) -> Option<u32> {
        let mut iter = candidates.iter().copied();
        mine_proximity(origin, radius, mask, || Ok::<_, ()>(iter.next())).unwrap()
    }

    #[test]
    fn live_first_match_not_nearest_owner_or_nonzero_identity_wins() {
        let origin = GroundPosition { x: 0, y: 0 };
        let candidates = [candidate(0, 9, 3 << 16, 4 << 16), candidate(8, 9, 0, 0)];
        assert_eq!(query(origin, 7, 1 << 9, &candidates), Some(0));
        assert_eq!(query(origin, 6, 1 << 9, &candidates), Some(8));
        assert_eq!(query(origin, 6, 1 << 10, &candidates), None);
    }

    #[test]
    fn distance_is_inclusive_manhattan_and_subtraction_precedes_fractional_floor() {
        let origin = GroundPosition { x: 0, y: 0 };
        assert_eq!(
            query(origin, 5, 1, &[candidate(1, 0, 3 << 16, 3 << 16)]),
            None
        );
        assert_eq!(
            query(origin, 6, 1, &[candidate(1, 0, 3 << 16, 3 << 16)]),
            Some(1)
        );
        assert_eq!(query(origin, 0, 1, &[candidate(1, 0, 1, 0)]), None);
        assert_eq!(query(origin, 0, 1, &[candidate(1, 0, -1, 0)]), Some(1));
        let origin = GroundPosition { x: 65535, y: 65535 };
        assert_eq!(query(origin, 0, 1, &[candidate(1, 0, 65536, 65536)]), None);
    }

    #[test]
    fn category_shift_uses_native_low_five_bits_and_radius_keeps_signed_word() {
        let origin = GroundPosition { x: 0, y: 0 };
        for category in [9, 41, 265, 0xffff_ffe9] {
            assert_eq!(
                query(origin, 0, 1 << 9, &[candidate(1, category, 0, 0)]),
                Some(1)
            );
        }
        assert_eq!(query(origin, -1, u32::MAX, &[candidate(1, 9, 0, 0)]), None);
        //SUB wraps before the signed arithmetic shift; no i64 geometry rewrite.
        let origin = GroundPosition { x: i32::MIN, y: 0 };
        assert_eq!(
            query(origin, 1, 1, &[candidate(1, 0, i32::MAX, 0)]),
            Some(1)
        );
    }

    #[test]
    fn matching_entry_stops_iteration_and_real_iterator_failure_is_propagated() {
        let origin = GroundPosition { x: 0, y: 0 };
        let mut visits = 0;
        let result = mine_proximity(origin, 0, 1, || {
            visits += 1;
            if visits == 1 {
                Ok(candidate(1, 0, 0, 0).into())
            } else {
                Err("must not visit after first hit")
            }
        });
        assert_eq!(result, Ok(Some(1)));
        assert_eq!(visits, 1);
        assert_eq!(
            mine_proximity::<&str>(origin, 0, 1, || Err("registry error")),
            Err("registry error")
        );
    }
}
