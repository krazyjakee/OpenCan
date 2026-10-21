//! Shared9d3a admission from the cached complete41c840 control helper.
//! All event logs remain fixed-capacity and the simulation remains no_std.
use super::*;

struct Guarded {
    gate: u8,
    inner: Services,
}
impl Guarded {
    fn new(gate: u8) -> Self {
        Self {
            gate,
            inner: Services::new(),
        }
    }
}
impl WormMovementServices for Guarded {
    type Error = &'static str;
    fn input_gate_9d3a(&self) -> u8 {
        self.gate
    }
    fn ground(
        &mut self,
        point: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.inner.ground(point, delta, limit)
    }
    fn accept_position(&mut self, point: GroundPosition) -> Result<bool, Self::Error> {
        self.inner.accept_position(point)
    }
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error> {
        self.inner.enter(words, mode)
    }
    fn coefficients(&mut self, angle: u32) -> Result<[i32; 2], Self::Error> {
        self.inner.coefficients(angle)
    }
    fn queue_resource(
        &mut self,
        words: &mut WormMovementWords,
        resource: u32,
    ) -> Result<(), Self::Error> {
        self.inner.queue_resource(words, resource)
    }
}

#[test]
fn nonzero_artillery_gate_retains_exact_facing_reset_prefix_without_ground_entry_position_or_fall()
{
    for gate in [1, 128, 255] {
        for mode in [0x65, 0x66] {
            for old_direction in [-1_i32, 1] {
                for requested in [-1_i32, 1] {
                    let mut words = fixture();
                    words.body.contact.landing.entry.word_8c = mode;
                    words.body.contact.word_1a0 = old_direction as u32;
                    words.control.word_1e0 = 0x8123;
                    words.control.word_1dc = -7;
                    words.control.word_1e4 = i32::MIN;
                    //A blocked walk must not enter the tools/falling boundary,
                    //even if this existing scalar would require a continuation.
                    words.control.word_13c = 0x80000000;
                    let before = words;
                    let mut expected = before;
                    if mode != 0x66 || old_direction != requested {
                        expected.control.word_1e4 = before.body.contact.landing.position.x;
                        expected.control.word_1dc = 0;
                        expected.control.word_1e0 = 0;
                    }
                    expected.body.contact.word_1a0 = requested as u32;
                    let mut services = Guarded::new(gate);
                    services.inner.fail_entry = true;
                    services.inner.ground_status = GroundStepStatus::Unsupported;
                    let outcome = worm_movement_walk(
                        &mut words,
                        WalkInput {
                            left: requested == -1,
                            right: requested == 1,
                            sprite_id: 0x25,
                        },
                        &mut services,
                    )
                    .unwrap();
                    assert_eq!(
                        outcome,
                        WalkOutcome {
                            ground_status: None,
                            queries: 0,
                            commit_accepted: None,
                            moved_flag_written: false,
                            falling_requested: false,
                            phase_advanced: false,
                        }
                    );
                    assert_eq!(canonical(&words), canonical(&expected));
                    assert!(services.inner.calls.is_empty());
                }
            }
        }
    }
}

#[test]
fn clear_artillery_gate_still_calls_actual_walking_services_and_nonzero_does_not_block_facing_events()
 {
    let mut words = fixture();
    let mut services = Guarded::new(0);
    let outcome = worm_movement_walk(
        &mut words,
        WalkInput {
            left: false,
            right: true,
            sprite_id: 0x25,
        },
        &mut services,
    )
    .unwrap();
    assert_eq!(outcome.queries, 1);
    assert_eq!(outcome.commit_accepted, Some(true));
    assert!(outcome.moved_flag_written);
    assert_ne!(
        words.body.contact.landing.position,
        fixture().body.contact.landing.position
    );
    for gate in [1, 255] {
        for (tag, direction) in [(0x403, -1_i32), (0x404, 1)] {
            let mut words = fixture();
            let mut expected = words;
            expected.body.contact.word_1a0 = direction as u32;
            let mut services = Guarded::new(gate);
            worm_movement_event(
                &mut words,
                WormControlContext {
                    input_gate_9d3a: gate,
                    boost_1148: 0,
                },
                tag,
                &mut services,
            )
            .unwrap();
            assert_eq!(canonical(&words), canonical(&expected));
            assert!(services.inner.calls.is_empty());
        }
    }
}
