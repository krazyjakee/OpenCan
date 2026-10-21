//! Ordinary common-input consumer from original41cd40.
//! Four supplied raw flags are normalized before the signed timers and selected
//! control branch. The enclosing owner supplies actual walking/entry services.

use crate::walk::WalkInput;
use crate::worm_movement::{
    WormMovementError, WormMovementServices, WormMovementWords, worm_movement_walk,
};
use core::fmt;

/// Extra common-control words; horizontal1cc remains owned by actor.control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonControlWords {
    pub word_1a8: i32,
    pub word_1ac: i32,
    pub word_1c4: u32,
    pub word_1c8: u32,
    pub word_1d0: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonControlError<E> {
    UnsupportedMode(u32),
    /// Selected vertical-only65/66 needs the exact424460 consumer.
    VerticalControlUnavailable {
        mode: u32,
    },
    Movement(WormMovementError<E>),
    Service(E),
}

impl<E: fmt::Display> fmt::Display for CommonControlError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedMode(mode) => write!(f, "unsupported common-control mode {mode:#x}"),
            Self::VerticalControlUnavailable { mode } => write!(
                f,
                "common-control vertical mode {mode:#x} requires original424460"
            ),
            Self::Movement(error) => error.fmt(f),
            Self::Service(error) => write!(f, "common-control entry service: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for CommonControlError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Movement(error) => Some(error),
            Self::Service(error) => Some(error),
            _ => None,
        }
    }
}

/// Consume only modes65/66/75/76/77/7b. Unsupported branches retain both owned
/// inputs. Callback failures also retain words/common, while earlier external
/// service requests require the enclosing owner's transaction to roll back.
/// This is one original common-input call, with no tick/provider advancement.
pub fn worm_common_control<S: WormMovementServices>(
    words: &mut WormMovementWords,
    common: &mut CommonControlWords,
    services: &mut S,
) -> Result<(), CommonControlError<S::Error>> {
    worm_common_control_inner(words, common, services, false).map(|_| ())
}

///Pause immediately after walking's actual pose/entry writes, before41cecf
///clears inputs. The enclosing normal actor calls422160 synchronously here.
pub(crate) fn worm_common_control_until_tool<S: WormMovementServices>(
    words: &mut WormMovementWords,
    common: &mut CommonControlWords,
    services: &mut S,
) -> Result<bool, CommonControlError<S::Error>> {
    worm_common_control_inner(words, common, services, true)
}

