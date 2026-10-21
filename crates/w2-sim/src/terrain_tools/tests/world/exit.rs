use super::*;

#[test]
fn torch_exit_always_releases_body90_but_failed_f8_preserves_pose_position_and_entry18c() {
    let mut world = World::new();
    world.body90 = 1;
    world.entry18c = 7;
    world.playing = true;
    world.actor.position = [-1, -17];
    let old = world.actor;
    exit_torch(&mut world, 0).unwrap();
    assert_eq!(
        world.events,
        [
            Event::Body90(0),
            Event::PositionF8([old.position[0], old.position[1] + (6 << 16)], false)
        ]
    );
    assert_eq!(world.actor, old);
    assert_eq!(
        (
            world.body90,
            world.entry18c,
            world.draw_index,
            world.position_index
        ),
        (0, 7, 0, 0)
    );
    assert!(
        world.playing,
        "422a20 does not contain a loop-handle teardown"
    );
}

#[test]
fn accepted_six_pixel_exit_query_restores_current_selected_aim_even_if_first_commit_is_blocked() {
    let mut world = World::new();
    world.body90 = 1;
    world.f8_answer = true;
    world.positions = Trace::from([false]);
    world.selected_aim = 0x90;
    world.actor.aim = 0x8123;
    let position = world.actor.position;
    let mask = world.actor.collision_mask;
    exit_torch(&mut world, 0).unwrap();
    assert_eq!(
        world.events,
        [
            Event::Body90(0),
            Event::PositionF8([position[0], position[1] + (6 << 16)], true),
            Event::Position([position[0], position[1] + (1 << 16)], mask, false),
            Event::ProviderClear,
            Event::ProviderAt(0x90, 0x8123),
            Event::Entry18c(1)
        ]
    );
    assert_eq!(world.actor.position, position);
    assert_eq!((world.body90, world.entry18c, world.draw_index), (0, 1, 0));
}

#[test]
fn torch_exit_commits_successive_one_pixel_steps_synchronously_until_first_rejection() {
    let mut world = World::new();
    world.body90 = 1;
    world.f8_answer = true;
    world.positions = Trace::from([true, true, false]);
    world.actor.position = [(100 << 16) + 17, (200 << 16) + 51];
    let old = world.actor.position;
    let mask = world.actor.collision_mask;
    exit_torch(&mut world, 0).unwrap();
    assert_eq!(
        world.events,
        [
            Event::Body90(0),
            Event::PositionF8([old[0], old[1] + (6 << 16)], true),
            Event::Position([old[0], old[1] + (1 << 16)], mask, true),
            Event::Position([old[0], old[1] + (2 << 16)], mask, true),
            Event::Position([old[0], old[1] + (3 << 16)], mask, false),
            Event::ProviderClear,
            Event::ProviderAt(0x70, 0x8000),
            Event::Entry18c(1)
        ]
    );
    assert_eq!(world.actor.position, [old[0], old[1] + (2 << 16)]);
    assert_eq!((world.position_index, world.draw_index), (3, 0));
}

#[test]
fn exit_six_pixel_query_uses_original_wrapping_fixed_words_without_flooring_or_mask_swap() {
    let mut world = World::new();
    world.actor.position = [i32::MIN + 17, i32::MAX - (5 << 16)];
    let position = world.actor.position;
    let mask = world.actor.collision_mask;
    exit_torch(&mut world, 0).unwrap();
    assert_eq!(
        world.events,
        [
            Event::Body90(0),
            Event::PositionF8([position[0], position[1].wrapping_add(6 << 16)], false)
        ]
    );
    assert_eq!(world.actor.collision_mask, mask);
    assert_eq!(world.actor.position, position);
}
