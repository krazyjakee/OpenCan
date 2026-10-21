use super::*;
use crate::movement_common::CommonControlWords;
use crate::test_support::Trace;

mod girder_admission;
mod world;

fn common() -> CommonControlWords {
    CommonControlWords {
        word_1a8: 0,
        word_1ac: 0,
        word_1c4: 0,
        word_1c8: 0,
        word_1d0: 0,
    }
}

#[test]
fn physical_identities_never_alias_class_words_or_truncated_selectors() {
    for (id, subkind, mode, resource) in [
        (TerrainToolId::BlowTorch, 11, Some(0x71), 0x70),
        (TerrainToolId::PneumaticDrill, 7, Some(0x6e), 0x90),
        (TerrainToolId::Girder, 16, None, 0x5e),
    ] {
        assert_eq!(TerrainToolId::from_raw(id.raw()), Some(id));
        assert_eq!(id.factory_kind(), [4, subkind]);
        assert_eq!(id.actor_mode(), mode);
        assert_eq!(id.aim_resource(), resource);
        assert_eq!(id.initial_actions(), 1);
    }
    for raw in [4, 7, 11, 16, 24, 28, 0x10019, u32::MAX] {
        assert_eq!(TerrainToolId::from_raw(raw), None);
    }
}

#[test]
fn torch_uses_three_quantized_sixth_turn_aims_and_existing_repeat_gates() {
    let id = TerrainToolId::BlowTorch;
    for (input, expected) in [(0, 0x5400), (0x8000, 0x8000), (0x10000, 0xaa00)] {
        assert_eq!(id.prepared_aim(input, 1), Ok(expected));
    }
    let mut gates = common();
    gates.word_1c4 = 1;
    gates.word_1c8 = 1;
    assert_eq!(id.adjust_aim(0x8000, true, true, 1, &mut gates), Ok(0x5400));
    assert_eq!((gates.word_1a8, gates.word_1ac), (0, 16));
    assert_eq!((gates.word_1c4, gates.word_1c8), (1, 1));
    //Down's gate is occupied; simultaneous Up now gets its original branch.
    assert_eq!(id.adjust_aim(0x5400, true, true, 1, &mut gates), Ok(0x8000));
    assert_eq!((gates.word_1a8, gates.word_1ac), (16, 16));
    assert_eq!(
        id.adjust_aim(0x8000, true, false, 1, &mut gates),
        Ok(0x8000)
    );
}

#[test]
fn drill_and_girder_have_no_held_vertical_aim_mutation_or_repeat_reset() {
    for id in [TerrainToolId::PneumaticDrill, TerrainToolId::Girder] {
        let mut gates = common();
        gates.word_1a8 = 3;
        gates.word_1ac = 7;
        let before = gates;
        assert_eq!(
            id.adjust_aim(0x8123, true, false, 1, &mut gates),
            Ok(0x8123)
        );
        assert_eq!(gates, before);
        assert_eq!(id.prepared_aim(0x10000, 3), Ok(0xfc00));
    }
}

#[test]
fn profiles_preserve_full_unsigned_duration_and_do_not_treat_power_as_identity() {
    for id in [TerrainToolId::BlowTorch, TerrainToolId::PneumaticDrill] {
        for duration_ms in [0, 1, 19, 20, 65535] {
            let dig = DigProfile {
                damage: 255,
                strength: 0,
                angle_degrees: 128,
                duration_ms,
            };
            let profile = if id == TerrainToolId::BlowTorch {
                TerrainToolProfile::BlowTorch(dig)
            } else {
                TerrainToolProfile::PneumaticDrill(dig)
            };
            assert_eq!(profile.checked(id.factory_kind()), Ok(profile));
            assert_eq!(
                profile.checked([4, 0]),
                Err(TerrainToolProfileError::FactoryKind)
            );
        }
    }
    let invalid = TerrainToolProfile::BlowTorch(DigProfile {
        damage: 1,
        strength: 2,
        angle_degrees: 3,
        duration_ms: 65536,
    });
    assert_eq!(
        invalid.checked([4, 11]),
        Err(TerrainToolProfileError::Duration)
    );
}

