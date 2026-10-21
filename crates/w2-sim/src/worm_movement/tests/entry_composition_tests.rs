//! Synthetic composition tests; metadata and coefficients are not native
//! timing defaults.

use super::context;
use crate::ground_step::{GroundPosition, GroundStep};
use crate::motion_step::MotionVelocity;
use crate::movement_entry::{MovementEntryError, MovementEntryServices, movement_entry};
use crate::provider_phase::ProviderPhaseEntry;
use crate::worm_movement::{
    MOVEMENT_WORD_BYTES, WormMovementError, WormMovementServices, WormMovementWords,
    worm_movement_control, worm_movement_event,
};
use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

const ONE: i32 = 0x10000;
const CANONICAL_BYTES: usize = 552;
// Per fixture: event entry has7 requests; the eventual control launch has11.
// The preceding50 controls and an optional repeat406 have no service requests.
const MAX_CALLS: usize = 18;
fn fixture(mode: u32) -> WormMovementWords {
    let mut words = super::fixture();
    let landing = &mut words.body.contact.landing;
    landing.entry.word_8c = mode;
    landing.entry.word_130 = 0xdeadbeef;
    landing.entry.word_18c = 17;
    landing.entry.word_210 = 0xcafebabe;
    landing.word_224 = 55;
    landing.word_228 = 66;
    words.body.contact.contact_velocity = MotionVelocity { x: -3, y: 4 };
    words.body.word_fc = 5;
    words.body.word_100 = 6;
    let control = &mut words.control;
    control.word_13c = 0x80000000;
    control.word_14c = 0xabcdef01;
    control.word_1dc = -1;
    control.word_1e0 = 0x12345678;
    control.word_1e4 = -7;
    words.provider.current = ProviderPhaseEntry::from_loaded_sprite(0x25, 99, ONE as u32, 1, 1);
    // An unloaded physical row must survive each successful clear/enqueue and
    // every failed composition, including its intentionally unusable divisor.
    words.provider.entries[15] = ProviderPhaseEntry {
        phase_c: 0x89abcdef,
        resource_8: 0,
        rate_10: i32::MIN,
        loop_14: u32::MAX,
        divisor_18: 0,
    };
    words
}
fn canonical(words: &WormMovementWords) -> [u8; CANONICAL_BYTES] {
    assert_eq!(MOVEMENT_WORD_BYTES, CANONICAL_BYTES);
    let mut bytes = [0; CANONICAL_BYTES];
    assert_eq!(words.encode_canonical(&mut bytes).unwrap(), CANONICAL_BYTES);
    bytes
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Enter(u32),
    Pair,
    Free(u32),
    Remove,
    Insert,
    Clear,
    Push(u32),
    Metadata(u32),
    Coefficients(u32),
    Voice(u32, bool),
    Register([u32; 2], u32),
    Flag([u32; 2], u32),
}
#[derive(Clone, Copy)]
struct Call {
    kind: Kind,
    entry: Option<WormStateEntryWords>,
    owner: Option<WormMovementWords>,
}
#[derive(Clone, Copy)]
enum Failure {
    Metadata(u32),
    Voice,
}
struct Services {
    calls: [Call; MAX_CALLS],
    len: usize,
    failure: Option<Failure>,
}
impl Services {
    fn new() -> Self {
        Self {
            calls: [Call {
                kind: Kind::Pair,
                entry: None,
                owner: None,
            }; MAX_CALLS],
            len: 0,
            failure: None,
        }
    }
    fn record(
        &mut self,
        kind: Kind,
        entry: Option<WormStateEntryWords>,
        owner: Option<WormMovementWords>,
    ) {
        assert!(
            self.len < MAX_CALLS,
            "composition observation capacity exceeded"
        );
        self.calls[self.len] = Call { kind, entry, owner };
        self.len += 1;
    }
    fn observe(&mut self, kind: Kind, entry: &WormStateEntryWords) {
        self.record(kind, Some(*entry), None);
    }
    fn kinds<const N: usize>(&self) -> [Kind; N] {
        assert_eq!(self.len, N);
        core::array::from_fn(|index| self.calls[index].kind)
    }
}
impl WormStateEntryServices for Services {
    type Error = &'static str;
    fn get_sprite_pair(&mut self, a: &WormStateEntryWords) -> Result<[u32; 2], &'static str> {
        self.observe(Kind::Pair, a);
        Ok([0x25, 0x12345678])
    }
    fn clear_sprite(&mut self, a: &WormStateEntryWords) -> Result<(), &'static str> {
        self.observe(Kind::Clear, a);
        Ok(())
    }
    fn push_sprite(&mut self, a: &WormStateEntryWords, resource: u32) -> Result<(), &'static str> {
        self.observe(Kind::Push(resource), a);
        Ok(())
    }
    fn remove_registry(&mut self, a: &WormStateEntryWords) -> Result<(), &'static str> {
        self.observe(Kind::Remove, a);
        Ok(())
    }
    fn insert_registry(&mut self, a: &WormStateEntryWords) -> Result<(), &'static str> {
        self.observe(Kind::Insert, a);
        Ok(())
    }
    fn free_word(&mut self, a: &WormStateEntryWords, word: u32) -> Result<(), &'static str> {
        self.observe(Kind::Free(word), a);
        Ok(())
    }
    fn register_state(
        &mut self,
        a: &WormStateEntryWords,
        identity: [u32; 2],
        mode: u32,
    ) -> Result<(), &'static str> {
        self.observe(Kind::Register(identity, mode), a);
        Ok(())
    }
    fn state_flag(
        &mut self,
        a: &WormStateEntryWords,
        identity: [u32; 2],
        flag: u32,
    ) -> Result<u32, &'static str> {
        self.observe(Kind::Flag(identity, flag), a);
        Ok(0x89abcdef)
    }
}
impl MovementEntryServices for Services {
    fn metadata(&mut self, resource: u32) -> Result<ProviderPhaseEntry, &'static str> {
        self.record(Kind::Metadata(resource), None, None);
        if matches!(self.failure, Some(Failure::Metadata(failed)) if failed == resource) {
            return Err("metadata");
        }
        // Explicit successful synthetic loaded-object outputs, with flags/count
        // exercising the actual metadata constructor instead of timing defaults.
        match resource {
            0x18 => Ok(ProviderPhaseEntry::from_loaded_sprite(
                resource, 0xdeadbeef, ONE as u32, 0, 1,
            )),
            0x1b | 0x1e => Ok(ProviderPhaseEntry::from_loaded_sprite(
                resource, 0xabcdef01, 0x20000, 3, 4,
            )),
            _ => Err("unsupported supplied metadata"),
        }
    }
    fn jump_voice(
        &mut self,
        actor: &WormMovementWords,
        cue: u32,
        banked: bool,
    ) -> Result<(), &'static str> {
        self.record(Kind::Voice(cue, banked), None, Some(*actor));
        if matches!(self.failure, Some(Failure::Voice)) {
            Err("voice")
        } else {
            Ok(())
        }
    }
}
type EntryError = MovementEntryError<&'static str>;
impl WormMovementServices for Services {
    type Error = EntryError;
    fn ground(
        &mut self,
        _position: GroundPosition,
        _delta: i32,
        _limit: i32,
    ) -> Result<GroundStep, EntryError> {
        Err(MovementEntryError::Service("unused ground path"))
    }
    fn accept_position(&mut self, _position: GroundPosition) -> Result<bool, EntryError> {
        Err(MovementEntryError::Service("unused position path"))
    }
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), EntryError> {
        self.record(Kind::Enter(mode), None, Some(*words));
        movement_entry(words, mode, 0xfe, self).map(|_| ())
    }
    fn coefficients(&mut self, angle: u32) -> Result<[i32; 2], EntryError> {
        self.record(Kind::Coefficients(angle), None, None);
        match angle {
            0x2aaa | 0x4000 | 0x3d70 => Ok([0x8000, 0x4000]),
            _ => Err(MovementEntryError::Service(
                "unsupported supplied coefficients",
            )),
        }
    }
    fn queue_resource(
        &mut self,
        _words: &mut WormMovementWords,
        _resource: u32,
    ) -> Result<(), EntryError> {
        Err(MovementEntryError::Service("unused descent queue path"))
    }
}

