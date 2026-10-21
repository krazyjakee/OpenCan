//! Synthetic entry/principal inputs for the eventual allocated original
//! comparison. This is fixture source, not an original execution receipt.
use super::*;

fn record(
    body: u32,
    profile: TerrainToolProfile,
    mut world: World,
    mut state: DigState,
) -> Trace<i32, 256> {
    let dig = match profile {
        TerrainToolProfile::BlowTorch(dig) | TerrainToolProfile::PneumaticDrill(dig) => dig,
        TerrainToolProfile::Girder => panic!("Girder does not use these actor bodies"),
    };
    assert!(world.draws.len() <= 4 && world.positions.len() <= 3 && world.candidates.len() <= 1);
    let candidate = world
        .candidates
        .first()
        .copied()
        .unwrap_or(ContactCandidate {
            entity: 0,
            category: 0,
            position: [0, 0],
            filtered: false,
        });
    let mut input = Trace::from([
        body as i32,
        profile.id().raw() as i32,
        dig.damage,
        dig.strength,
        dig.angle_degrees,
        dig.duration_ms,
        world.actor.position[0],
        world.actor.position[1],
        world.actor.facing,
        world.actor.aim,
        world.actor.provider_resource as i32,
        world.actor.collision_mask as i32,
        i32::from(world.playing),
        i32::from(world.collision),
        state.remaining_ms,
        state.torch_phase,
        state.torch_whole,
        state.torch_anchor_x,
    ]);
    input.extend((0..4).map(|i| world.draws.get(i).copied().unwrap_or(0) as i32));
    input.push(world.draws.len() as i32);
    input.extend((0..3).map(|i| i32::from(world.positions.get(i).copied().unwrap_or(false))));
    input.extend([
        world.positions.len() as i32,
        candidate.entity as i32,
        i32::from(candidate.category),
        candidate.position[0],
        candidate.position[1],
        i32::from(candidate.filtered),
        i32::from(!world.candidates.is_empty()),
        world.facing_after_hit.unwrap_or(0),
    ]);
    input.extend([
        i32::from(world.f8_answer),
        world.selected_aim as i32,
        world.body90 as i32,
        world.entry18c as i32,
    ]);
    assert_eq!(input.len(), 38);
    let outcome = if matches!(body, 0x421110 | 0x422640) {
        enter_digging(&mut world, 0, profile, &mut state).unwrap();
        2
    } else if body == 0x422a20 {
        exit_torch(&mut world, 0).unwrap();
        3
    } else {
        match visit_digging(&mut world, 0, profile, &mut state).unwrap() {
            DigVisit::Continuing => 0,
            DigVisit::Stopped => 1,
        }
    };
    input.extend([
        state.remaining_ms,
        state.torch_phase,
        state.torch_whole,
        state.torch_anchor_x,
        world.actor.position[0],
        world.actor.position[1],
        world.actor.facing,
        world.actor.provider_resource as i32,
        world.actor.collision_mask as i32,
        i32::from(world.playing),
        world.draw_index as i32,
        world.position_index as i32,
        outcome,
        world.body90 as i32,
        world.entry18c as i32,
    ]);
    input.push(world.events.len() as i32);
    for event in world.events.iter().copied() {
        let mut row = [0; 10];
        match event {
            Event::Update => row[0] = 1,
            Event::Enter(mode) => {
                row[0] = 2;
                row[1] = mode as i32;
            }
            Event::Provider(resource, clear) => {
                row[0] = 3;
                row[1] = resource as i32;
                row[2] = i32::from(clear);
            }
            Event::Phase(phase) => {
                row[0] = 4;
                row[1] = phase;
            }
            Event::Tracking => row[0] = 5,
            Event::Body90(value) => {
                row[0] = 6;
                row[1] = value as i32;
            }
            Event::Mark(marker) => {
                row[0] = 7;
                row[1] = marker as i32;
            }
            Event::Ack(marker) => {
                row[0] = 8;
                row[1] = marker as i32;
            }
            Event::Draw(draw) => {
                row[0] = 9;
                row[1] = draw as i32;
            }
            Event::Erase(mask, position) => {
                row[0] = 10;
                row[1] = mask.context_slot() as i32;
                row[2..4].copy_from_slice(&position);
            }
            Event::Position(position, mask, accepted) => {
                row[0] = 11;
                row[1..3].copy_from_slice(&position);
                row[3] = mask as i32;
                row[4] = i32::from(accepted);
            }
            Event::Query(position) => {
                row[0] = 12;
                row[1..3].copy_from_slice(&position);
            }
            Event::Mask(mask) => {
                row[0] = 13;
                row[1] = mask as i32;
            }
            Event::Loop(words) => {
                row[0] = 14;
                for (out, word) in row[1..5].iter_mut().zip(words) {
                    *out = word as i32;
                }
            }
            Event::Volume(volume) => {
                row[0] = 15;
                row[1] = volume;
            }
            Event::Hit(target, hit) => {
                row[0] = 16;
                row[1] = target as i32;
                row[2..8].copy_from_slice(&hit.words());
            }
            Event::Sound(cue, kind) => {
                row[0] = 17;
                row[1] = cue as i32;
                row[2] = kind as i32;
            }
            Event::Effect(resource) => {
                row[0] = 18;
                row[1] = resource as i32;
            }
            Event::ProviderClear => row[0] = 19,
            Event::ProviderAt(resource, phase) => {
                row[0] = 20;
                row[1] = resource as i32;
                row[2] = phase;
            }
            Event::PositionF8(position, accepted) => {
                row[0] = 21;
                row[1..3].copy_from_slice(&position);
                row[3] = i32::from(accepted);
            }
            Event::Entry18c(value) => {
                row[0] = 22;
                row[1] = value as i32;
            }
        }
        input.extend(row);
    }
    input
}