fn worm_common_control_inner<S: WormMovementServices>(
    words: &mut WormMovementWords,
    common: &mut CommonControlWords,
    services: &mut S,
    tool_boundary: bool,
) -> Result<bool, CommonControlError<S::Error>> {
    let mode = words.body.contact.landing.entry.word_8c;
    if !matches!(
        mode,
        0x65 | 0x66 | 0x74 | 0x75 | 0x76 | 0x77 | 0x7b | 0x7c..=0x7e
    ) {
        return Err(CommonControlError::UnsupportedMode(mode));
    }
    let mut next_words = *words;
    let mut next_common = *common;
    if next_words.control.word_1cc != 0 && next_common.word_1d0 != 0 {
        next_common.word_1d0 = 0;
        next_words.control.word_1cc = 0;
    }
    if next_common.word_1c4 != 0 && next_common.word_1c8 != 0 {
        next_common.word_1c8 = 0;
        next_common.word_1c4 = 0;
    }
    if next_common.word_1a8 > 0 {
        next_common.word_1a8 -= 1;
    }
    if next_common.word_1ac > 0 {
        next_common.word_1ac -= 1;
    }
    if next_common.word_1c4 == 0 && next_common.word_1a8 < 0 {
        next_common.word_1a8 = 0;
    }
    if next_common.word_1c8 == 0 && next_common.word_1ac < 0 {
        next_common.word_1ac = 0;
    }
    let horizontal = next_words.control.word_1cc != 0 || next_common.word_1d0 != 0;
    let vertical = next_common.word_1c4 != 0 || next_common.word_1c8 != 0;
    if horizontal {
        if matches!(mode, 0x65 | 0x66) {
            let input = WalkInput {
                left: next_words.control.word_1cc != 0,
                right: next_common.word_1d0 != 0,
                sprite_id: 0,
            };
            let outcome = if tool_boundary {
                crate::worm_movement::worm_movement_walk_until_tool(
                    &mut next_words,
                    input,
                    services,
                )
            } else {
                worm_movement_walk(&mut next_words, input, services)
            }
            .map_err(CommonControlError::Movement)?;
            if tool_boundary && outcome.falling_requested {
                *words = next_words;
                *common = next_common;
                return Ok(true);
            }
        }
    } else if vertical {
        if matches!(mode, 0x65 | 0x66) {
            // Reject the complete unavailable branch before requesting an entry.
            // Original66 first enters65, then calls424460; neither is committed
            // as a partial substitute for the missing vertical consumer here.
            return Err(CommonControlError::VerticalControlUnavailable { mode });
        }
    } else if mode == 0x66 {
        services
            .enter(&mut next_words, 0x65)
            .map_err(CommonControlError::Service)?;
    }
    // Original41cecf clears all four raw flags only after its branch returns.
    next_common.word_1c4 = 0;
    next_common.word_1c8 = 0;
    next_words.control.word_1cc = 0;
    next_common.word_1d0 = 0;
    *words = next_words;
    *common = next_common;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_step::{GroundPosition, GroundStep, ground_step};
    use crate::movement_entry::{MovementEntryServices, movement_entry};
    use crate::movement_idle::{MovementIdleServices, movement_idle_entry};
    use crate::provider_phase::ProviderPhaseEntry;
    use crate::test_support::movement_words as fixture;
    use crate::worm_movement::{MovementResourceRecord, MovementResources};
    use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

    fn common() -> CommonControlWords {
        CommonControlWords {
            word_1a8: 3,
            word_1ac: 4,
            word_1c4: 0,
            word_1c8: 0,
            word_1d0: 0,
        }
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Request {
        Ground(i32, i32),
        Accept(GroundPosition),
        Enter(u32),
        Pair,
        Clear,
        Push(u32),
        Remove,
        Insert,
        Free(u32),
        Metadata(u32),
        Register(u32),
        Flag(u32),
        TeamGate,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Failure {
        Ground,
        Flag,
    }
    struct Services {
        requests: [Option<Request>; 32],
        count: usize,
        pair: [u32; 2],
        fail: Option<Failure>,
        resources: MovementResources,
    }
    impl Services {
        fn new() -> Self {
            Self {
                requests: [None; 32],
                count: 0,
                pair: [0, 0],
                fail: None,
                resources: MovementResources::new(&[MovementResourceRecord {
                    resource: 0x25,
                    rate: 0x10000,
                    loop_word: 1,
                    divisor: 3,
                }])
                .unwrap(),
            }
        }
        fn record(&mut self, request: Request) -> Result<(), u8> {
            self.requests[self.count] = Some(request);
            self.count += 1;
            if matches!(
                (self.fail, request),
                (Some(Failure::Ground), Request::Ground(..))
                    | (Some(Failure::Flag), Request::Flag(_))
            ) {
                Err(9)
            } else {
                Ok(())
            }
        }
    }
    impl WormMovementServices for Services {
        type Error = u8;
        fn ground(
            &mut self,
            position: GroundPosition,
            delta: i32,
            limit: i32,
        ) -> Result<GroundStep, u8> {
            self.record(Request::Ground(delta, limit))?;
            // Production search against an explicit synthetic horizontal floor.
            ground_step(position, delta, limit, |_, y| y >= 34 << 16).map_err(|_| 8)
        }
        fn accept_position(&mut self, position: GroundPosition) -> Result<bool, u8> {
            self.record(Request::Accept(position))?;
            Ok(true)
        }
        fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), u8> {
            self.record(Request::Enter(mode))?;
            self.pair = [
                words.provider.current.resource_8,
                words.provider.current.phase_c,
            ];
            match (words.body.contact.landing.entry.word_8c, mode) {
                (0x65, 0x66) => movement_entry(words, mode, 7, self)
                    .map(|_| ())
                    .map_err(|_| 9),
                (0x66, 0x65) => movement_idle_entry(words, 7, self)
                    .map(|_| ())
                    .map_err(|_| 9),
                _ => Err(7),
            }
        }
        fn coefficients(&mut self, _: u32) -> Result<[i32; 2], u8> {
            panic!("common control must not request launch coefficients")
        }
        fn queue_resource(&mut self, _: &mut WormMovementWords, _: u32) -> Result<(), u8> {
            panic!("common control must not request descent resources")
        }
    }
    impl WormStateEntryServices for Services {
        type Error = u8;
        fn get_sprite_pair(&mut self, _: &WormStateEntryWords) -> Result<[u32; 2], u8> {
            self.record(Request::Pair)?;
            Ok(self.pair)
        }
        fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Clear)
        }
        fn push_sprite(&mut self, _: &WormStateEntryWords, resource: u32) -> Result<(), u8> {
            self.record(Request::Push(resource))
        }
        fn remove_registry(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Remove)
        }
        fn insert_registry(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
            self.record(Request::Insert)
        }
        fn free_word(&mut self, _: &WormStateEntryWords, word: u32) -> Result<(), u8> {
            self.record(Request::Free(word))
        }
        fn register_state(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            mode: u32,
        ) -> Result<(), u8> {
            self.record(Request::Register(mode))
        }
        fn state_flag(
            &mut self,
            _: &WormStateEntryWords,
            _: [u32; 2],
            flag: u32,
        ) -> Result<u32, u8> {
            self.record(Request::Flag(flag))?;
            Ok(0x80000001)
        }
    }
    impl MovementEntryServices for Services {
        fn metadata(&mut self, resource: u32) -> Result<ProviderPhaseEntry, u8> {
            self.record(Request::Metadata(resource))?;
            self.resources.lookup(resource).map_err(|_| 8)
        }
        fn jump_voice(&mut self, _: &WormMovementWords, _: u32, _: bool) -> Result<(), u8> {
            panic!("common control must not request jump voice")
        }
    }
    impl MovementIdleServices for Services {
        fn idle_team_gate(&mut self, _: &WormMovementWords) -> Result<u32, u8> {
            self.record(Request::TeamGate)?;
            Ok(0)
        }
    }

    #[test]
    fn opposite_full_word_flags_cancel_before_signed_timer_work() {
        let mut actor = fixture(0x75);
        let before = actor;
        actor.control.word_1cc = u32::MAX;
        let mut input = CommonControlWords {
            word_1a8: i32::MIN,
            word_1ac: -7,
            word_1c4: 0x10000,
            word_1c8: 1,
            word_1d0: 0x80000000,
        };
        let mut services = Services::new();
        worm_common_control(&mut actor, &mut input, &mut services).unwrap();
        assert_eq!(input.word_1a8, 0);
        assert_eq!(input.word_1ac, 0);
        assert_eq!(
            [
                input.word_1c4,
                input.word_1c8,
                actor.control.word_1cc,
                input.word_1d0
            ],
            [0; 4]
        );
        assert_eq!(actor.body, before.body);
        assert_eq!(actor.provider, before.provider);
        assert_eq!(services.count, 0);
    }

    #[test]
    fn signed_timer_boundaries_use_corresponding_normalized_vertical_flags() {
        for vertical in [0, 1, u32::MAX] {
            for (timer, expected) in [
                (i32::MAX, i32::MAX - 1),
                (1, 0),
                (0, 0),
                (-1, if vertical == 0 { 0 } else { -1 }),
                (i32::MIN, if vertical == 0 { 0 } else { i32::MIN }),
            ] {
                for upper in [true, false] {
                    let mut actor = fixture(0x76);
                    let mut input = CommonControlWords {
                        word_1a8: 0,
                        word_1ac: 0,
                        word_1c4: 0,
                        word_1c8: 0,
                        word_1d0: 0,
                    };
                    if upper {
                        input.word_1a8 = timer;
                        input.word_1c4 = vertical;
                    } else {
                        input.word_1ac = timer;
                        input.word_1c8 = vertical;
                    }
                    let mut services = Services::new();
                    worm_common_control(&mut actor, &mut input, &mut services).unwrap();
                    assert_eq!(
                        if upper {
                            input.word_1a8
                        } else {
                            input.word_1ac
                        },
                        expected
                    );
                    assert_eq!(services.count, 0);
                    assert_eq!(
                        [
                            input.word_1c4,
                            input.word_1c8,
                            actor.control.word_1cc,
                            input.word_1d0
                        ],
                        [0; 4]
                    );
                }
            }
        }
    }

    #[test]
    fn no_flags_and_opposing_horizontal_flags_execute_the_actual_idle_entry() {
        for opposing in [false, true] {
            let mut actor = fixture(0x66);
            actor.control.word_1cc = if opposing { 0x10000 } else { 0 };
            let provider = actor.provider;
            let mut input = common();
            input.word_1d0 = if opposing { u32::MAX } else { 0 };
            let mut services = Services::new();
            worm_common_control(&mut actor, &mut input, &mut services).unwrap();
            assert_eq!(services.requests[0], Some(Request::Enter(0x65)));
            assert!(services.requests[..services.count].contains(&Some(Request::TeamGate)));
            assert_eq!(actor.body.contact.landing.entry.word_8c, 0x65);
            assert_eq!(actor.body.contact.landing.entry.word_18c, 1);
            assert_eq!(actor.control.word_214, 0);
            assert_eq!(actor.control.word_218, 0);
            assert_eq!(actor.provider, provider);
            assert_eq!((input.word_1a8, input.word_1ac), (2, 3));
        }
    }

    #[test]
    fn normalized_horizontal_input_composes_real_ground_walk_and_entry66() {
        for left in [true, false] {
            let mut actor = fixture(0x65);
            actor.control.word_1cc = if left { u32::MAX } else { 0 };
            let mut input = common();
            input.word_1d0 = if left { 0 } else { 0x10000 };
            input.word_1c4 = 1;
            input.word_1a8 = i32::MIN;
            let mut services = Services::new();
            worm_common_control(&mut actor, &mut input, &mut services).unwrap();
            assert!(
                services.requests[..services.count]
                    .iter()
                    .any(|r| matches!(r, Some(Request::Ground(_, 8))))
            );
            assert!(services.requests[..services.count].contains(&Some(Request::Enter(0x66))));
            assert!(
                services.requests[..services.count]
                    .iter()
                    .any(|r| matches!(r, Some(Request::Accept(_))))
            );
            assert_eq!(actor.body.contact.landing.entry.word_8c, 0x66);
            assert_eq!(actor.provider.current.resource_8, 0x25);
            assert_eq!(
                actor.body.contact.word_1a0 as i32,
                if left { -1 } else { 1 }
            );
            assert_eq!(input.word_1a8, i32::MIN);
            assert_eq!(
                [
                    input.word_1c4,
                    input.word_1c8,
                    actor.control.word_1cc,
                    input.word_1d0
                ],
                [0; 4]
            );
        }
    }

    #[test]
    fn nonwalking_supported_modes_do_not_request_ground_or_entry_services() {
        for mode in [0x75, 0x76, 0x77, 0x7b] {
            let mut actor = fixture(mode);
            actor.control.word_1cc = 1;
            let before = actor;
            let mut input = common();
            input.word_1c8 = u32::MAX;
            let mut services = Services::new();
            worm_common_control(&mut actor, &mut input, &mut services).unwrap();
            assert_eq!(services.count, 0);
            assert_eq!(actor.body, before.body);
            assert_eq!(actor.provider, before.provider);
            assert_eq!(actor.body.contact.landing.entry.word_8c, mode);
            assert_eq!(
                [
                    input.word_1c4,
                    input.word_1c8,
                    actor.control.word_1cc,
                    input.word_1d0
                ],
                [0; 4]
            );
        }
    }

    #[test]
    fn unavailable_vertical_and_special_modes_retain_both_inputs_without_callbacks() {
        for mode in [0x65, 0x66] {
            for upper in [true, false] {
                let mut actor = fixture(mode);
                let mut input = common();
                if upper {
                    input.word_1c4 = u32::MAX;
                } else {
                    input.word_1c8 = 0x10000;
                }
                let before = (actor, input);
                let mut services = Services::new();
                assert_eq!(
                    worm_common_control(&mut actor, &mut input, &mut services),
                    Err(CommonControlError::VerticalControlUnavailable { mode })
                );
                assert_eq!((actor, input), before);
                assert_eq!(services.count, 0);
            }
        }
        for mode in [0, 0x67, 0x78, 0x79, 0x7a, 0x7f, 0x80, 0x10065, u32::MAX] {
            let mut actor = fixture(mode);
            actor.control.word_1cc = 1;
            let mut input = common();
            input.word_1d0 = u32::MAX;
            let before = (actor, input);
            let mut services = Services::new();
            assert_eq!(
                worm_common_control(&mut actor, &mut input, &mut services),
                Err(CommonControlError::UnsupportedMode(mode))
            );
            assert_eq!((actor, input), before);
            assert_eq!(services.count, 0);
        }
    }

    #[test]
    fn ground_and_late_entry_errors_retain_actor_provider_timers_and_raw_flags() {
        for failure in [Failure::Ground, Failure::Flag] {
            let mut actor = fixture(if failure == Failure::Ground {
                0x65
            } else {
                0x66
            });
            actor.control.word_1cc = if failure == Failure::Ground {
                u32::MAX
            } else {
                0
            };
            let mut input = common();
            let before = (actor, input);
            let mut services = Services::new();
            services.fail = Some(failure);
            let result = worm_common_control(&mut actor, &mut input, &mut services);
            if failure == Failure::Ground {
                assert_eq!(
                    result,
                    Err(CommonControlError::Movement(WormMovementError::Service(9)))
                );
            } else {
                assert_eq!(result, Err(CommonControlError::Service(9)));
            }
            assert_eq!((actor, input), before);
            assert!(services.count > 0);
        }
    }
}
