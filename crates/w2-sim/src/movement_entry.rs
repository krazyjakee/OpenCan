//! Selected movement state entries from original4194f0.
//! Actor/provider words are staged; external requests require the enclosing
//! owner's transaction. No resource metadata or voice handle defaults exist.

use crate::provider_phase::{
    ProviderPhaseEntry, ProviderPhaseError, provider_phase_clear, provider_phase_enqueue,
};
use crate::worm_movement::WormMovementWords;
use crate::worm_state_entry::{WormStateEntryOutcome, WormStateEntryServices, WormStateEntryWords};
use core::fmt;

pub trait MovementEntryServices: WormStateEntryServices {
    /// Actual loaded-SPR metadata, e.g.ProviderPhaseEntry::from_loaded_sprite.
    /// This boundary forces the original explicit resource/initial-phase words.
    fn metadata(&mut self, resource: u32) -> Result<ProviderPhaseEntry, Self::Error>;
    /// Own the original resolve/free/play318 lifecycle internally. Cue is the
    /// raw original value; banked selects actual team lookup versus direct cue.
    fn jump_voice(
        &mut self,
        actor: &WormMovementWords,
        cue: u32,
        banked: bool,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementEntryError<E> {
    UnsupportedEdge { old_mode: u32, new_mode: u32 },
    UnsupportedTailWord { offset: u16, word: u32 },
    Service(E),
    Provider(ProviderPhaseError),
}
impl<E> From<E> for MovementEntryError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for MovementEntryError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEdge { old_mode, new_mode } => write!(
                f,
                "unsupported movement entry {old_mode:#x} -> {new_mode:#x}"
            ),
            Self::UnsupportedTailWord { offset, word } => {
                write!(f, "unsupported movement entry tail +{offset:#x}: {word:#x}")
            }
            Self::Service(error) => write!(f, "movement entry service: {error}"),
            Self::Provider(error) => error.fmt(f),
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for MovementEntryError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            Self::Provider(error) => Some(error),
            _ => None,
        }
    }
}

/// Complete only65/66→75,75→76,76→77 and65→66. Idle65 needs a separate profile.
/// Pair is read before writes. Original response/104/free/category/210 work
/// precedes provider operations, then voice, mode store and final notifications.
/// Errors preserve all input actor/provider words, but external service effects
/// and observations survive unless the enclosing owner also stages them.
pub fn movement_entry<S: MovementEntryServices>(
    words: &mut WormMovementWords,
    new_mode: u32,
    context_9d1d: u8,
    services: &mut S,
) -> Result<WormStateEntryOutcome, MovementEntryError<S::Error>> {
    movement_entry_recovery(words, new_mode, context_9d1d, None, services)
}