#[test]
fn only_torch_has_a_directed_packet_and_facing_reflects_its_horizontal_component() {
    let profile = TerrainToolProfile::initialized(TerrainToolId::BlowTorch);
    assert_eq!(profile.packet_direction(0x8000, 1), Ok([65536, 0]));
    assert_eq!(profile.packet_direction(0x8000, -1), Ok([-65536, 0]));
    for id in [TerrainToolId::PneumaticDrill, TerrainToolId::Girder] {
        assert_eq!(
            TerrainToolProfile::initialized(id).packet_direction(0x8000, -1),
            Ok([0, 0])
        );
    }
    assert_eq!(
        profile.packet_direction(0x8000, 0),
        Err(TerrainToolProfileError::Facing)
    );
}

#[test]
fn launch_after_and_retirement_are_separate_original_old_zero_visits() {
    for id in TerrainToolId::ALL {
        let mut action = TerrainToolAction::default();
        assert!(action.begin(1));
        assert!(!action.begin(1));
        assert_eq!(action.control(true, 1), TerrainToolControl::None);
        assert_eq!(action.control(true, 1), TerrainToolControl::Fire);
        action.dispatched(id, id.actor_mode().unwrap_or(0x69));
        if let Some(mode) = id.actor_mode() {
            assert!(action.can_stop(mode, id));
            assert_eq!(action.control(true, 1), TerrainToolControl::None);
            action.actor_finished();
        }
        assert_eq!(action.control(true, 1), TerrainToolControl::Finishing);
        assert_eq!(action.control(true, 1), TerrainToolControl::Retired);
        assert_eq!(action.control(true, 1), TerrainToolControl::None);
        assert!(!action.can_change_weapon());
    }
}

#[test]
fn incoming_mode_interrupts_old_tool_without_claiming_a_second_completion() {
    for id in TerrainToolId::ALL {
        let mut action = TerrainToolAction::default();
        action.begin(1);
        action.dispatched(id, 0x7d);
        assert_eq!(action.phase, TerrainToolPhase::Retired);
        assert_eq!(action.control(true, 1), TerrainToolControl::None);
        assert!(!action.can_stop(0x7d, id));
    }
}

#[test]
fn girder_selection_uses_checked_resources_and_signed_target_pixels() {
    assert_eq!(GirderVariant::checked(-1, 18), None);
    assert_eq!(GirderVariant::checked(18, 18), None);
    let variant = GirderVariant::checked(17, 18).unwrap();
    assert_eq!(variant.bank_cell(), [1, 8]);
    let placement = GirderPlacement::from_target(variant, [-1, (9 << 16) + 1], [5, 3]).unwrap();
    assert_eq!(placement.pixel, [-3, 8]);
    assert_eq!(placement.dirty_bounds(), [-3, 8, 2, 11]);
    assert!(GirderPlacement::from_target(variant, [0, 0], [0, 3]).is_none());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Holder,
    Primary,
    Dirty([i32; 4]),
    Sound(u32, u32, u32),
    Mark(u32),
    Ack(u32),
}

#[derive(Default)]
struct World {
    events: Trace<Event, 6>,
    fail_at: Option<usize>,
}
impl World {
    fn push(&mut self, event: Event) -> Result<(), u8> {
        if self.fail_at == Some(self.events.len()) {
            return Err(7);
        }
        self.events.push(event);
        Ok(())
    }
}
impl GirderWorld for World {
    type Error = u8;
    fn add_holder_plane(&mut self, _: GirderPlacement) -> Result<(), u8> {
        self.push(Event::Holder)
    }
    fn add_primary_plane(&mut self, _: GirderPlacement) -> Result<(), u8> {
        self.push(Event::Primary)
    }
    fn invalidate(&mut self, bounds: [i32; 4]) -> Result<(), u8> {
        self.push(Event::Dirty(bounds))
    }
    fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), u8> {
        self.push(Event::Sound(source, cue, kind))
    }
    fn mark_team(&mut self, _: u32, marker: u32) -> Result<(), u8> {
        self.push(Event::Mark(marker))
    }
    fn acknowledge_team(&mut self, _: u32, marker: u32) -> Result<(), u8> {
        self.push(Event::Ack(marker))
    }
}

