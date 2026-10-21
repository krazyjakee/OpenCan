//! Selected new65 entry from original4194f0 and direct helper41fd10.
//! The initial provider pair drives the complete table scan. Team-gate and
//! loaded-resource metadata are explicit caller-owned services, with no defaults.

use crate::movement_entry::MovementEntryServices;
use crate::provider_phase::{ProviderPhaseError, provider_phase_clear, provider_phase_enqueue};
use crate::worm_movement::WormMovementWords;
use crate::worm_state_entry::WormStateEntryOutcome;
use core::fmt;

pub trait MovementIdleServices: MovementEntryServices {
    /// Ordered415dd0(context+1158, raw team134) request. Only zero/nonzero is
    /// interpreted; no team, CPU, selected or enabled meaning is inferred.
    fn idle_team_gate(&mut self, actor: &WormMovementWords) -> Result<u32, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementIdleError<E> {
    UnsupportedEdge { old_mode: u32, new_mode: u32 },
    UnsupportedTailWord { offset: u16, word: u32 },
    Service(E),
    Provider(ProviderPhaseError),
}

impl<E> From<E> for MovementIdleError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for MovementIdleError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEdge { old_mode, new_mode } => {
                write!(f, "unsupported idle entry {old_mode:#x} -> {new_mode:#x}")
            }
            Self::UnsupportedTailWord { offset, word } => {
                write!(f, "unsupported idle entry tail +{offset:#x}: {word:#x}")
            }
            Self::Service(error) => write!(f, "idle entry service: {error}"),
            Self::Provider(error) => error.fmt(f),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for MovementIdleError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            Self::Provider(error) => Some(error),
            _ => None,
        }
    }
}

// Physical order of the23 zero-third rows from the complete41-row478ad0 table.
// The18 thirdword1 rows issue no request and are omitted. Do not break on match.
const IDLE_TRANSITIONS: [(u32, u32); 23] = [
    (0x109, 0x129),
    (0x123, 0x126),
    (0x93, 0x94),
    (0x11d, 0x120),
    (0x10f, 0x112),
    (0x12f, 0x132),
    (0x147, 0x156),
    (0x153, 0x156),
    (0x141, 0x156),
    (0x14b, 0x156),
    (0x12c, 0x132),
    (0x13e, 0x13b),
    (0x135, 0x13b),
    (0xd9, 0xdc),
    (0xe5, 0xe8),
    (0xeb, 0xee),
    (0xf1, 0xf4),
    (0xf7, 0xfa),
    (0xfd, 0x100),
    (0x90, 0x94),
    (0xdf, 0xe2),
    (0x5e, 0x61),
    (0x64, 0x67),
];

/// Complete only66/77/7b→65 with zero22c/2a0. Words/provider commit only after
/// all requests succeed; earlier external service observations survive errors
/// unless the enclosing owner stages those services too. No pose/velocity is
/// changed, and an unmatched initial resource retains the whole provider queue.
pub fn movement_idle_entry<S: MovementIdleServices>(
    words: &mut WormMovementWords,
    context_9d1d: u8,
    services: &mut S,
) -> Result<WormStateEntryOutcome, MovementIdleError<S::Error>> {
    movement_idle_entry_bound(words, context_9d1d, None, services)
}