/// The recovery cue is drawn by the enclosing transactional RNG owner, only
/// for the original hurt-landing branch. Other entries consume no random draw.
/// The normal match owns the actual class2 herd2a0 and its425 retirement.
pub(crate) fn movement_entry_recovery<S: MovementEntryServices>(
    words: &mut WormMovementWords,
    new_mode: u32,
    context_9d1d: u8,
    recovery_cue: Option<u32>,
    services: &mut S,
) -> Result<WormStateEntryOutcome, MovementEntryError<S::Error>> {
    let old_mode = words.body.contact.landing.entry.word_8c;
    if !matches!(
        (old_mode, new_mode),
        (0x65 | 0x66, 0x75)
            | (0x65 | 0x66 | 0x75 | 0x77, 0x7b)
            | (0x75, 0x76)
            | (0x76 | 0x7b, 0x77)
            | (0x65, 0x66)
            //Kind1/426 enters7c directly, including repeated7c hits.
            //4194f0 shares the same category/provider tail with7d.
            | (0x65..=0x6e | 0x71 | 0x74..=0x77 | 0x7b..=0x7e, 0x7c | 0x7d)
            //418a50's actual skipped-water callback enters7e even from
            //the water-only83 body. No recovery immunity is tested there.
            | (0x65..=0x6e | 0x71 | 0x74..=0x77 | 0x7b..=0x7e | 0x83, 0x7e)
            | (0x7c..=0x7e, 0x74)
            | (0x74, 0x7b)
            | (0x7a, 0x77)
            | (0x6f | 0x70 | 0x72 | 0x78..=0x7a, 0x7c..=0x7e)
    ) {
        return Err(MovementEntryError::UnsupportedEdge { old_mode, new_mode });
    }
    if new_mode == 0x74
        && ((words.body.contact.landing.entry.word_210 != 0 && recovery_cue.is_none())
            || (words.body.contact.landing.entry.word_210 == 0 && old_mode != 0x7c))
    {
        return Err(MovementEntryError::UnsupportedEdge { old_mode, new_mode });
    }
    //Normal4194f0 recovery does not reject or clear a flying22c head.
    //Its next421c90 prefix decides cancellation from the new live mode.
    let word = words.body.contact.landing.entry.word_22c;
    if word != 0 && !matches!(new_mode, 0x7c..=0x7e) {
        return Err(MovementEntryError::UnsupportedTailWord {
            offset: 0x22c,
            word,
        });
    }
    let mut next = *words;
    let pair = services.get_sprite_pair(&next.body.contact.landing.entry)?;
    //4194f0 restores the Fire Punch200 collision flag on EVERY exit, including
    //the generic fast-fall/direct426 recovery route. Its actor/provider/entry
    //requests remain staged together, so a rejected exit retains the old mask.
    if old_mode == 0x6c {
        next.body.word_7c |= 0x200;
    }
    if old_mode == 0x7a {
        next.body.word_a4 = 0;
    }

    if new_mode == 0x76 {
        next.body.contact.response_word_88 = 0;
    } else if old_mode == 0x76 {
        next.body.contact.response_word_88 = 1;
    }
    release_attachment(&mut next.body.contact.landing.entry, context_9d1d, services)?;
    //The normal4194f0 low-impulse recovery path exits6f too. Its common
    //virtual6c/64 writes restore held90/stepping84 without changing velocity.
    //Only the match profile above admits these new edges.
    if old_mode == 0x6f {
        next.body.word_90 = 0;
        next.body.word_84 = 1;
    }
    let category = match new_mode {
        0x76 => 11,
        0x74 | 0x7c | 0x7d | 0x7e => 10,
        _ => 9,
    };
    if next.body.contact.landing.entry.word_78 != category {
        services.remove_registry(&next.body.contact.landing.entry)?;
        next.body.contact.landing.entry.word_78 = category;
        services.insert_registry(&next.body.contact.landing.entry)?;
    }
    if new_mode != 0x74 {
        next.body.contact.landing.entry.word_210 = 0;
    }
    if !matches!(new_mode, 0x75 | 0x76 | 0x77 | 0x7b) && next.control.word_13c == 0 {
        next.control.word_14c = 0;
    }
    let resource = match new_mode {
        0x75 => 0x18,
        0x7b => 0x2e,
        0x76 => {
            if next.control.word_274 == 0 {
                0x1b
            } else {
                0x1e
            }
        }
        0x66 => 0x25,
        0x7d => 0x17,
        0x7e => 0x12,
        0x7c => 0x1ad,
        0x74 if next.body.contact.landing.entry.word_210 != 0 => 0x1b6,
        0x74 if old_mode == 0x7c => {
            if next.control.word_218 <= 0x80000 {
                0x1b0
            } else {
                0x1b3
            }
        }
        0x77 => {
            if old_mode == 0x7a {
                0x78
            } else if pair[0] == 0x14a {
                0x14b
            } else if next.body.contact.landing.entry.velocity_y.wrapping_abs() >= 0x60000 {
                0x22
            } else {
                0x1f
            }
        }
        _ => unreachable!("validated movement entry"),
    };
    services.clear_sprite(&next.body.contact.landing.entry)?;
    provider_phase_clear(&mut next.provider);
    services.push_sprite(&next.body.contact.landing.entry, resource)?;
    let mut metadata = services.metadata(resource)?;
    metadata.phase_c = 0;
    metadata.resource_8 = resource;
    provider_phase_enqueue(&mut next.provider, metadata).map_err(MovementEntryError::Provider)?;
    if new_mode == 0x7d {
        next.body.contact.landing.angle_d4 = 0;
    }
    if new_mode == 0x74 && next.body.contact.landing.entry.word_210 != 0 {
        services.jump_voice(&next, recovery_cue.unwrap(), false)?;
    }
    if new_mode == 0x76 {
        let (cue, banked) = if next.control.word_270 >= 1 {
            (0x19, true)
        } else if next.control.word_274 == 0 {
            (0x1a, true)
        } else {
            (0x1f, false)
        };
        services.jump_voice(&next, cue, banked)?;
    }
    if matches!(new_mode, 0x74 | 0x77) {
        next.body.contact.landing.entry.word_18c = 1;
    }
    let state_flag_return = finish_entry(&mut next.body.contact.landing.entry, new_mode, services)?;
    *words = next;
    Ok(WormStateEntryOutcome { state_flag_return })
}

