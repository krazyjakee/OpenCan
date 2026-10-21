use super::*;
use crate::melee::{ContactCandidate, ContactHit, MeleeContacts};
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Update,
    Enter(u32),
    Provider(u32, bool),
    Phase(i32),
    Tracking,
    Body90(u32),
    Mark(u32),
    Ack(u32),
    Draw(u32),
    Erase(DigMask, [i32; 2]),
    Position([i32; 2], u32, bool),
    Query([i32; 2]),
    Mask(u32),
    Loop([u32; 4]),
    Volume(i32),
    Hit(u32, ContactHit),
    Sound(u32, u32),
    Effect(u32),
    ProviderClear,
    ProviderAt(u32, i32),
    PositionF8([i32; 2], bool),
    Entry18c(u32),
}

struct World {
    actor: DigActorView,
    events: Trace<Event, 64>,
    draws: Trace<u32, 4>,
    draw_index: usize,
    positions: Trace<bool, 8>,
    position_index: usize,
    collision: bool,
    playing: bool,
    candidates: Trace<ContactCandidate, 4>,
    facing_after_hit: Option<i32>,
    f8_answer: bool,
    selected_aim: u32,
    body90: u32,
    entry18c: u32,
}
impl World {
    fn new() -> Self {
        Self {
            actor: DigActorView {
                position: [100 << 16, 200 << 16],
                facing: 1,
                aim: 0x8000,
                provider_resource: 0x73,
                collision_mask: 0xe46200,
            },
            events: Trace::new(),
            draws: Trace::new(),
            draw_index: 0,
            positions: Trace::new(),
            position_index: 0,
            collision: false,
            playing: false,
            candidates: Trace::new(),
            facing_after_hit: None,
            f8_answer: false,
            selected_aim: 0x70,
            body90: 0,
            entry18c: 0,
        }
    }
}
impl MeleeContacts for World {
    type Cursor = usize;
    type Error = &'static str;
    fn begin(&mut self) -> Result<usize, Self::Error> {
        Ok(0)
    }
    fn next(&mut self, cursor: &mut usize) -> Result<Option<ContactCandidate>, Self::Error> {
        let candidate = self.candidates.get(*cursor).copied();
        *cursor += 1;
        Ok(candidate)
    }
    fn hit(&mut self, _: u32, target: u32, hit: ContactHit) -> Result<(), Self::Error> {
        self.events.push(Event::Hit(target, hit));
        if let Some(facing) = self.facing_after_hit {
            self.actor.facing = facing;
        }
        Ok(())
    }
    fn sound(&mut self, _: u32, cue: u32, kind: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Sound(cue, kind));
        Ok(())
    }
    fn effect(&mut self, _: u32, _: [i32; 2], resource: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Effect(resource));
        Ok(())
    }
}
impl TerrainToolWorld for World {
    fn view(&self, _: u32) -> Result<DigActorView, Self::Error> {
        Ok(self.actor)
    }
    fn actor_update(&mut self, _: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Update);
        Ok(())
    }
    fn enter_mode(&mut self, _: u32, mode: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Enter(mode));
        Ok(())
    }
    fn provider(&mut self, _: u32, resource: u32, clear: bool) -> Result<(), Self::Error> {
        self.actor.provider_resource = resource;
        self.events.push(Event::Provider(resource, clear));
        Ok(())
    }
    fn provider_phase(&mut self, _: u32, phase: i32) -> Result<(), Self::Error> {
        self.events.push(Event::Phase(phase));
        Ok(())
    }
    fn clear_provider(&mut self, _: u32) -> Result<(), Self::Error> {
        self.actor.provider_resource = 0;
        self.events.push(Event::ProviderClear);
        Ok(())
    }
    fn selected_aim_resource(&self, _: u32) -> Result<u32, Self::Error> {
        Ok(self.selected_aim)
    }
    fn append_provider_at(&mut self, _: u32, resource: u32, phase: i32) -> Result<(), Self::Error> {
        self.actor.provider_resource = resource;
        self.events.push(Event::ProviderAt(resource, phase));
        Ok(())
    }
    fn clear_aim_tracking(&mut self, _: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Tracking);
        Ok(())
    }
    fn body_90(&mut self, _: u32, value: u32) -> Result<(), Self::Error> {
        self.body90 = value;
        self.events.push(Event::Body90(value));
        Ok(())
    }
    fn mark_team(&mut self, _: u32, marker: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Mark(marker));
        Ok(())
    }
    fn acknowledge_team(&mut self, _: u32, marker: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Ack(marker));
        Ok(())
    }
    fn draw_1138(&mut self) -> Result<u32, Self::Error> {
        let draw = *self
            .draws
            .get(self.draw_index)
            .ok_or("unexpected1138 draw")?;
        self.draw_index += 1;
        self.events.push(Event::Draw(draw));
        Ok(draw)
    }
    fn erase(&mut self, mask: DigMask, pixel: [i32; 2]) -> Result<(), Self::Error> {
        self.events.push(Event::Erase(mask, pixel));
        Ok(())
    }
    fn try_position(&mut self, _: u32, position: [i32; 2]) -> Result<bool, Self::Error> {
        let accepted = *self
            .positions
            .get(self.position_index)
            .ok_or("unexpectedfc call")?;
        self.position_index += 1;
        self.events.push(Event::Position(
            position,
            self.actor.collision_mask,
            accepted,
        ));
        if accepted {
            self.actor.position = position;
        }
        Ok(accepted)
    }
    fn position_f8(&mut self, _: u32, position: [i32; 2]) -> Result<bool, Self::Error> {
        self.events
            .push(Event::PositionF8(position, self.f8_answer));
        Ok(self.f8_answer)
    }
    fn entry_18c(&mut self, _: u32, value: u32) -> Result<(), Self::Error> {
        self.entry18c = value;
        self.events.push(Event::Entry18c(value));
        Ok(())
    }
    fn registry_collision(&mut self, _: u32, position: [i32; 2]) -> Result<bool, Self::Error> {
        self.events.push(Event::Query(position));
        Ok(self.collision)
    }
    fn collision_mask(&mut self, _: u32, mask: u32) -> Result<(), Self::Error> {
        self.actor.collision_mask = mask;
        self.events.push(Event::Mask(mask));
        Ok(())
    }
    fn loop_active(&self, _: u32) -> Result<bool, Self::Error> {
        Ok(self.playing)
    }
    fn start_loop(&mut self, _: u32, words: [u32; 4]) -> Result<(), Self::Error> {
        self.playing = true;
        self.events.push(Event::Loop(words));
        Ok(())
    }
    fn loop_volume(&mut self, _: u32, volume: i32) -> Result<(), Self::Error> {
        self.events.push(Event::Volume(volume));
        Ok(())
    }
}
fn drill() -> TerrainToolProfile {
    TerrainToolProfile::initialized(TerrainToolId::PneumaticDrill)
}
fn torch() -> TerrainToolProfile {
    TerrainToolProfile::initialized(TerrainToolId::BlowTorch)
}

