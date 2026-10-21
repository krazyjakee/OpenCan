use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Velocity,
    Mode(u32),
    Inputs(HangInputs),
    Write(HangInputs),
    Impulse(i32, i32, u32),
    Flag(u32),
    Value(i32),
    Limit(i32),
    Update(i32),
    Spring(i32),
}
struct World {
    mode: u32,
    inputs: HangInputs,
    value: i32,
    limit: i32,
    spring: i32,
    calls: core::cell::RefCell<Trace<Call, 32>>,
    next_mode: Option<u32>,
    reread_value: Option<i32>,
    updates: bool,
    fail_impulse: bool,
}
impl World {
    fn new(mode: u32, inputs: [u32; 4]) -> Self {
        Self {
            mode,
            inputs: HangInputs(inputs),
            value: 100 << 16,
            limit: 420,
            spring: 123,
            calls: core::cell::RefCell::new(Trace::new()),
            next_mode: None,
            reread_value: None,
            updates: false,
            fail_impulse: false,
        }
    }
    fn log(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}
impl HangSteeringWorld for World {
    type Error = &'static str;
    fn velocity_60(&mut self) -> Result<MotionVelocity, Self::Error> {
        self.log(Call::Velocity);
        Ok(MotionVelocity { x: 123, y: -456 })
    }
    fn mode(&self) -> Result<u32, Self::Error> {
        self.log(Call::Mode(self.mode));
        Ok(self.mode)
    }
    fn inputs(&self) -> Result<HangInputs, Self::Error> {
        self.log(Call::Inputs(self.inputs));
        Ok(self.inputs)
    }
    fn write_inputs(&mut self, value: HangInputs) -> Result<(), Self::Error> {
        self.log(Call::Write(value));
        self.inputs = value;
        Ok(())
    }
    fn impulse_114(&mut self, x: i32, y: i32, third: u32) -> Result<(), Self::Error> {
        self.log(Call::Impulse(x, y, third));
        if self.fail_impulse {
            return Err("impulse");
        }
        if let Some(mode) = self.next_mode {
            self.mode = mode;
        }
        Ok(())
    }
    fn word_2ac(&mut self, value: u32) -> Result<(), Self::Error> {
        self.log(Call::Flag(value));
        Ok(())
    }
    fn limit_234(&self) -> Result<i32, Self::Error> {
        self.log(Call::Limit(self.limit));
        Ok(self.limit)
    }
    fn value_d0(&mut self) -> Result<i32, Self::Error> {
        let value = self.value;
        self.log(Call::Value(value));
        if let Some(next) = self.reread_value.take() {
            self.value = next;
        }
        Ok(value)
    }
    fn update_d4(&mut self, value: i32) -> Result<bool, Self::Error> {
        self.log(Call::Update(value));
        if self.updates {
            self.value = value;
        }
        Ok(self.updates)
    }
    fn value_1d8(&self) -> Result<i32, Self::Error> {
        Ok(self.spring)
    }
    fn update_1d8(&mut self, value: i32) -> Result<(), Self::Error> {
        self.log(Call::Spring(value));
        self.spring = value;
        Ok(())
    }
}

#[test]
fn horizontal_mode78_and79_impulses_keep_original_signed_division_and_flag_order() {
    for mode in [0x78, 0x79] {
        for left in [0, 1, 0x80000000] {
            for right in [0, 1, u32::MAX] {
                let mut world = World::new(mode, [0, 0, left, right]);
                steer_hang(&mut world).unwrap();
                let calls = world.calls.borrow();
                assert_eq!(calls[0], Call::Velocity);
                let direction = -i32::from(left != 0) + i32::from(right != 0);
                let mut impulses = calls
                    .iter()
                    .filter(|call| matches!(call, Call::Impulse(..)));
                if direction == 0 {
                    assert_eq!(impulses.next(), None);
                    assert!(calls.contains(&Call::Flag(0)));
                } else {
                    let expected = if mode == 0x78 {
                        Call::Impulse(direction * 6553, 6553, 0)
                    } else {
                        Call::Impulse(direction * 3276, 0, 0)
                    };
                    assert_eq!(impulses.next(), Some(&expected));
                    assert_eq!(impulses.next(), None);
                    let index = calls
                        .iter()
                        .position(|call| matches!(call, Call::Impulse(..)))
                        .unwrap();
                    assert_eq!(calls[index + 1], Call::Flag(1));
                }
            }
        }
    }
}

#[test]
fn rope_reel_uses_constraint_scalars_up_priority_wrapping_limit_and_uncapped_reread() {
    for value in [i32::MIN, -1, 0, 419 << 16, 420 << 16, i32::MAX] {
        let mut world = World::new(0x78, [1, 1, 0, 0]);
        world.value = value;
        steer_hang(&mut world).unwrap();
        assert!(
            world
                .calls
                .borrow()
                .contains(&Call::Update(value.wrapping_sub(0x40000)))
        );
        assert_eq!(
            world.value, value,
            "D4 rejection is ignored without inventing a successful update"
        );
    }
    for (limit, value, expected) in [
        (420, 420 << 16, None),
        (420, (420 << 16) - 1, Some((424 << 16) - 1)),
        (32768, 0, None),
        (65536, -1, Some(0x3ffff)),
    ] {
        let mut world = World::new(0x78, [0, 1, 0, 0]);
        world.value = value;
        world.limit = limit;
        steer_hang(&mut world).unwrap();
        let calls = world.calls.borrow();
        let updates = calls.iter().filter_map(|call| {
            if let Call::Update(value) = call {
                Some(*value)
            } else {
                None
            }
        });
        assert!(updates.eq(expected.into_iter()));
    }
    let mut world = World::new(0x78, [0, 1, 0, 0]);
    world.reread_value = Some(i32::MAX);
    steer_hang(&mut world).unwrap();
    assert!(
        world
            .calls
            .borrow()
            .contains(&Call::Update(i32::MAX.wrapping_add(0x40000)))
    );
}

#[test]
fn current_mode_is_reread_after_impulse_and_bungee_reels_its_owned1d8_only() {
    let mut world = World::new(0x78, [1, 0, 1, 0]);
    world.next_mode = Some(0x79);
    world.spring = i32::MIN;
    steer_hang(&mut world).unwrap();
    assert_eq!(world.spring, i32::MIN.wrapping_sub(0xccc));
    assert!(
        !world
            .calls
            .borrow()
            .iter()
            .any(|call| matches!(call, Call::Value(_) | Call::Update(_)))
    );
    let mut world = World::new(0x79, [0, 1, 0, 0]);
    world.spring = i32::MAX;
    steer_hang(&mut world).unwrap();
    assert_eq!(world.spring, i32::MAX.wrapping_add(0xccc));
}

#[test]
fn common_hang_control_normalizes_opposites_clears_once_and_stops_before_timers() {
    let mut world = World::new(0x78, [1, u32::MAX, 0x100, 2]);
    assert_eq!(control_hang(&mut world), Ok(true));
    let calls = world.calls.borrow();
    let mut writes = calls.iter().filter(|call| matches!(call, Call::Write(_)));
    assert_eq!(writes.next(), Some(&Call::Write(HangInputs::default())));
    assert_eq!(writes.next(), Some(&Call::Write(HangInputs::default())));
    assert_eq!(writes.next(), None);
    assert!(
        !calls
            .iter()
            .any(|call| matches!(call, Call::Impulse(..) | Call::Update(_)))
    );
    drop(calls);
    let mut world = World::new(0x65, [1; 4]);
    assert_eq!(control_hang(&mut world), Ok(false));
    assert_eq!(*world.calls.borrow(), [Call::Mode(0x65)]);
}

#[test]
fn failed_impulse_stops_before_flag_reel_and_input_clear_with_outer_rollback_required() {
    let mut world = World::new(0x79, [1, 0, 1, 0]);
    world.fail_impulse = true;
    assert_eq!(control_hang(&mut world), Err("impulse"));
    assert_eq!(world.inputs, HangInputs([1, 0, 1, 0]));
    assert!(
        !world
            .calls
            .borrow()
            .iter()
            .any(|call| matches!(call, Call::Flag(_) | Call::Update(_) | Call::Write(_)))
    );
}