#[test]
fn real_entry_composes_distinct_requests_provider_launch_and_ordered_voice() {
    for mode in [0x65, 0x66] {
        for (tag, secondary, angle, resource, cue, banked, dx, dy) in [
            (0x405, false, 0x2aaa, 0x1b, 0x19, true, 0x24000, -0x12000),
            (0x406, false, 0x4000, 0x1b, 0x1a, true, -0x24000, -0x12000),
            (0x406, true, 0x3d70, 0x1e, 0x1f, false, -0x36000, -0x1b000),
        ] {
            let mut words = fixture(mode);
            let original = words;
            let mut services = Services::new();
            worm_movement_event(&mut words, context(), tag, &mut services).unwrap();
            assert_eq!(
                services.kinds::<7>(),
                [
                    Kind::Enter(0x75),
                    Kind::Pair,
                    Kind::Clear,
                    Kind::Push(0x18),
                    Kind::Metadata(0x18),
                    Kind::Register([2, 3], 0x75),
                    Kind::Flag([2, 3], 0)
                ]
            );
            let entering = services.calls[0].owner.unwrap();
            assert_eq!(
                (entering.control.word_270, entering.control.word_274),
                if tag == 0x405 { (1, 0) } else { (7, 9) }
            );
            assert_eq!(
                services.calls[1].entry.unwrap(),
                entering.body.contact.landing.entry
            );
            assert_eq!(services.calls[3].entry.unwrap().word_8c, mode);
            assert_eq!(services.calls[5].entry.unwrap().word_8c, 0x75);
            assert_eq!(
                words.provider.current,
                ProviderPhaseEntry::from_loaded_sprite(0x18, 0, ONE as u32, 0, 1)
            );
            assert_eq!(words.control.word_14c, original.control.word_14c);
            assert_eq!(
                (words.control.word_270, words.control.word_274),
                if tag == 0x405 { (1, 0) } else { (0, 0) }
            );
            if secondary {
                worm_movement_event(&mut words, context(), 0x406, &mut services).unwrap();
            }
            let windup = words;
            // Independent arithmetic:50 *1310 =65500 <65536;51 *1310
            // =66810 >=65536. No guessed native cadence or resource timing.
            for step in 1..=50 {
                worm_movement_control(&mut words, context(), &mut services).unwrap();
                assert_eq!(words.provider.current.phase_c, step * 1310);
                assert_eq!(words.body, windup.body);
                assert_eq!(services.len, 7);
            }
            worm_movement_control(&mut words, context(), &mut services).unwrap();
            assert_eq!(
                services.kinds::<18>(),
                [
                    Kind::Enter(0x75),
                    Kind::Pair,
                    Kind::Clear,
                    Kind::Push(0x18),
                    Kind::Metadata(0x18),
                    Kind::Register([2, 3], 0x75),
                    Kind::Flag([2, 3], 0),
                    Kind::Coefficients(angle),
                    Kind::Enter(0x76),
                    Kind::Pair,
                    Kind::Remove,
                    Kind::Insert,
                    Kind::Clear,
                    Kind::Push(resource),
                    Kind::Metadata(resource),
                    Kind::Voice(cue, banked),
                    Kind::Register([2, 3], 0x76),
                    Kind::Flag([2, 3], 0)
                ]
            );
            let launch = services.calls[8].owner.unwrap();
            assert_eq!(launch.provider.current.phase_c, 66810);
            assert_eq!(launch.body.contact.landing.entry.word_8c, 0x75);
            assert_eq!(
                launch.body.contact.landing.velocity_x,
                original.body.contact.landing.velocity_x + dx
            );
            assert_eq!(
                launch.body.contact.landing.entry.velocity_y,
                original.body.contact.landing.entry.velocity_y + dy
            );
            assert_eq!(services.calls[10].entry.unwrap().word_78, 9);
            assert_eq!(services.calls[11].entry.unwrap().word_78, 11);
            assert_eq!(services.calls[13].entry.unwrap().word_8c, 0x75);
            let voice = services.calls[15].owner.unwrap();
            assert_eq!(voice.body.contact.landing.entry.word_8c, 0x75);
            assert_eq!(voice.body.contact.landing.entry.word_78, 11);
            assert_eq!(voice.body.contact.response_word_88, 0);
            assert_eq!(
                voice.provider.current,
                ProviderPhaseEntry::from_loaded_sprite(resource, 0, 0x20000, 3, 4)
            );
            assert_eq!(
                (
                    voice.provider.current.loop_14,
                    voice.provider.current.divisor_18
                ),
                (1, 7)
            );
            assert_eq!(services.calls[16].entry.unwrap().word_8c, 0x76);
            assert_eq!(services.calls[17].entry.unwrap().word_8c, 0x76);
            let mut expected = voice;
            expected.body.contact.landing.entry.word_8c = 0x76;
            assert_eq!(words, expected);
            assert_eq!(canonical(&words), canonical(&expected));
            assert_eq!(
                &words.provider.entries[1..],
                &original.provider.entries[1..]
            );
        }
    }
}