#[test]
fn failed_drill_roll_draws_once_but_last_visit_still_observes_sound_and_query_before_idle() {
    let mut world = World::new();
    world.draws = Trace::from([0x50000]);
    let mut state = DigState::new(0);
    assert_eq!(
        visit_digging(&mut world, 0, drill(), &mut state),
        Ok(DigVisit::Stopped)
    );
    assert_eq!(state.remaining_ms, -20);
    assert_eq!(
        world.events,
        [
            Event::Loop([0x10034, 65536, 0, 0]),
            Event::Update,
            Event::Draw(0x50000),
            Event::Query([100 << 16, 208 << 16]),
            Event::Volume(0),
            Event::Enter(0x65)
        ]
    );
}

#[test]
fn successful_drill_erases_before_sign_draw_and_applies_live_contact_before_volume_query() {
    let mut world = World::new();
    world.playing = true;
    world.collision = true;
    world.draws = Trace::from([0, 0x8000, 0, 0x100]);
    let center = [98 << 16, 200 << 16];
    world.candidates.push(ContactCandidate {
        entity: 1,
        category: 9,
        position: center,
        filtered: false,
    });
    let mut state = DigState::new(21);
    assert_eq!(
        visit_digging(&mut world, 0, drill(), &mut state),
        Ok(DigVisit::Continuing)
    );
    assert_eq!(state.remaining_ms, 1);
    assert!(matches!(&world.events[..], [Event::Update, Event::Draw(0),
        Event::Draw(0x8000), Event::Draw(0), Event::Erase(DigMask::Drill, [98, 200]),
        Event::Draw(0x100), Event::Hit(1, ContactHit { kind: 2, origin, .. }),
        Event::Sound(0x35, 3), Event::Query([_, _]), Event::Volume(65536)] if *origin == center));
    assert_eq!(
        world.actor.position,
        [100 << 16, 200 << 16],
        "drilling jitter is not actor movement"
    );
}

