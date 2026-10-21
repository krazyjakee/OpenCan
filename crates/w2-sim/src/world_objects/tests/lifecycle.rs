use super::super::*;
use super::Log;
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Active,
    Wet,
    Refresh,
    Enter(u32),
    Probe(i32),
    Draw,
    Water(u32),
    Breakup,
    Remove,
    Mask(u32),
}
struct World {
    position: GroundPosition,
    wet: Log<bool>,
    active: bool,
    hit_y: Option<i32>,
    draw: u32,
    calls: Log<Call>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            position: GroundPosition::new(1 << 16, 2 << 16),
            wet: Log::from([false]),
            active: false,
            hit_y: None,
            draw: 0x20001,
            calls: Log::default(),
        }
    }
}
impl World {
    fn wet(&mut self) -> bool {
        self.calls.push(Call::Wet);
        if self.wet.len() > 1 {
            self.wet.remove(0)
        } else {
            self.wet[0]
        }
    }
}
impl CrateUpdateHost for World {
    type Error = &'static str;
    fn position(&self) -> GroundPosition {
        self.position
    }
    fn physically_active_f0(&mut self) -> Result<bool, Self::Error> {
        self.calls.push(Call::Active);
        Ok(self.active)
    }
    fn refresh_rank_and_activity(&mut self, _: GroundPosition) -> Result<(), Self::Error> {
        self.calls.push(Call::Refresh);
        Ok(())
    }
    fn wet_f4(&mut self) -> Result<bool, Self::Error> {
        Ok(self.wet())
    }
    fn enter_mode(&mut self, state: &mut CrateState, mode: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Enter(mode));
        state.mode = mode;
        Ok(())
    }
    fn probe_f8(&mut self, p: GroundPosition) -> Result<bool, Self::Error> {
        self.calls.push(Call::Probe(p.y));
        Ok(self.hit_y == Some(p.y))
    }
    fn draw_113c(&mut self) -> u32 {
        self.calls.push(Call::Draw);
        self.draw
    }
    fn water_effect(&mut self, _: GroundPosition, count: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Water(count));
        Ok(())
    }
    fn breakup(&mut self, _: &mut CrateState) -> Result<(), Self::Error> {
        self.calls.push(Call::Breakup);
        Ok(())
    }
    fn remove(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Remove);
        Ok(())
    }
}
impl OilDrumUpdateHost for World {
    type Error = &'static str;
    fn position(&self) -> GroundPosition {
        self.position
    }
    fn wet_f4(&mut self) -> Result<bool, Self::Error> {
        Ok(self.wet())
    }
    fn physically_active_f0(&mut self) -> Result<bool, Self::Error> {
        self.calls.push(Call::Active);
        Ok(self.active)
    }
    fn refresh_rank_and_activity(&mut self, _: GroundPosition) -> Result<(), Self::Error> {
        self.calls.push(Call::Refresh);
        Ok(())
    }
    fn draw_113c(&mut self) -> u32 {
        self.calls.push(Call::Draw);
        self.draw
    }
    fn water_effect(&mut self, _: GroundPosition, count: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Water(count));
        Ok(())
    }
    fn set_query_mask(&mut self, mask: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Mask(mask));
        Ok(())
    }
    fn breakup(&mut self, _: &mut OilDrumState) -> Result<(), Self::Error> {
        self.calls.push(Call::Breakup);
        Ok(())
    }
    fn remove(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Remove);
        Ok(())
    }
}
fn crate_state(mode: u32) -> CrateState {
    CrateState {
        mode,
        ..CrateState::initialized(
            GroundPosition::new(1 << 16, 2 << 16),
            CrateContents {
                selector: 35,
                quantity: 1,
            },
            false,
        )
    }
}

#[test]
fn falling_crate_constructor_boundary_is_requested_y_and_forced_flag_not_selected_payload() {
    for (y, forced, mode, sound) in [
        (-101, false, 0x65, true),
        (-100, false, 0x65, true),
        (-99, false, 0x64, false),
        (-101, true, 0x64, false),
        (-100, true, 0x64, false),
    ] {
        for selector in [-1, 0, 1, 35, 48] {
            let state = CrateState::initialized(
                GroundPosition { x: 5, y: y * 65536 },
                CrateContents {
                    selector,
                    quantity: 4,
                },
                forced,
            );
            assert_eq!(state.mode, mode);
            assert_eq!(state.falling_sound(forced), sound);
            assert_eq!(
                (
                    state.opening,
                    state.water_phase,
                    state.animation_phase,
                    state.word_134
                ),
                (0, 0, 0, 0)
            );
        }
    }
}

#[test]
fn crate_wet_transition_preempts_armed_breakup_and_boundary_but_dry_breakup_precedes_boundary() {
    let mut state = crate_state(0x67);
    let mut world = World {
        active: true,
        wet: Log::from([true]),
        ..World::default()
    };
    advance_crate(&mut state, 2, &mut world).unwrap();
    assert_eq!(state.mode, 0x66);
    assert_eq!(
        world.calls,
        [
            Call::Active,
            Call::Refresh,
            Call::Wet,
            Call::Enter(0x66),
            Call::Remove
        ]
    );
    let mut state = crate_state(0x67);
    let mut world = World::default();
    advance_crate(&mut state, 2, &mut world).unwrap();
    assert_eq!(
        world.calls,
        [Call::Active, Call::Wet, Call::Breakup, Call::Remove]
    );
}

