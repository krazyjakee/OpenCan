use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Row(i32),
    Registry(i32),
    Bounds(i32, i32),
    Pending,
    Envelope(EnvelopeOutput),
}
struct Host {
    water: i32,
    bounds: WaterBounds,
    events: Trace<Event, 32>,
}
impl Host {
    fn new(water: i32) -> Self {
        Self {
            water,
            bounds: WaterBounds {
                left_fixed: 2 << 16,
                top_fixed: 2 << 16,
            },
            events: Trace::new(),
        }
    }
}
impl EnvironmentProgressHost for Host {
    type Error = &'static str;
    fn invalid_progress_divisor(&mut self, _: u32) -> Self::Error {
        "zero wrapped duration divisor"
    }
    fn waterline(&self) -> i32 {
        self.water
    }
    fn world_bounds(&self) -> WaterBounds {
        self.bounds
    }
    fn lower_waterline_one(&mut self, water: i32) -> Result<(), Self::Error> {
        assert_eq!(self.water.wrapping_sub(1), water);
        self.water = water;
        self.events.push(Event::Row(water));
        Ok(())
    }
    fn publish_waterline(&mut self) -> Result<(), Self::Error> {
        self.events.push(Event::Registry(self.water));
        Ok(())
    }
    fn publish_lower_bound(&mut self, lower: i32, removal: i32) -> Result<(), Self::Error> {
        self.events.push(Event::Bounds(lower, removal));
        Ok(())
    }
    fn refresh_action_pending(&mut self) -> Result<(), Self::Error> {
        self.events.push(Event::Pending);
        Ok(())
    }
    fn publish_envelope(&mut self, output: EnvelopeOutput) -> Result<(), Self::Error> {
        self.events.push(Event::Envelope(output));
        Ok(())
    }
}

#[test]
fn water_uses_old_progress_orders_each_row_then_registry_bounds_and_pending() {
    let mut rules = EnvironmentRules::new(100);
    rules.request_water(100, 20, 1);
    let mut host = Host::new(100);
    rules.advance_water(&mut host).unwrap();
    assert_eq!(host.water, 100);
    assert_eq!(rules.water_progress, 1310);
    assert_eq!(
        host.events,
        [
            Event::Registry(100),
            Event::Bounds(482 << 16, 522),
            Event::Pending
        ]
    );
    rules.water_progress = 0x8000;
    host.events.clear();
    rules.advance_water(&mut host).unwrap();
    let mut expected = Trace::<Event, 32>::new();
    expected.extend((90..100).rev().map(Event::Row));
    expected.extend([
        Event::Registry(90),
        Event::Bounds(482 << 16, 522),
        Event::Pending,
    ]);
    assert_eq!(host.events, expected);
    assert_eq!(rules.water_progress, 0x8000 + 1310);
}

#[test]
fn lower_world_bound_preserves_left_based_fallback_and_full_signed_difference() {
    let mut rules = EnvironmentRules::new(100);
    rules.request_water(100, 0, 1);
    let mut host = Host::new(100);
    host.bounds = WaterBounds {
        left_fixed: 11 << 16,
        top_fixed: 101 << 16,
    };
    rules.advance_water(&mut host).unwrap();
    assert_eq!(host.events[1], Event::Bounds(491 << 16, 531));
    host.bounds = WaterBounds {
        left_fixed: -2046 << 16,
        top_fixed: -2046 << 16,
    };
    host.events.clear();
    rules.advance_water(&mut host).unwrap();
    assert_eq!(host.events[1], Event::Bounds(260 << 16, 300));
}

#[test]
fn completing_water_refreshes_pending_once_then_inactive_visits_emit_nothing() {
    let mut rules = EnvironmentRules::new(100);
    rules.request_water(100, 20, 1);
    rules.water_progress = 65500;
    let mut host = Host::new(100);
    rules.advance_water(&mut host).unwrap();
    assert_eq!(host.water, 80);
    assert_eq!(rules.water_progress, -1);
    assert_eq!(host.events.last(), Some(&Event::Pending));
    host.events.clear();
    rules.advance_water(&mut host).unwrap();
    assert!(host.events.is_empty());
}

#[test]
fn duration_is_wrapped_signed_division_and_zero_is_diagnostic_without_partial_output() {
    let mut rules = EnvironmentRules::new(100);
    rules.request_water(100, 20, 0);
    let before = rules;
    let mut host = Host::new(100);
    assert!(rules.advance_water(&mut host).is_err());
    assert_eq!(rules, before);
    assert!(host.events.is_empty());
    rules.water_coefficient = u32::MAX;
    rules.advance_water(&mut host).unwrap();
    assert_eq!(rules.water_progress, -1310);
    rules.request_environment(0);
    let before = rules;
    let mut envelope = EnvelopeState::new(123);
    let saved = envelope;
    host.events.clear();
    assert!(rules.advance_envelope(&mut envelope, &mut host).is_err());
    assert_eq!(rules, before);
    assert_eq!(envelope, saved);
    assert!(host.events.is_empty());
}

#[test]
fn envelope_has_exact_triangle_two_comparison_smoothing_loop_gain_and_camera_amplitude() {
    let mut rules = EnvironmentRules::new(100);
    rules.request_environment(10);
    let mut envelope = EnvelopeState::new(0);
    let mut host = Host::new(100);
    let output = rules.advance_envelope(&mut envelope, &mut host).unwrap();
    assert_eq!(rules.environmental_progress, 131);
    assert_eq!(
        output,
        EnvelopeOutput {
            triangle: 0,
            target_gain: 0x3333,
            gain: 0xccc,
            shake_x: 0x6660
        }
    );
    assert_eq!(host.events, [Event::Pending, Event::Envelope(output)]);
    rules.environmental_progress = 0;
    envelope.gain = 13000;
    assert_eq!(
        rules
            .advance_envelope(&mut envelope, &mut host)
            .unwrap()
            .gain,
        13000
    );
    rules.environmental_progress = 0x8000;
    envelope.gain = 65535;
    let peak = rules.advance_envelope(&mut envelope, &mut host).unwrap();
    assert_eq!(peak.triangle, 0x10000);
    assert_eq!(peak.target_gain, 0x13333);
    assert_eq!(peak.gain, 0x10000);
    assert_eq!(peak.shake_x, 0x80000);
}

#[test]
fn inactive_envelope_fades_loops_without_pending_refresh_and_retains_last_triangle() {
    let mut rules = EnvironmentRules::new(100);
    let mut envelope = EnvelopeState {
        gain: 1,
        triangle: 72,
    };
    let mut host = Host::new(100);
    let output = rules.advance_envelope(&mut envelope, &mut host).unwrap();
    assert_eq!(
        output,
        EnvelopeOutput {
            triangle: 72,
            target_gain: 0,
            gain: 0,
            shake_x: 0
        }
    );
    assert_eq!(host.events, [Event::Envelope(output)]);
}