/// Release a retained 104/130 attachment and restore the a0 scale.
pub(crate) fn release_attachment<S: WormStateEntryServices>(
    entry: &mut WormStateEntryWords,
    context_9d1d: u8,
    services: &mut S,
) -> Result<(), S::Error> {
    if entry.word_104 != 0 {
        entry.word_154 = u32::from(context_9d1d);
        services.free_word(entry, entry.word_130)?;
        entry.word_130 = 0;
    }
    entry.word_104 = 0;
    entry.word_a0 = 0x10000;
    Ok(())
}

/// Store the new mode, then register it and report the herd state flag.
pub(crate) fn finish_entry<S: WormStateEntryServices>(
    entry: &mut WormStateEntryWords,
    new_mode: u32,
    services: &mut S,
) -> Result<u32, S::Error> {
    entry.word_8c = new_mode;
    let identity = [entry.word_134, entry.word_138];
    services.register_state(entry, identity, new_mode)?;
    services.state_flag(entry, identity, u32::from(entry.word_2a0 != 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_step::GroundPosition;
    use crate::test_support::{MOVEMENT_ROW, movement_words};
    use crate::worm_state_entry::WormStateEntryWords;

    const ROW: ProviderPhaseEntry = ProviderPhaseEntry {
        resource_8: 0x80000000,
        ..MOVEMENT_ROW
    };
    fn fixture(mode: u32) -> WormMovementWords {
        let mut actor = movement_words(mode);
        let entry = &mut actor.body.contact.landing.entry;
        entry.word_78 = 3;
        entry.word_104 = 1;
        entry.velocity_y = 0x60000;
        actor.body.contact.landing.position = GroundPosition::new(-1, 0x12345678);
        actor.control.word_1cc = 1;
        actor.control.word_214 = 0;
        actor.control.word_218 = 0;
        actor.provider.current = ROW;
        actor.provider.entries = [ROW; 16];
        actor
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Request {
        Pair,
        Free(u32),
        Remove,
        Insert,
        Clear,
        Push(u32),
        Metadata(u32),
        Voice(u32, bool),
        Register([u32; 2], u32),
        Flag([u32; 2], u32),
    }
    #[derive(Debug)]
    struct BoundedList<T: Copy, const N: usize> {
        rows: [T; N],
        len: usize,
    }
    impl<T: Copy, const N: usize> BoundedList<T, N> {
        fn new(value: T) -> Self {
            Self {
                rows: [value; N],
                len: 0,
            }
        }
        fn push(&mut self, value: T) {
            assert!(self.len < N);
            self.rows[self.len] = value;
            self.len += 1;
        }
    }
    impl<T: Copy, const N: usize> core::ops::Deref for BoundedList<T, N> {
        type Target = [T];
        fn deref(&self) -> &[T] {
            &self.rows[..self.len]
        }
    }
    impl<T: Copy + PartialEq, const N: usize, const M: usize> PartialEq<[T; M]> for BoundedList<T, N> {
        fn eq(&self, other: &[T; M]) -> bool {
            self.rows[..self.len] == other[..]
        }
    }
    struct Services {
        calls: BoundedList<Request, 16>,
        entry_snapshots: BoundedList<WormStateEntryWords, 16>,
        voice: Option<WormMovementWords>,
        pair: [u32; 2],
        fail: Option<usize>,
    }
    impl Services {
        fn new() -> Self {
            Self {
                calls: BoundedList::new(Request::Pair),
                entry_snapshots: BoundedList::new(fixture(0).body.contact.landing.entry),
                voice: None,
                pair: [0, 0x12345678],
                fail: None,
            }
        }
        fn record(&mut self, request: Request) -> Result<(), &'static str> {
            let index = self.calls.len();
            self.calls.push(request);
            if self.fail == Some(index) {
                Err("service")
            } else {
                Ok(())
            }
        }
        fn observe(
            &mut self,
            actor: &WormStateEntryWords,
            request: Request,
        ) -> Result<(), &'static str> {
            self.entry_snapshots.push(*actor);
            self.record(request)
        }
    }
    impl WormStateEntryServices for Services {
        type Error = &'static str;
        fn get_sprite_pair(&mut self, a: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
            self.observe(a, Request::Pair)?;
            Ok(self.pair)
        }
        fn clear_sprite(&mut self, a: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.observe(a, Request::Clear)
        }
        fn push_sprite(&mut self, a: &WormStateEntryWords, w: u32) -> Result<(), Self::Error> {
            self.observe(a, Request::Push(w))
        }
        fn remove_registry(&mut self, a: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.observe(a, Request::Remove)
        }
        fn insert_registry(&mut self, a: &WormStateEntryWords) -> Result<(), Self::Error> {
            self.observe(a, Request::Insert)
        }
        fn free_word(&mut self, a: &WormStateEntryWords, w: u32) -> Result<(), Self::Error> {
            self.observe(a, Request::Free(w))
        }
        fn register_state(
            &mut self,
            a: &WormStateEntryWords,
            id: [u32; 2],
            m: u32,
        ) -> Result<(), Self::Error> {
            self.observe(a, Request::Register(id, m))
        }
        fn state_flag(
            &mut self,
            a: &WormStateEntryWords,
            id: [u32; 2],
            f: u32,
        ) -> Result<u32, Self::Error> {
            self.observe(a, Request::Flag(id, f))?;
            Ok(0x89abcdef)
        }
    }
    impl MovementEntryServices for Services {
        fn metadata(&mut self, r: u32) -> Result<ProviderPhaseEntry, Self::Error> {
            self.record(Request::Metadata(r))?;
            Ok(ROW)
        }
        fn jump_voice(
            &mut self,
            a: &WormMovementWords,
            c: u32,
            b: bool,
        ) -> Result<(), Self::Error> {
            self.voice = Some(*a);
            self.record(Request::Voice(c, b))
        }
    }

    #[test]
    fn teleport_recovery_and_failed_callbacks_keep_all_actor_words() {
        for mode in [0x7c, 0x7d, 0x7e] {
            let mut initial = fixture(0x6f);
            initial.body.word_84 = 0;
            initial.body.word_90 = 1;
            let mut normal = initial;
            let mut normal_services = Services::new();
            movement_entry(&mut normal, mode, 0x85, &mut normal_services).unwrap();
            assert_eq!((normal.body.word_84, normal.body.word_90), (1, 0));
            assert_eq!(
                normal.body.contact.landing.velocity_x,
                initial.body.contact.landing.velocity_x
            );
            assert_eq!(
                normal.body.contact.landing.entry.velocity_y,
                initial.body.contact.landing.entry.velocity_y
            );
            assert_eq!(
                normal.body.contact.landing.position,
                initial.body.contact.landing.position
            );
            assert_eq!(normal.body.contact.landing.entry.word_8c, mode);
            assert_eq!(normal.body.contact.landing.entry.word_78, 10);
            assert_eq!(
                normal.provider.current.resource_8,
                match mode {
                    0x7c => 0x1ad,
                    0x7d => 0x17,
                    0x7e => 0x12,
                    _ => unreachable!(),
                }
            );
            for fail in 0..normal_services.calls.len() {
                let mut words = initial;
                let mut services = Services::new();
                services.fail = Some(fail);
                assert_eq!(
                    movement_entry(&mut words, mode, 0x85, &mut services),
                    Err(MovementEntryError::Service("service"))
                );
                assert_eq!(
                    words, initial,
                    "callback failure {fail} retains the actor/provider"
                );
            }
        }
    }

    #[test]
    fn installed_attached_water_exit_releases_presence_and_parachute_wind_before_recovery() {
        for mode in [0x78, 0x79, 0x7a] {
            let mut words = fixture(mode);
            let before = words;
            let mut services = Services::new();
            movement_entry(&mut words, 0x7e, 0x85, &mut services).unwrap();
            let entry = words.body.contact.landing.entry;
            assert_eq!(
                (entry.word_104, entry.word_130, entry.word_154),
                (0, 0, 0x85)
            );
            assert_eq!((entry.word_8c, entry.word_78), (0x7e, 10));
            assert_eq!(words.provider.current.resource_8, 0x12);
            assert_eq!(
                words.body.word_a4,
                if mode == 0x7a { 0 } else { before.body.word_a4 }
            );
            assert_eq!(
                words.body.contact.landing.position,
                before.body.contact.landing.position
            );
            assert_eq!(
                words.body.contact.landing.velocity_x,
                before.body.contact.landing.velocity_x
            );
            assert_eq!(
                entry.velocity_y,
                before.body.contact.landing.entry.velocity_y
            );
            assert_eq!(services.calls[1], Request::Free(0xdeadbeef));
            assert_eq!(services.entry_snapshots[1].word_104, 1);
        }
    }

    #[test]
    fn skipped_water_can_reenter_airborne_recovery_from_the_actual_water_only_body() {
        let mut words = fixture(0x83);
        words.body.word_7c = 0x400000;
        let position = words.body.contact.landing.position;
        let velocity = (
            words.body.contact.landing.velocity_x,
            words.body.contact.landing.entry.velocity_y,
        );
        let mut services = Services::new();
        movement_entry(&mut words, 0x7e, 100, &mut services).unwrap();
        assert_eq!(words.body.contact.landing.entry.word_8c, 0x7e);
        assert_eq!(words.body.contact.landing.entry.word_78, 10);
        assert_eq!(words.body.word_7c, 0x400000);
        assert_eq!(words.provider.current.resource_8, 0x12);
        assert_eq!(words.provider.current.phase_c, 0);
        assert_eq!(words.body.contact.landing.position, position);
        assert_eq!(
            (
                words.body.contact.landing.velocity_x,
                words.body.contact.landing.entry.velocity_y
            ),
            velocity
        );
    }

    #[test]
    fn kind1_recovery_enters_slide_directly_and_repeated_slide_requeues_its_actual_provider() {
        for mode in [0x65, 0x66, 0x69, 0x6a, 0x6c, 0x7c, 0x7d, 0x7e] {
            let mut words = fixture(mode);
            let velocity = (
                words.body.contact.landing.velocity_x,
                words.body.contact.landing.entry.velocity_y,
            );
            let angle = words.body.contact.landing.angle_d4;
            let mut services = Services::new();
            movement_entry(&mut words, 0x7c, 100, &mut services).unwrap();
            assert_eq!(words.body.contact.landing.entry.word_8c, 0x7c);
            assert_eq!(words.body.contact.landing.entry.word_78, 10);
            assert_eq!(words.provider.current.resource_8, 0x1ad);
            assert_eq!(words.provider.current.phase_c, 0);
            assert_eq!(
                (
                    words.body.contact.landing.velocity_x,
                    words.body.contact.landing.entry.velocity_y
                ),
                velocity
            );
            assert_eq!(words.body.contact.landing.angle_d4, angle);
            assert_eq!(words.body.contact.landing.entry.word_210, 0);
            if mode == 0x6c {
                assert_ne!(words.body.word_7c & 0x200, 0);
            }
        }
    }

    #[test]
    fn fire_punch_recovery_restores_only_its_collision_flag_and_late_failure_retains_the_prior_mask()
     {
        let mut words = fixture(0x6c);
        words.body.word_7c = 0xe46200 & !0x200;
        let before = words;
        let mut services = Services::new();
        movement_entry(&mut words, 0x7d, 100, &mut services).unwrap();
        assert_eq!(words.body.word_7c, before.body.word_7c | 0x200);
        assert_eq!(words.body.contact.landing.entry.word_8c, 0x7d);
        let mut failed = before;
        let mut services = Services::new();
        services.fail = Some(services.calls.len() + 3);
        assert!(movement_entry(&mut failed, 0x7d, 100, &mut services).is_err());
        assert_eq!(failed, before);
    }

    #[test]
    fn common_order_stages_words_and_forces_actual_resource_phase_arguments() {
        let mut words = fixture(0x65);
        let original = words;
        let mut services = Services::new();
        assert_eq!(
            movement_entry(&mut words, 0x75, 0xfe, &mut services)
                .unwrap()
                .state_flag_return,
            0x89abcdef
        );
        assert_eq!(
            services.calls,
            [
                Request::Pair,
                Request::Free(0xdeadbeef),
                Request::Remove,
                Request::Insert,
                Request::Clear,
                Request::Push(0x18),
                Request::Metadata(0x18),
                Request::Register([0x80000001, u32::MAX], 0x75),
                Request::Flag([0x80000001, u32::MAX], 0)
            ]
        );
        assert_eq!(
            services.entry_snapshots[0],
            original.body.contact.landing.entry
        );
        assert_eq!(services.entry_snapshots[1].word_154, 0xfe);
        assert_eq!(services.entry_snapshots[1].word_104, 1);
        assert_eq!(services.entry_snapshots[2].word_78, 3);
        assert_eq!(services.entry_snapshots[3].word_78, 9);
        assert_eq!(services.entry_snapshots[4].word_a0, 0x10000);
        assert_eq!(services.entry_snapshots[4].word_210, 0);
        assert_eq!(
            words.provider.current,
            ProviderPhaseEntry {
                phase_c: 0,
                resource_8: 0x18,
                ..ROW
            }
        );
        assert_eq!(
            &words.provider.entries[1..],
            &original.provider.entries[1..]
        );
        assert_eq!(
            (words.provider.pending_tail_1c, words.provider.cursor_20),
            (1, 1)
        );
        assert_eq!(words.control.word_14c, original.control.word_14c);
        assert_eq!(
            words.body.contact.response_word_88,
            original.body.contact.response_word_88
        );
    }
    #[test]
    fn jump_entry_changes_response_category_and_preserves_voice_branch_order() {
        for (request, secondary, resource, cue, banked) in [
            (1, 0, 0x1b, 0x19, true),
            (1, 1, 0x1e, 0x19, true),
            (0, 0, 0x1b, 0x1a, true),
            (-1, 0, 0x1b, 0x1a, true),
            (0, 1, 0x1e, 0x1f, false),
        ] {
            let mut words = fixture(0x75);
            words.control.word_270 = request;
            words.control.word_274 = secondary;
            let mut services = Services::new();
            movement_entry(&mut words, 0x76, 1, &mut services).unwrap();
            assert_eq!(words.body.contact.response_word_88, 0);
            assert_eq!(words.body.contact.landing.entry.word_78, 11);
            let voice = services.voice.unwrap();
            assert_eq!(voice.body.contact.landing.entry.word_8c, 0x75);
            assert_eq!(voice.provider.current.resource_8, resource);
            assert_eq!(voice.provider.current.phase_c, 0);
            assert_eq!(services.calls[6], Request::Metadata(resource));
            assert_eq!(services.calls[7], Request::Voice(cue, banked));
            assert_eq!(
                services.calls[8],
                Request::Register([0x80000001, u32::MAX], 0x76)
            );
        }
    }
    #[test]
    fn landing_uses_prior_pair_signed_wrapping_abs_and_sets_moved_word() {
        for (pair, velocity, resource) in [
            (0x14a, 0, 0x14b),
            (0, 0x5ffff, 0x1f),
            (0, -0x5ffff, 0x1f),
            (0, 0x60000, 0x22),
            (0, -0x60000, 0x22),
            (0, i32::MIN, 0x1f),
        ] {
            let mut words = fixture(0x76);
            words.body.contact.landing.entry.velocity_y = velocity;
            let mut services = Services::new();
            services.pair = [pair, u32::MAX];
            movement_entry(&mut words, 0x77, 0, &mut services).unwrap();
            assert_eq!(words.body.contact.response_word_88, 1);
            assert_eq!(words.provider.current.resource_8, resource);
            assert_eq!(words.body.contact.landing.entry.word_18c, 1);
            assert!(services.voice.is_none());
            assert_eq!(words.body.contact.landing.entry.velocity_y, velocity);
        }
    }
    #[test]
    fn walking_default_clear_uses_full_13c_and_skips_unnecessary_free_and_category_work() {
        for gate in [0, 1, 0x80000000, u32::MAX] {
            let mut words = fixture(0x65);
            words.control.word_13c = gate;
            words.body.contact.landing.entry.word_104 = 0;
            words.body.contact.landing.entry.word_78 = 9;
            let mut services = Services::new();
            movement_entry(&mut words, 0x66, 0xaa, &mut services).unwrap();
            assert_eq!(
                words.control.word_14c,
                if gate == 0 { 0 } else { 0xabcdef01 }
            );
            assert_eq!(words.body.contact.landing.entry.word_130, 0xdeadbeef);
            assert_eq!(words.body.contact.landing.entry.word_154, 9);
            assert_eq!(
                services.calls,
                [
                    Request::Pair,
                    Request::Clear,
                    Request::Push(0x25),
                    Request::Metadata(0x25),
                    Request::Register([0x80000001, u32::MAX], 0x66),
                    Request::Flag([0x80000001, u32::MAX], 0)
                ]
            );
        }
    }
    #[test]
    fn unsupported_edges_tail_words_and_every_late_service_failure_retain_owned_words() {
        for (old, new) in [
            (0x65, 0x65),
            (0x66, 0x66),
            (0x77, 0x65),
            (0x7b, 0x76),
            (0x10075, 0x76),
        ] {
            let mut words = fixture(old);
            let original = words;
            let mut services = Services::new();
            assert_eq!(
                movement_entry(&mut words, new, 0, &mut services),
                Err(MovementEntryError::UnsupportedEdge {
                    old_mode: old,
                    new_mode: new
                })
            );
            assert_eq!(words, original);
            assert!(services.calls.is_empty());
        }
        let mut words = fixture(0x65);
        words.body.contact.landing.entry.word_22c = u32::MAX;
        let original = words;
        let mut services = Services::new();
        assert_eq!(
            movement_entry(&mut words, 0x75, 0, &mut services),
            Err(MovementEntryError::UnsupportedTailWord {
                offset: 0x22c,
                word: u32::MAX
            })
        );
        assert_eq!(words, original);
        assert!(services.calls.is_empty());
        for failure in 0..10 {
            let mut words = fixture(0x75);
            let original = words;
            let mut services = Services::new();
            services.fail = Some(failure);
            assert_eq!(
                movement_entry(&mut words, 0x76, 7, &mut services),
                Err(MovementEntryError::Service("service"))
            );
            assert_eq!(words, original);
            assert_eq!(services.calls.len(), failure + 1);
        }
    }
}