#[test]
fn girder_mutations_invalidation_and_team_acknowledgement_keep_original_order() {
    let placement = GirderPlacement::from_target(
        GirderVariant::checked(0, 1).unwrap(),
        [20 << 16, 30 << 16],
        [5, 3],
    )
    .unwrap();
    let expected = [
        Event::Holder,
        Event::Primary,
        Event::Dirty([18, 29, 23, 32]),
        Event::Sound(8, 0x4e, 3),
        Event::Mark(3),
        Event::Ack(10),
    ];
    let mut world = World::default();
    place_girder(&mut world, 8, placement).unwrap();
    assert_eq!(world.events, expected);
    for failed in 0..6 {
        let mut world = World {
            fail_at: Some(failed),
            ..World::default()
        };
        assert_eq!(place_girder(&mut world, 8, placement), Err(7));
        assert_eq!(world.events[..], expected[..failed]);
    }
}

#[test]
fn torch_mask_thresholds_and_constructor_mirror_keep_exact_pixels_and_untouched_columns() {
    for (facing, up, flat, down) in [
        (
            -1,
            DigMask::TorchLeftUp,
            DigMask::TorchLeftFlat,
            DigMask::TorchLeftDown,
        ),
        (
            1,
            DigMask::TorchRightUp,
            DigMask::TorchRightFlat,
            DigMask::TorchRightDown,
        ),
    ] {
        assert_eq!(DigMask::torch(facing, -0x199a), Ok(up));
        assert_eq!(DigMask::torch(facing, -0x1999), Ok(flat));
        assert_eq!(DigMask::torch(facing, 0x1999), Ok(flat));
        assert_eq!(DigMask::torch(facing, 0x199a), Ok(down));
    }
    assert_eq!(DigMask::raw_atlas_pixel(259, 32), [351, 0]);
    assert_eq!(DigMask::raw_atlas_pixel(354, 63), [256, 31]);
    for pixel in [[256, 32], [258, 63], [355, 32], [259, 31], [259, 64]] {
        assert_eq!(DigMask::raw_atlas_pixel(pixel[0], pixel[1]), pixel);
    }
}

#[test]
fn drill_random_branch_uses_high_nibble_then_jitter_and_separate_impulse_sign_bit() {
    assert!(drill_cuts(0x4ffff));
    assert!(!drill_cuts(0x50000));
    assert!(drill_cuts(0xfff0ffff));
    assert_eq!(
        drill_sample([100 << 16, 200 << 16], 1, 0, 65535),
        Ok([(100 << 16) - 0x38000, (200 << 16) + 65535])
    );
    assert_eq!(
        drill_sample([100 << 16, 200 << 16], -1, 65535, 0),
        Ok([(100 << 16) + 0x37ffd, 200 << 16])
    );
    let TerrainToolProfile::PneumaticDrill(profile) =
        TerrainToolProfile::initialized(TerrainToolId::PneumaticDrill)
    else {
        panic!()
    };
    let positive = profile.drill_contact([0, 0], 0).unwrap();
    let negative = profile.drill_contact([0, 0], 0x100).unwrap();
    assert_eq!(positive.impulse[0], -negative.impulse[0]);
    assert_eq!(positive.impulse[1], negative.impulse[1]);
    assert_eq!(
        (
            positive.kind,
            positive.sound,
            positive.effect,
            positive.category_mask
        ),
        (2, 0x35, 0, 0x806600)
    );
}

#[test]
fn torch_phase_reanchors_at_whole_carry_and_timer_preserves_negative_expiry() {
    let mut state = DigState::new(19);
    state.enter_torch(19, 100 << 16);
    assert_eq!(
        state.torch_position([100 << 16, 200 << 16], 1, 0),
        Ok([(100 << 16) + 9 * 0xf5c, 200 << 16])
    );
    state.torch_phase = 0xffff;
    let next = state.torch_position([110 << 16, 200 << 16], -1, 0).unwrap();
    assert_eq!(state.torch_whole, 1);
    assert_eq!(state.torch_anchor_x, 110 << 16);
    assert_eq!(next[0], (110 << 16) - 9 * 0xf5b);
    assert!(!state.decrement());
    assert_eq!(state.remaining_ms, -1);
}

#[test]
fn accepted_target_event_sign_extends_packed_shorts_and_retains_full_selector_words() {
    let target = TerrainToolTarget::from_event(0x8000ffff, 0x12345678, i32::MIN);
    assert_eq!(target.position, [-65536, i32::MIN]);
    assert_eq!(target.direction_word, 0x12345678);
    assert_eq!(target.variant_word, i32::MIN);
}