#[test]
fn opening_and_falling_probes_keep_strict_limits_and_sixteen_pixel_steps() {
    let mut state = crate_state(0x64);
    state.opening = 65536 - 0x51e - 1;
    let mut world = World::default();
    advance_crate(&mut state, 1000, &mut world).unwrap();
    assert_eq!(state.opening, 65535);
    assert_eq!(state.mode, 0x64);
    assert_eq!(world.calls, [Call::Active, Call::Wet]);
    world.calls.clear();
    advance_crate(&mut state, 1000, &mut world).unwrap();
    let probes = world
        .calls
        .iter()
        .filter_map(|c| {
            if let Call::Probe(y) = c {
                Some(*y)
            } else {
                None
            }
        })
        .collect::<Log<_>>();
    assert_eq!(
        probes,
        (0..12).map(|n| (2 + 16 * n) << 16).collect::<Log<_>>()
    );
    assert_eq!(state.mode, 0x65);
    assert_eq!(world.calls.last(), Some(&Call::Enter(0x65)));
    world.calls.clear();
    world.hit_y = Some((2 + 96) << 16);
    advance_crate(&mut state, 1000, &mut world).unwrap();
    assert_eq!(state.mode, 0x68);
    assert_eq!(world.calls.last(), Some(&Call::Enter(0x68)));
    assert_eq!(
        world
            .calls
            .iter()
            .filter(|c| matches!(c, Call::Probe(_)))
            .count(),
        7
    );
    let mut state = crate_state(0x65);
    world.calls.clear();
    world.hit_y = Some((2 + 100) << 16);
    advance_crate(&mut state, 1000, &mut world).unwrap();
    assert_eq!(state.mode, 0x65);
    assert!(!world.calls.iter().any(|c| matches!(c, Call::Enter(_))));
}

#[test]
fn crate_and_oil_take_different_bits_from_their_shared_presentation_stream() {
    let mut state = crate_state(0x66);
    state.water_phase = 0xc000;
    let mut world = World {
        wet: Log::from([true]),
        ..World::default()
    };
    advance_crate(&mut state, 1000, &mut world).unwrap();
    assert_eq!(state.water_phase, 0);
    assert_eq!(
        world.calls,
        [Call::Active, Call::Wet, Call::Draw, Call::Water(2)]
    );
    world.calls.clear();
    let mut oil = OilDrumState {
        water_phase: 0xc000,
        ..OilDrumState::default()
    };
    advance_oil_drum(&mut oil, 1000, &mut world).unwrap();
    assert_eq!(oil.water_phase, 0);
    assert_eq!(oil.word_134, 1);
    assert_eq!(
        world.calls,
        [
            Call::Wet,
            Call::Active,
            Call::Wet,
            Call::Draw,
            Call::Water(3)
        ]
    );
    for _ in 0..3 {
        advance_oil_drum(&mut oil, 1000, &mut world).unwrap();
    }
    assert_eq!(oil.water_phase, 0xc000);
    assert_eq!(
        world
            .calls
            .iter()
            .filter(|c| matches!(c, Call::Draw))
            .count(),
        1
    );
}

#[test]
fn oil_keeps_two_wet_observations_and_full_guard_before_mode_breakup() {
    let mut oil = OilDrumState {
        mode: 1,
        ..OilDrumState::default()
    };
    let mut world = World {
        wet: Log::from([false, true]),
        active: true,
        ..World::default()
    };
    advance_oil_drum(&mut oil, 1000, &mut world).unwrap();
    assert_eq!(oil.word_134, 1);
    assert_eq!(
        world.calls,
        [
            Call::Wet,
            Call::Active,
            Call::Refresh,
            Call::Wet,
            Call::Mask(0x400000),
            Call::Breakup,
            Call::Remove
        ]
    );
    world.calls.clear();
    world.position.y = 1000 << 16;
    advance_oil_drum(&mut oil, 1000, &mut world).unwrap();
    assert_eq!(world.calls.last(), Some(&Call::Remove));
    assert!(!world.calls.contains(&Call::Breakup));
}

#[test]
fn oil_damage_and_crate_animation_are_raw_wrapping_words_not_fuse_or_health_substitutes() {
    let mut oil = OilDrumState::default();
    assert!(!oil.direct_hit(1, 49));
    assert_eq!(oil.damage, 49);
    assert!(oil.direct_hit(1, 1));
    assert_eq!(oil.damage, 50);
    assert!(oil.direct_hit(2, 0));
    assert_eq!(oil.damage, 50);
    assert!(oil.after_blast(-1));
    assert!(!oil.after_blast(0));
    oil.damage = i32::MAX;
    assert!(!oil.direct_hit(1, 1));
    assert_eq!(oil.damage, i32::MIN);
    oil.word_134 = 0x100;
    let before = oil;
    assert!(!oil.direct_hit(2, 999));
    assert!(!oil.after_blast(1));
    assert_eq!(oil, before);
    for (mode, step) in [
        (0x64, 0),
        (0x65, 0x51e),
        (0x66, 0x51e),
        (0x67, 0),
        (0x68, 0xa3d),
    ] {
        let mut state = crate_state(mode);
        state.animation_phase = i32::MAX;
        state.advance_animation();
        assert_eq!(state.animation_phase, i32::MAX.wrapping_add(step));
    }
}

#[test]
fn actual_controller_initial_cooldown_reads_full_existing_state_without_a_draw_or_zero_default() {
    for (state, expected) in [
        (0, 0xffffffff),
        (7, 0xfffffff8),
        (8999, 0xffffdcd8),
        (9000, 0xffffffff),
        (0xffffffff, 0xfffff618),
        (0x12345678, 0xffffefd7),
    ] {
        let random = crate::random::GameRandomStreams::new(state);
        let before = random.states();
        let drop = CrateDropState::initialized(random.states().state_1138);
        assert_eq!(drop.last_special_counter, expected);
        assert_eq!(random.states(), before);
        assert_eq!((drop.ordinary_count, drop.special_count), (0, 0));
        assert!(0_u32.wrapping_sub(drop.last_special_counter) <= 9000);
    }
}
