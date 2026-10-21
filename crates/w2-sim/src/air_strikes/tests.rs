use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Cue([u32; 5]),
    Focus(i32, i32),
    Activity,
    Child([u32; 11]),
}
struct Host {
    events: Trace<Event, 32>,
    fail_child: bool,
}
impl Host {
    fn new() -> Self {
        Self {
            events: Trace::new(),
            fail_child: false,
        }
    }
}
impl CarrierHost for Host {
    type Error = ();
    fn emit_payload(
        &mut self,
        parent: [u32; 11],
        position: GroundPosition,
        percent: i32,
    ) -> Result<(), ()> {
        self.events
            .push(Event::Child(payload_packet(parent, position, percent)));
        if self.fail_child { Err(()) } else { Ok(()) }
    }
    fn cue(
        &mut self,
        effect: u32,
        kind: u32,
        scale: u32,
        frequency: u32,
        tail: u32,
    ) -> Result<(), ()> {
        self.events
            .push(Event::Cue([effect, kind, scale, frequency, tail]));
        Ok(())
    }
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), ()> {
        assert_eq!(kind, 7);
        self.events.push(Event::Focus(position.x, position.y));
        Ok(())
    }
    fn activity(&mut self) -> Result<(), ()> {
        self.events.push(Event::Activity);
        Ok(())
    }
}
fn profile() -> CarrierProfile {
    CarrierProfile {
        sprite: 500,
        count: 3,
        spacing: 32,
        horizontal_percent: 100,
        constructor_cue: 20,
        fixed_radius: false,
    }
}
fn packet(direction: i32, y: i32) -> [u32; 11] {
    [
        0x8000_0001,
        7,
        99,
        88,
        direction as u32,
        77,
        960 << 16,
        y as u32,
        42,
        60,
        3000,
    ]
}

#[test]
fn all_eight_ids_use_full_dispatch_words_and_do_not_narrow_aliases() {
    let expected = [
        (21, [3, 0, 500]),
        (22, [3, 0, 499]),
        (23, [3, 70, 501]),
        (24, [3, 200, 502]),
        (36, [3, 260, 0]),
        (39, [3, 0, 508]),
        (40, [3, 0, 510]),
        (44, [3, 0, 0]),
    ];
    for (id, (raw, words)) in StrikeId::ALL.into_iter().zip(expected) {
        assert_eq!(id.physical(), raw);
        assert_eq!(id.dispatch(), words);
        assert_eq!(StrikeId::from_physical(raw), Some(id));
    }
    for raw in [
        0,
        20,
        25,
        35,
        37,
        38,
        41,
        43,
        45,
        0x10015,
        0x80000024,
        u32::MAX,
    ] {
        assert_eq!(StrikeId::from_physical(raw), None);
    }
}

#[test]
fn raw_environment_and_full_flag_gate_eligibility_without_stock_or_pool_inference() {
    for raw in [0, 1, 2, 0x10000, u32::MAX] {
        for flag in [0, 1, 0x10000, 0x80000000, u32::MAX] {
            assert_eq!(environment_allows(raw, flag), raw == 0 || flag != 0);
        }
    }
}

#[test]
fn constructor_retains_direction_target_and_piecewise_radius_at_exact_height_edges() {
    for (height, radius) in [
        (231, 28_770_304),
        (232, 19_886_680),
        (463, 30_327_187),
        (464, 24_466_176),
    ] {
        let s = CarrierState::new(profile(), packet(0x10000, height << 16));
        assert_eq!(s.position, GroundPosition::new(-64 << 16, -208 << 16));
        assert_eq!(s.radius, radius);
        assert_eq!(s.remaining, 3);
        assert!(!s.entered);
        assert_eq!(s.phase, 0);
    }
    let negative = CarrierState::new(profile(), packet(-0x10000, 0));
    assert_eq!(negative.position.x, 1984 << 16);
}

#[test]
fn fixed_radius_uses_wind_word_guard_and_signed_four_thirds_floor() {
    let mut p = profile();
    p.fixed_radius = true;
    assert_eq!(
        CarrierState::new(p, packet(0x10000, 700 << 16)).radius,
        42 << 16
    );
    p.spacing = -32;
    assert_eq!(CarrierState::new(p, packet(0, 0)).radius, -42 << 16);
    p.spacing = i32::MAX;
    assert_eq!(CarrierState::new(p, packet(0, 0)).radius, -65536);
}