#[test]
fn torch_restores_mask_before_ground_probe_and_restores_old_pose_on_falling_stop() {
    let mut world = World::new();
    world.positions = Trace::from([true, true, true]);
    let old = world.actor.position;
    let mut state = DigState::new(5000);
    state.torch_anchor_x = old[0];
    let proposed = [old[0] + 9 * 0xf5c, old[1]];
    assert_eq!(
        visit_digging(&mut world, 0, torch(), &mut state),
        Ok(DigVisit::Stopped)
    );
    assert_eq!(world.actor.position, old);
    assert_eq!(
        state.remaining_ms, 5000,
        "falling stop precedes timer decrement"
    );
    assert_eq!(
        world.events,
        [
            Event::Phase(0xf5c),
            Event::Erase(DigMask::TorchRightFlat, [proposed[0] >> 16, 200]),
            Event::Mask(0x40000),
            Event::Position(proposed, 0x40000, true),
            Event::Mask(0xe46200),
            Event::Position([proposed[0], proposed[1] + (6 << 16)], 0xe46200, true),
            Event::Position(old, 0xe46200, true),
            Event::Enter(0x65)
        ]
    );
    assert_eq!(world.draw_index, 0);
}

#[test]
fn blocked_first_torch_position_stops_after_stamp_and_mask_restore_without_second_probe() {
    let mut world = World::new();
    world.positions = Trace::from([false]);
    let old = world.actor.position;
    let mut state = DigState::new(7);
    state.torch_anchor_x = old[0];
    assert_eq!(
        visit_digging(&mut world, 0, torch(), &mut state),
        Ok(DigVisit::Stopped)
    );
    assert_eq!(world.actor.position, old);
    assert_eq!(world.actor.collision_mask, 0xe46200);
    assert_eq!(state.remaining_ms, 7);
    assert_eq!(world.position_index, 1);
    assert_eq!(world.events.last(), Some(&Event::Enter(0x65)));
}

#[test]
fn supported_torch_decrements_after_positions_and_updates_presentation_only_if_alive() {
    for duration in [0, 20, 21] {
        let mut world = World::new();
        world.positions = Trace::from([true, false]);
        let mut state = DigState::new(duration);
        state.torch_anchor_x = world.actor.position[0];
        assert_eq!(
            visit_digging(&mut world, 0, torch(), &mut state),
            Ok(if duration > 20 {
                DigVisit::Continuing
            } else {
                DigVisit::Stopped
            })
        );
        assert_eq!(state.remaining_ms, duration - 20);
        assert_eq!(
            world.events.last(),
            Some(&if duration > 20 {
                Event::Update
            } else {
                Event::Enter(0x65)
            })
        );
    }
}