#[test]
fn real_entry_late_metadata_and_voice_failures_retain_owner_but_keep_observation_prefix() {
    for tag in [0x405, 0x406] {
        let mut words = fixture(0x65);
        let original = words;
        let bytes = canonical(&words);
        let mut services = Services::new();
        services.failure = Some(Failure::Metadata(0x18));
        assert_eq!(
            worm_movement_event(&mut words, context(), tag, &mut services),
            Err(WormMovementError::Service(MovementEntryError::Service(
                "metadata"
            )))
        );
        assert_eq!(words, original);
        assert_eq!(canonical(&words), bytes);
        assert_eq!(
            services.kinds::<5>(),
            [
                Kind::Enter(0x75),
                Kind::Pair,
                Kind::Clear,
                Kind::Push(0x18),
                Kind::Metadata(0x18)
            ]
        );
        assert_eq!(services.calls[3].entry.unwrap().word_210, 0);
        assert_eq!(services.calls[3].entry.unwrap().word_8c, 0x65);
        assert_eq!(
            services.calls[0].owner.unwrap().control.word_270,
            if tag == 0x405 { 1 } else { 7 }
        );
    }
    for failure in [Failure::Metadata(0x1b), Failure::Voice] {
        let mut words = fixture(0x66);
        let mut services = Services::new();
        worm_movement_event(&mut words, context(), 0x405, &mut services).unwrap();
        for _ in 0..50 {
            worm_movement_control(&mut words, context(), &mut services).unwrap();
        }
        let original = words;
        let bytes = canonical(&words);
        services.failure = Some(failure);
        let message = if matches!(failure, Failure::Voice) {
            "voice"
        } else {
            "metadata"
        };
        assert_eq!(
            worm_movement_control(&mut words, context(), &mut services),
            Err(WormMovementError::Service(MovementEntryError::Service(
                message
            )))
        );
        // Both outer control and inner entry are transactional for all explicit
        // actor/provider words. Recorded callbacks deliberately remain visible.
        assert_eq!(words, original);
        assert_eq!(canonical(&words), bytes);
        let prefix = [
            Kind::Enter(0x75),
            Kind::Pair,
            Kind::Clear,
            Kind::Push(0x18),
            Kind::Metadata(0x18),
            Kind::Register([2, 3], 0x75),
            Kind::Flag([2, 3], 0),
            Kind::Coefficients(0x2aaa),
            Kind::Enter(0x76),
            Kind::Pair,
            Kind::Remove,
            Kind::Insert,
            Kind::Clear,
            Kind::Push(0x1b),
            Kind::Metadata(0x1b),
        ];
        for (index, expected) in prefix.iter().enumerate() {
            assert_eq!(services.calls[index].kind, *expected);
        }
        assert_eq!(
            services.len,
            if matches!(failure, Failure::Voice) {
                16
            } else {
                15
            }
        );
        let attempted = services.calls[8].owner.unwrap();
        assert_eq!(attempted.provider.current.phase_c, 66810);
        assert_eq!(
            attempted.body.contact.landing.velocity_x,
            original.body.contact.landing.velocity_x + 0x24000
        );
        assert_eq!(
            attempted.body.contact.landing.entry.velocity_y,
            original.body.contact.landing.entry.velocity_y - 0x12000
        );
        assert_eq!(services.calls[10].entry.unwrap().word_78, 9);
        assert_eq!(services.calls[11].entry.unwrap().word_78, 11);
        assert_eq!(services.calls[13].entry.unwrap().word_8c, 0x75);
        if matches!(failure, Failure::Voice) {
            assert_eq!(services.calls[15].kind, Kind::Voice(0x19, true));
            let voice = services.calls[15].owner.unwrap();
            assert_eq!(voice.body.contact.landing.entry.word_8c, 0x75);
            assert_eq!(voice.body.contact.response_word_88, 0);
            assert_eq!(
                voice.provider.current,
                ProviderPhaseEntry::from_loaded_sprite(0x1b, 0, 0x20000, 3, 4)
            );
            assert_eq!(
                &voice.provider.entries[1..],
                &original.provider.entries[1..]
            );
        }
    }
}