#[test]
fn zero_sprite_constructor_emits_immediate_raw_spaced_packets_after_sound_and_activity() {
    let p = CarrierProfile {
        sprite: 0,
        ..profile()
    };
    let parent = packet(0x10000, 348 << 16);
    let mut state = CarrierState::new(p, parent);
    let mut host = Host::new();
    assert_eq!(state.construct(p, &mut host), Ok(CarrierVisit::Retire));
    assert_eq!(
        &host.events[..2],
        &[Event::Cue([20, 5, 65536, 65536, 0]), Event::Activity]
    );
    let xs = [(960 << 16) - 48, (960 << 16) - 16, (960 << 16) + 16];
    for (event, x) in host.events[2..5].iter().zip(xs) {
        assert_eq!(
            *event,
            Event::Child([
                0x80000001,
                7,
                x as u32,
                (-208_i32 << 16) as u32,
                0x40000,
                0,
                960 << 16,
                348 << 16,
                0,
                60,
                3000
            ])
        );
    }
    assert_eq!(state.position.x, xs[2]);
    assert_eq!(state.remaining, 3);
    assert_eq!(state.phase, 0);
    assert!(!state.entered);
}

#[test]
fn empty_immediate_carrier_still_marks_activity_and_retires_without_payload() {
    for count in [0, -1, i32::MIN] {
        let p = CarrierProfile {
            sprite: 0,
            count,
            constructor_cue: 0,
            ..profile()
        };
        let mut s = CarrierState::new(p, packet(0, 0));
        let mut host = Host::new();
        assert_eq!(s.construct(p, &mut host), Ok(CarrierVisit::Retire));
        assert_eq!(host.events, [Event::Activity]);
    }
}

#[test]
fn moving_carrier_focuses_until_entry_then_emits_one_per_ordered_visit() {
    let p = CarrierProfile {
        fixed_radius: true,
        ..profile()
    };
    let mut s = CarrierState::new(p, packet(0x10000, 0));
    let mut host = Host::new();
    s.position.x = 900 << 16;
    assert_eq!(s.advance(p, &mut host), Ok(CarrierVisit::Retain));
    assert_eq!(
        &host.events[..],
        &[Event::Focus(900 << 16, -208 << 16), Event::Activity]
    );
    assert_eq!(s.remaining, 3);
    assert!(!s.entered);
    host.events.clear();
    s.advance(p, &mut host).unwrap();
    assert_eq!(host.events.len(), 3);
    assert!(s.entered);
    assert_eq!(s.remaining, 2);
    assert_eq!(host.events[0], Event::Focus(932 << 16, -208 << 16));
    assert!(matches!(host.events[1], Event::Child(_)));
    host.events.clear();
    s.advance(p, &mut host).unwrap();
    assert_eq!(host.events.len(), 2);
    assert_eq!(s.remaining, 1);
    assert!(matches!(host.events[0], Event::Child(_)));
    assert_eq!(s.phase, 3 * 0x4000);
}

#[test]
fn equality_enters_and_focus_is_retained_on_the_first_emission_visit() {
    let p = CarrierProfile {
        fixed_radius: true,
        ..profile()
    };
    let mut s = CarrierState::new(p, packet(0, 0));
    s.position.x = (960 - 42) << 16;
    let mut host = Host::new();
    s.advance(p, &mut host).unwrap();
    assert!(s.entered);
    assert_eq!(s.remaining, 2);
    assert!(matches!(
        &host.events[..],
        [Event::Focus(_, _), Event::Child(_), Event::Activity]
    ));
}

#[test]
fn retirement_is_strict_after_exhaustion_and_keeps_final_tail() {
    for (dir, boundary, step) in [
        (-65536, -1024 << 16, -32 << 16),
        (65536, 2944 << 16, 32 << 16),
    ] {
        let p = profile();
        let mut s = CarrierState::new(p, packet(dir, 0));
        s.entered = true;
        s.remaining = 0;
        s.position.x = boundary;
        s.phase = u32::MAX - 0x3fff;
        let mut host = Host::new();
        assert_eq!(s.advance(p, &mut host), Ok(CarrierVisit::Retain));
        assert_eq!(s.phase, 0);
        assert_eq!(s.position.x, boundary + step);
        assert_eq!(s.advance(p, &mut host), Ok(CarrierVisit::Retire));
        assert_eq!(s.position.x, boundary + step * 2);
        assert_eq!(s.phase, 0x4000);
        assert_eq!(&host.events[..], &[Event::Activity, Event::Activity]);
    }
}