///The normal resource owner can supply the exact selected follow-through
///metadata without changing the movement owner's fixed common resource table.
///This borrow is used only for the matching41fd10 row on this entry.
pub(crate) fn movement_idle_entry_bound<S: MovementIdleServices>(
    words: &mut WormMovementWords,
    context_9d1d: u8,
    pose: Option<crate::provider_phase::ProviderPhaseEntry>,
    services: &mut S,
) -> Result<WormStateEntryOutcome, MovementIdleError<S::Error>> {
    let old_mode = words.body.contact.landing.entry.word_8c;
    if !matches!(old_mode, 0x65..=0x72 | 0x74 | 0x76..=0x7e) {
        return Err(MovementIdleError::UnsupportedEdge {
            old_mode,
            new_mode: 0x65,
        });
    }
    let word = words.body.contact.landing.entry.word_22c;
    if word != 0 {
        return Err(MovementIdleError::UnsupportedTailWord {
            offset: 0x22c,
            word,
        });
    }
    let mut next = *words;
    let pair = services.get_sprite_pair(&next.body.contact.landing.entry)?;
    if old_mode == 0x76 {
        next.body.contact.response_word_88 = 1;
    }
    if old_mode == 0x7a {
        next.body.word_a4 = 0;
    }
    crate::movement_entry::release_attachment(
        &mut next.body.contact.landing.entry,
        context_9d1d,
        services,
    )?;
    if next.body.contact.landing.entry.word_78 != 9 {
        services.remove_registry(&next.body.contact.landing.entry)?;
        next.body.contact.landing.entry.word_78 = 9;
        services.insert_registry(&next.body.contact.landing.entry)?;
    }
    next.body.contact.landing.entry.word_210 = 0;
    if next.control.word_13c == 0 {
        next.control.word_14c = 0;
    }

    // Direct41fd10 resets precede its mandatory team request. The duplicated
    // 210 store is original; no provider operation precedes this request.
    next.body.contact.landing.entry.word_210 = 0;
    next.control.word_214 = 0;
    next.control.word_218 = 0;
    next.body.contact.landing.entry.word_154 = 0;
    next.body.contact.landing.entry.word_18c = 1;
    let gate = services.idle_team_gate(&next)?;
    if !(gate != 0 && matches!(pair[0], 0x10f | 0x10c)) {
        for (source, resource) in IDLE_TRANSITIONS {
            if source != pair[0] {
                continue;
            }
            services.clear_sprite(&next.body.contact.landing.entry)?;
            provider_phase_clear(&mut next.provider);
            services.push_sprite(&next.body.contact.landing.entry, resource)?;
            let mut metadata = if let Some(pose) = pose.filter(|pose| pose.resource_8 == resource) {
                pose
            } else {
                services.metadata(resource)?
            };
            metadata.phase_c = 0;
            metadata.resource_8 = resource;
            provider_phase_enqueue(&mut next.provider, metadata)
                .map_err(MovementIdleError::Provider)?;
        }
    }
    let state_flag_return =
        crate::movement_entry::finish_entry(&mut next.body.contact.landing.entry, 0x65, services)?;
    *words = next;
    Ok(WormStateEntryOutcome { state_flag_return })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_step::GroundPosition;
    use crate::provider_phase::ProviderPhaseEntry;
    use crate::test_support::{MOVEMENT_ROW as ROW, movement_words};
    use crate::worm_movement::{MovementResourceRecord, MovementResources};
    use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

    fn fixture(mode: u32) -> WormMovementWords {
        let mut actor = movement_words(mode);
        actor.body.contact.landing.position = GroundPosition::new(-1, 0x12345678);
        actor.control.word_1cc = 1;
        actor
    }

    fn fixture_with_resource(mode: u32, resource: u32) -> WormMovementWords {
        let mut actor = fixture(mode);
        actor.provider.current.resource_8 = resource;
        actor
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Request {
        Pair,
        Free(u32),
        Remove,
        Insert,
        Gate,
        Clear,
        Push(u32),
        Metadata(u32),
        Register([u32; 2], u32),
        Flag([u32; 2], u32),
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Seen {
        request: Request,
        entry: WormStateEntryWords,
    }
    struct Services {
        pair: [u32; 2],
        gate: u32,
        fail_at: usize,
        requests: [Option<Seen>; 16],
        count: usize,
        gate_actor: Option<WormMovementWords>,
        resources: MovementResources,
    }
    impl Services {
        fn new(resource: u32, gate: u32) -> Self {
            Self {
                pair: [resource, ROW.phase_c],
                gate,
                fail_at: 0,
                requests: [None; 16],
                count: 0,
                gate_actor: None,
                resources: MovementResources::new(&[
                    MovementResourceRecord {
                        resource: 0x112,
                        rate: -9,
                        loop_word: 1,
                        divisor: 0,
                    },
                    MovementResourceRecord {
                        resource: 0x156,
                        rate: i32::MIN,
                        loop_word: 0,
                        divisor: -1,
                    },
                ])
                .unwrap(),
            }
        }
        fn record(&mut self, request: Request, entry: &WormStateEntryWords) -> Result<(), u8> {
            self.requests[self.count] = Some(Seen {
                request,
                entry: *entry,
            });
            self.count += 1;
            if self.count == self.fail_at {
                Err(7)
            } else {
                Ok(())
            }
        }
        fn kinds(&self) -> [Option<Request>; 16] {
            core::array::from_fn(|index| self.requests[index].map(|seen| seen.request))
        }
    }
    impl WormStateEntryServices for Services {
        type Error = u8;
        fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], u8> {
            self.record(Request::Pair, actor)?;
            Ok(self.pair)
        }
        fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Clear, actor)
        }
        fn push_sprite(&mut self, actor: &WormStateEntryWords, resource: u32) -> Result<(), u8> {
            self.record(Request::Push(resource), actor)
        }
        fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Remove, actor)
        }
        fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Insert, actor)
        }
        fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), u8> {
            self.record(Request::Free(word), actor)
        }
        fn register_state(
            &mut self,
            actor: &WormStateEntryWords,
            id: [u32; 2],
            mode: u32,
        ) -> Result<(), u8> {
            self.record(Request::Register(id, mode), actor)
        }
        fn state_flag(
            &mut self,
            actor: &WormStateEntryWords,
            id: [u32; 2],
            flag: u32,
        ) -> Result<u32, u8> {
            self.record(Request::Flag(id, flag), actor)?;
            Ok(0xfedcba98)
        }
    }
    impl MovementEntryServices for Services {
        fn metadata(&mut self, resource: u32) -> Result<ProviderPhaseEntry, u8> {
            let actor = self.requests[self.count - 1].unwrap().entry;
            self.record(Request::Metadata(resource), &actor)?;
            self.resources.lookup(resource).map_err(|_| 8)
        }
        fn jump_voice(&mut self, _: &WormMovementWords, _: u32, _: bool) -> Result<(), u8> {
            panic!("idle entry must not request jump voice")
        }
    }
    impl MovementIdleServices for Services {
        fn idle_team_gate(&mut self, actor: &WormMovementWords) -> Result<u32, u8> {
            self.gate_actor = Some(*actor);
            self.record(Request::Gate, &actor.body.contact.landing.entry)?;
            Ok(self.gate)
        }
    }

    #[test]
    fn ordinary_2e_and_25_idle_entries_retain_every_provider_word_and_pose() {
        for (mode, resource) in [(0x7b, 0x2e), (0x66, 0x25), (0x76, 0x2e)] {
            for gate in [0, u32::MAX] {
                let mut actor = fixture_with_resource(mode, resource);
                let before = actor;
                let mut services = Services::new(resource, gate);
                let outcome = movement_idle_entry(&mut actor, 255, &mut services).unwrap();
                assert_eq!(outcome.state_flag_return, 0xfedcba98);
                assert_eq!(actor.provider, before.provider);
                assert_eq!(
                    actor.body.contact.landing.position,
                    before.body.contact.landing.position
                );
                assert_eq!(actor.body.contact.landing.velocity_x, -7);
                assert_eq!(actor.body.contact.landing.entry.velocity_y, -0x60000);
                assert_eq!(
                    actor.body.contact.response_word_88,
                    if mode == 0x76 { 1 } else { 0xabcdef01 }
                );
                assert_eq!(actor.body.contact.landing.entry.word_8c, 0x65);
                assert_eq!(actor.control.word_214, 0);
                assert_eq!(actor.control.word_218, 0);
                assert_eq!(actor.body.contact.landing.entry.word_154, 0);
                assert_eq!(actor.body.contact.landing.entry.word_18c, 1);
                assert_eq!(services.count, 4);
                assert_eq!(
                    services.kinds()[..2],
                    [Some(Request::Pair), Some(Request::Gate)]
                );
                assert_eq!(
                    services
                        .gate_actor
                        .unwrap()
                        .body
                        .contact
                        .landing
                        .entry
                        .word_8c,
                    mode
                );
            }
        }
    }

    #[test]
    fn team_gate_skips_10f_mapping_only_when_the_full_return_word_is_nonzero() {
        for gate in [0, 1, 0x10000, u32::MAX] {
            let mut actor = fixture_with_resource(0x77, 0x10f);
            let before = actor.provider;
            let mut services = Services::new(0x10f, gate);
            movement_idle_entry(&mut actor, 0, &mut services).unwrap();
            assert_eq!(services.kinds()[1], Some(Request::Gate));
            if gate == 0 {
                assert_eq!(actor.provider.current.resource_8, 0x112);
                assert_eq!(actor.provider.current.divisor_18, 0);
                assert_eq!(services.count, 7);
            } else {
                assert_eq!(actor.provider, before);
                assert_eq!(services.count, 4);
            }
        }
    }

    #[test]
    fn landing_14b_mapping_loads_supplied_metadata_after_clear_and_push() {
        let mut actor = fixture_with_resource(0x77, 0x14b);
        let mut services = Services::new(0x14b, u32::MAX);
        movement_idle_entry(&mut actor, 0, &mut services).unwrap();
        assert_eq!(
            services.kinds()[..5],
            [
                Some(Request::Pair),
                Some(Request::Gate),
                Some(Request::Clear),
                Some(Request::Push(0x156)),
                Some(Request::Metadata(0x156))
            ]
        );
        assert_eq!(
            actor.provider.current,
            services.resources.lookup(0x156).unwrap()
        );
        assert_eq!(actor.provider.pending_tail_1c, 1);
        assert_eq!(actor.provider.cursor_20, 1);
        assert_eq!(actor.provider.entries[0], actor.provider.current);
        assert!(actor.provider.entries[1..].iter().all(|row| *row == ROW));
    }

    #[test]
    fn full_13c_and_free_order_are_observed_before_the_idle_helper_resets() {
        for word in [0, 1, 0x10000, u32::MAX] {
            let mut actor = fixture(0x7b);
            actor.control.word_13c = word;
            actor.body.contact.landing.entry.word_104 = u32::MAX;
            actor.body.contact.landing.entry.word_78 = 3;
            let mut services = Services::new(0x2e, 0);
            movement_idle_entry(&mut actor, 0xab, &mut services).unwrap();
            assert_eq!(
                services.kinds()[..5],
                [
                    Some(Request::Pair),
                    Some(Request::Free(0xdeadbeef)),
                    Some(Request::Remove),
                    Some(Request::Insert),
                    Some(Request::Gate)
                ]
            );
            let free = services.requests[1].unwrap().entry;
            assert_eq!(free.word_154, 0xab);
            assert_eq!(free.word_104, u32::MAX);
            assert_eq!(free.word_130, 0xdeadbeef);
            let remove = services.requests[2].unwrap().entry;
            assert_eq!(remove.word_130, 0);
            assert_eq!(remove.word_104, 0);
            assert_eq!(remove.word_a0, 0x10000);
            assert_eq!(remove.word_78, 3);
            assert_eq!(services.requests[3].unwrap().entry.word_78, 9);
            let gate = services.gate_actor.unwrap();
            assert_eq!(gate.body.contact.landing.entry.word_154, 0);
            assert_eq!(gate.control.word_214, 0);
            assert_eq!(gate.control.word_218, 0);
            assert_eq!(actor.control.word_13c, word);
            assert_eq!(
                actor.control.word_14c,
                if word == 0 { 0 } else { 0xabcdef01 }
            );
        }
    }

    #[test]
    fn nonzero_third_rows_and_full_word_nonmatches_do_not_reset_the_provider() {
        for resource in [0x17d, 0x70, 0x10c, 0x10014b, u32::MAX] {
            let mut actor = fixture_with_resource(0x77, resource);
            let before = actor.provider;
            let mut services = Services::new(resource, 0);
            movement_idle_entry(&mut actor, 0, &mut services).unwrap();
            assert_eq!(actor.provider, before);
            assert_eq!(services.count, 4);
        }
    }

    #[test]
    fn metadata_and_final_flag_failures_retain_all_owned_words_and_prior_requests() {
        for fail_at in [2, 5, 6, 7] {
            let mut actor = fixture_with_resource(0x77, 0x14b);
            let before = actor;
            let mut services = Services::new(0x14b, 0);
            services.fail_at = fail_at;
            assert_eq!(
                movement_idle_entry(&mut actor, 0, &mut services),
                Err(MovementIdleError::Service(7))
            );
            assert_eq!(actor, before);
            assert_eq!(services.count, fail_at);
            assert!(services.requests[..fail_at].iter().all(Option::is_some));
        }
    }

    #[test]
    fn digging_and_girder_idle_rows_borrow_selected_metadata_without_replacing_common_resources() {
        for (mode, source, target) in [(0x6e, 0x93, 0x94), (0x6e, 0x90, 0x94), (0x6b, 0x5e, 0x61)] {
            let mut actor = fixture_with_resource(mode, source);
            let position = actor.body.contact.landing.position;
            let mut services = Services::new(source, 0);
            let resources = services.resources;
            let pose = ProviderPhaseEntry {
                resource_8: target,
                phase_c: 12345,
                rate_10: -9,
                loop_14: 1,
                divisor_18: 7,
            };
            movement_idle_entry_bound(&mut actor, 0x85, Some(pose), &mut services).unwrap();
            assert_eq!(actor.body.contact.landing.position, position);
            assert_eq!(actor.body.contact.landing.entry.word_8c, 0x65);
            assert_eq!(
                actor.provider.current,
                ProviderPhaseEntry { phase_c: 0, ..pose }
            );
            assert_eq!(services.resources, resources);
            assert!(
                services
                    .requests
                    .iter()
                    .flatten()
                    .any(|seen| seen.request == Request::Push(target))
            );
            assert!(
                !services
                    .requests
                    .iter()
                    .flatten()
                    .any(|seen| matches!(seen.request, Request::Metadata(_)))
            );
        }
        //Torch's actual restored aim70 has a nonzero-third row:41fd10
        //does not replace it with a fabricated generic idle animation.
        let mut actor = fixture_with_resource(0x71, 0x70);
        let provider = actor.provider;
        movement_idle_entry_bound(&mut actor, 0, None, &mut Services::new(0x70, 0)).unwrap();
        assert_eq!(actor.provider, provider);
    }

    #[test]
    fn borrowed_dig_idle_metadata_does_not_hide_wrong_resource_or_late_entry_failure() {
        let pose = ProviderPhaseEntry {
            resource_8: 0x94,
            phase_c: 9,
            rate_10: 7,
            loop_14: 1,
            divisor_18: 6,
        };
        let mut wrong = fixture_with_resource(0x6b, 0x5e);
        let before = wrong;
        assert!(
            movement_idle_entry_bound(&mut wrong, 0, Some(pose), &mut Services::new(0x5e, 0))
                .is_err()
        );
        assert_eq!(wrong, before);
        let mut actor = fixture_with_resource(0x6e, 0x93);
        let before = actor;
        let mut services = Services::new(0x93, 0);
        services.fail_at = 6; //The real final roster flag, after provider append.
        assert_eq!(
            movement_idle_entry_bound(&mut actor, 0, Some(pose), &mut services),
            Err(MovementIdleError::Service(7))
        );
        assert_eq!(actor, before);
        assert_eq!(
            services.requests[5].unwrap().request,
            Request::Flag(
                [
                    before.body.contact.landing.entry.word_134,
                    before.body.contact.landing.entry.word_138
                ],
                0
            )
        );
    }

    #[test]
    fn unsupported_edges_and_tail_words_reject_before_the_initial_pair_request() {
        for mode in [0, 0x73, 0x75, 0x10077] {
            let mut actor = fixture(mode);
            let before = actor;
            let mut services = Services::new(0x2e, 0);
            assert_eq!(
                movement_idle_entry(&mut actor, 0, &mut services),
                Err(MovementIdleError::UnsupportedEdge {
                    old_mode: mode,
                    new_mode: 0x65
                })
            );
            assert_eq!(actor, before);
            assert_eq!(services.count, 0);
        }
        let mut actor = fixture(0x7b);
        actor.body.contact.landing.entry.word_22c = u32::MAX;
        let before = actor;
        let mut services = Services::new(0x2e, 0);
        assert_eq!(
            movement_idle_entry(&mut actor, 0, &mut services),
            Err(MovementIdleError::UnsupportedTailWord {
                offset: 0x22c,
                word: u32::MAX
            })
        );
        assert_eq!(actor, before);
        assert_eq!(services.count, 0);
    }
}