#[test]
fn original_dig_fixture_covers_entry_exit_fixed_motion_random_and_terminal_contact_order() {
    let mut rows: Trace<Trace<i32, 256>, 82> = Trace::new();
    for facing in [-1, 1] {
        for id in [TerrainToolId::BlowTorch, TerrainToolId::PneumaticDrill] {
            let mut world = World::new();
            world.actor.facing = facing;
            world.actor.position[0] += 17;
            world.actor.position[1] += 1;
            world.positions = Trace::from([false]);
            rows.push(record(
                if id == TerrainToolId::BlowTorch {
                    0x422640
                } else {
                    0x421110
                },
                TerrainToolProfile::initialized(id),
                world,
                DigState::default(),
            ));
        }
        for duration in [0, 20, 21] {
            for success in [false, true] {
                let mut world = World::new();
                world.actor.facing = facing;
                world.collision = true;
                world.draws = if success {
                    Trace::from([0x40000, 0x8000, 0x1234, 0x100])
                } else {
                    Trace::from([0x50000])
                };
                let center = drill_sample(world.actor.position, facing, 0x8000, 0x1234).unwrap();
                world.candidates.push(ContactCandidate {
                    entity: 1,
                    category: 9,
                    position: center,
                    filtered: false,
                });
                rows.push(record(0x421170, drill(), world, DigState::new(duration)));
            }
            for aim in [0x5400, 0x8000, 0xaa00] {
                for route in [
                    Trace::from([false]),
                    Trace::from([true, false]),
                    Trace::from([true, true, true]),
                ] {
                    let mut world = World::new();
                    world.actor.facing = facing;
                    world.actor.aim = aim;
                    world.positions = route;
                    let mut state = DigState::new(duration);
                    state.torch_anchor_x = world.actor.position[0];
                    //A close candidate stays within the strict hit volume for
                    //all three quantized aims and either recovered facing.
                    world.candidates.push(ContactCandidate {
                        entity: 1,
                        category: 9,
                        position: [
                            world.actor.position[0] + facing * (12 << 16),
                            world.actor.position[1],
                        ],
                        filtered: false,
                    });
                    rows.push(record(0x422740, torch(), world, state));
                }
            }
        }
        let mut world = World::new();
        world.actor.facing = facing;
        world.positions = Trace::from([true, false]);
        let mut state = DigState::new(5000);
        state.torch_phase = 0xffff;
        state.torch_anchor_x = 0;
        rows.push(record(0x422740, torch(), world, state));
        let mut world = World::new();
        world.actor.facing = facing;
        world.actor.provider_resource = 0x70;
        rows.push(record(0x422740, torch(), world, DigState::new(5000)));
        for (query, positions) in [
            (false, Trace::new()),
            (true, Trace::from([false])),
            (true, Trace::from([true, false])),
            (true, Trace::from([true, true, false])),
        ] {
            let mut world = World::new();
            world.actor.facing = facing;
            world.actor.position[0] += 17;
            world.actor.position[1] += 51;
            world.actor.aim = 0x8123;
            world.f8_answer = query;
            world.positions = positions;
            world.body90 = 1;
            world.entry18c = 7;
            world.selected_aim = if facing < 0 { 0x90 } else { 0x70 };
            rows.push(record(0x422a20, torch(), world, DigState::new(5000)));
        }
    }
    assert_eq!(rows.len(), 82);
    assert!(rows.iter().any(|row| row[50] == 0));
    assert!(rows.iter().any(|row| row[50] == 1));
    assert!(rows.iter().any(|row| row[50] == 2));
    assert!(rows.iter().any(|row| row[50] == 3));
    for row in rows.iter() {
        assert_eq!(row.len(), 38 + 15 + 1 + row[53] as usize * 10);
    }
}