#[test]
fn exhausted_stationary_carrier_does_not_invent_a_retirement_deadline() {
    let p = profile();
    let mut s = CarrierState::new(p, packet(0, 0));
    s.entered = true;
    s.remaining = 0;
    s.position.x = i32::MAX;
    let mut host = Host::new();
    assert_eq!(s.advance(p, &mut host), Ok(CarrierVisit::Retain));
    assert_eq!(s.position.x, i32::MAX);
    assert_eq!(host.events.len(), 1);
}

#[test]
fn emit_error_propagates_before_decrement_motion_phase_or_activity_for_whole_tick_rollback() {
    let p = profile();
    let mut s = CarrierState::new(p, packet(65536, 0));
    s.entered = true;
    let before = s;
    let mut host = Host::new();
    host.fail_child = true;
    assert_eq!(s.advance(p, &mut host), Err(()));
    assert_eq!(s, before);
    assert_eq!(host.events.len(), 1);
    assert!(matches!(host.events[0], Event::Child(_)));
}

#[test]
fn draw_retains_raw_order_flip_and_phase_without_mutating_task() {
    for (dir, resource) in [(65536, 0x401f4), (-65536, 500), (0, 500)] {
        let p = profile();
        let mut s = CarrierState::new(p, packet(dir, 0));
        s.phase = 0xdeadbeef;
        let before = s;
        assert_eq!(
            s.draw_words(p),
            [
                0x40000,
                s.position.x as u32,
                (-208_i32 << 16) as u32,
                0,
                resource,
                0xdeadbeef
            ]
        );
        assert_eq!(s, before);
        assert_eq!(s.canonical_words()[6..], s.parent);
    }
}

#[test]
fn payload_preserves_full_parent_metadata_and_wraps_product_before_signed_division() {
    let parent = packet(-65536, 123);
    let p = payload_packet(parent, GroundPosition { x: -7, y: 9 }, -33);
    assert_eq!(
        p,
        [
            0x80000001,
            7,
            (-7_i32) as u32,
            9,
            86507,
            0,
            960 << 16,
            123,
            0,
            60,
            3000
        ]
    );
    let mut extremes = parent;
    extremes[4] = i32::MAX as u32;
    assert_eq!(
        payload_packet(extremes, GroundPosition { x: 0, y: 0 }, 4)[4],
        0
    );
}

#[test]
fn actual_class_three_launch_uses_target_direction_without_charge_or_actor_offset() {
    let p = strike_launch_packet(StrikeLaunchInput {
        position: GroundPosition { x: -3, y: 5 },
        direction: -1,
        target: GroundPosition::new(600 << 16, 348 << 16),
        identity: [9, 10],
        fuse_choice: 4,
        bounce_choice: 1,
    });
    assert_eq!(
        p,
        [
            9,
            10,
            (-3_i32) as u32,
            5,
            (-65536_i32) as u32,
            0,
            600 << 16,
            348 << 16,
            0,
            60,
            5000
        ]
    );
}

#[test]
fn payload_animation_initialization_retains_wrapping_position_and_signed_division_before_mask() {
    for (x, y, vx, vy, phase, rate) in [
        (0, 0, 0, 0, 0, 65536),
        (100 << 16, 100 << 16, -65536, 0, 0, 68096),
        (-1, -1, -3, 4, 1, 65536),
        (i32::MAX, 0, 1, 0, 47186, 68812),
        (i32::MIN, 0, 0, 0, 18351, 65536),
    ] {
        let mut packet = [0; 11];
        packet[2] = x as u32;
        packet[3] = y as u32;
        packet[4] = vx as u32;
        packet[5] = vy as u32;
        assert_eq!(
            StrikeSpriteState::new(packet),
            StrikeSpriteState { phase, rate }
        );
    }
}

#[test]
fn mail_mb_and_carpet_advance_their_fixed_event_animation_even_without_a_renderer() {
    for (kind, phase) in [
        (1, 65530),
        (2, 65530),
        (4, 66185),
        (5, 66840),
        (6, 68151),
        (0x10005, 65530),
    ] {
        let mut s = StrikeSpriteState {
            phase: 65530,
            rate: 65536,
        };
        s.advance(kind);
        assert_eq!(s.phase, phase);
        assert_eq!(s.rate, 65536);
    }
    let mut s = StrikeSpriteState {
        phase: i32::MAX,
        rate: 65536,
    };
    s.advance(6);
    assert_eq!(s.phase, i32::MIN + 2620);
    assert_eq!(s.canonical_words(), [(i32::MIN + 2620) as u32, 65536]);
}