#[test]
fn torch_entry_anchors_requested_floor_even_if_registry_rejects_it_and_draws_no_rng() {
    let mut world = World::new();
    world.positions = Trace::from([false]);
    world.actor.position = [(100 << 16) + 17, (200 << 16) + 1];
    let mut state = DigState::default();
    enter_digging(&mut world, 0, torch(), &mut state).unwrap();
    assert_eq!(state.torch_anchor_x, 100 << 16);
    assert_eq!(world.actor.position, [(100 << 16) + 17, (200 << 16) + 1]);
    assert_eq!(
        world.events,
        [
            Event::Enter(0x71),
            Event::Mark(3),
            Event::Ack(5),
            Event::Position([100 << 16, 200 << 16], 0xe46200, false),
            Event::Provider(0x73, true),
            Event::Tracking,
            Event::Body90(1)
        ]
    );
    assert_eq!(world.draw_index, 0);
}

#[test]
fn synchronous_torch_receiver_changes_facing_before_mask_selection_and_position_checks() {
    let mut world = World::new();
    world.positions = Trace::from([true, false]);
    world.facing_after_hit = Some(-1);
    let mut state = DigState::new(21);
    state.torch_anchor_x = world.actor.position[0];
    let proposed = [world.actor.position[0] + 9 * 0xf5c, world.actor.position[1]];
    world.candidates.push(ContactCandidate {
        entity: 1,
        category: 9,
        position: [proposed[0] + (12 << 16), proposed[1]],
        filtered: false,
    });
    assert_eq!(
        visit_digging(&mut world, 0, torch(), &mut state),
        Ok(DigVisit::Continuing)
    );
    let hit = world
        .events
        .iter()
        .position(|event| matches!(event, Event::Hit(1, _)))
        .unwrap();
    let stamp = world
        .events
        .iter()
        .position(|event| {
            *event
                == Event::Erase(
                    DigMask::TorchLeftFlat,
                    [proposed[0] >> 16, proposed[1] >> 16],
                )
        })
        .unwrap();
    let position = world
        .events
        .iter()
        .position(|event| matches!(event, Event::Position(..)))
        .unwrap();
    assert!(hit < stamp && stamp < position);
    assert_eq!(world.actor.facing, -1);
    assert_eq!(world.actor.position, proposed);
    assert_eq!(world.draw_index, 0);
}

#[test]
fn torch_strict_contact_edge_whiffs_but_the_same_visit_still_cuts_and_checks_support() {
    let mut world = World::new();
    world.positions = Trace::from([true, false]);
    let mut state = DigState::new(100);
    state.torch_anchor_x = world.actor.position[0];
    let proposed = [world.actor.position[0] + 9 * 0xf5c, world.actor.position[1]];
    world.candidates.push(ContactCandidate {
        entity: 1,
        category: 9,
        position: [proposed[0] + (24 << 16), proposed[1]],
        filtered: false,
    });
    assert_eq!(
        visit_digging(&mut world, 0, torch(), &mut state),
        Ok(DigVisit::Continuing)
    );
    assert!(
        !world
            .events
            .iter()
            .any(|event| matches!(event, Event::Hit(..) | Event::Sound(..)))
    );
    assert!(world.events.iter().any(|event| *event
        == Event::Erase(
            DigMask::TorchRightFlat,
            [proposed[0] >> 16, proposed[1] >> 16]
        )));
    assert_eq!(world.position_index, 2);
    assert_eq!(state.remaining_ms, 80);
}

#[test]
fn wrong_torch_provider_runs_neither_principal_motion_nor_contact_timer_or_random_work() {
    let mut world = World::new();
    world.actor.provider_resource = 0x70;
    let mut state = DigState::new(5000);
    let before = state;
    assert_eq!(
        visit_digging(&mut world, 0, torch(), &mut state),
        Ok(DigVisit::Continuing)
    );
    assert_eq!(state, before);
    assert!(world.events.is_empty());
    assert_eq!((world.draw_index, world.position_index), (0, 0));
}

mod exit;
mod original_cases;
