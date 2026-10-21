//! The real prepared movement owner admits the normal match's sparse physical
//! capacity. Its generic core-preview sibling keeps its original smaller bound.
use super::*;
use crate::hotseat_match::MATCH_WORMS;
use crate::worm_movement::MovementSessionError;

fn physical_actor(x: i32, team: u32, worm: u32) -> PreparedControl {
    let template = actor(x, team);
    let mut words = *template.words();
    words.body.contact.landing.entry.word_138 = worm;
    PreparedControl::new(
        PreparedMovement::new(words, resources(), ZERO_CONTEXT, 0x85, 0xdeadbeef, 0),
        *template.common(),
        *template.reconcile(),
    )
}

fn prepare<const N: usize>(
    actors: [Option<PreparedControl>; N],
    random: GameRandomStreams,
) -> Result<PreparedMovementSession<N>, MovementSessionError> {
    new_session(actors, random, 17, (u32::MAX - 1, i32::MAX - 1), (64, 0, 0))
}

fn sparse() -> PreparedMovementSession<MATCH_WORMS> {
    let mut actors = [None; MATCH_WORMS];
    actors[0] = Some(physical_actor(4 * ONE, 1, 1));
    // Test the physical capacity boundary itself. Normal roster admission
    // separately limits the number of actual worms per registered team.
    actors[MATCH_WORMS - 1] = Some(physical_actor(10 * ONE, 6, 8));
    prepare(actors, GameRandomStreams::from_states(RNG)).unwrap()
}

#[test]
fn sparse_sixth_team_last_physical_slot_receives_real_inputs_control_and_canonical_state() {
    let mut owner = sparse();
    assert_eq!(owner.actors().len(), 48);
    assert_eq!(owner.actors().iter().flatten().count(), 2);
    assert!(
        owner.actors()[1..MATCH_WORMS - 1]
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(owner.random(), RNG);
    let commands = [cmd(0, 0x3ff), cmd(MATCH_WORMS - 1, 0x400)];
    let rows = floor_rows();
    let report = owner.tick(floor(&rows), &commands).unwrap();
    assert_eq!((report.actor_visits, report.control_visits), (2, 2));
    assert_eq!(report.tick, TickIndex(17));
    assert_eq!(report.accepted_counter, u32::MAX);
    assert_eq!(report.registry_counter, i32::MAX);
    assert_eq!(owner.next_tick(), TickIndex(18));
    assert_eq!(owner.random(), RNG);
    assert!(
        owner.actors()[1..MATCH_WORMS - 1]
            .iter()
            .all(Option::is_none)
    );
    for (slot, x, team, worm) in [
        (0, 4 * ONE - 0x8000, 1, 1),
        (MATCH_WORMS - 1, 10 * ONE + 0x8000, 6, 8),
    ] {
        let actor = owner.actors()[slot].unwrap();
        let words = actor.words();
        assert_eq!(
            words.body.contact.landing.position,
            GroundPosition { x, y: 4 * ONE }
        );
        assert_eq!(
            (
                words.body.contact.landing.entry.word_134,
                words.body.contact.landing.entry.word_138
            ),
            (team, worm)
        );
    }
    let mut bytes = [0; SESSION_BYTES + (MATCH_WORMS - 3) * 4];
    assert_eq!(owner.canonical_len(), bytes.len());
    assert_eq!(owner.encode_canonical(&mut bytes).unwrap(), bytes.len());
    assert_eq!(&bytes[68..72], &(MATCH_WORMS as u32).to_le_bytes());
}

#[test]
fn excessive_constructor_capacity_rejects_without_changing_inputs() {
    let expected = Some(physical_actor(10 * ONE, 6, 8));
    let mut actors = [None; MATCH_WORMS + 1];
    actors[MATCH_WORMS] = expected;
    let random = GameRandomStreams::from_states(RNG);
    // Extract only the error: retaining or formatting the successful session
    // payload would add another large debug-stack temporary to this boundary.
    assert_eq!(
        prepare(actors, random).err(),
        Some(MovementSessionError::Bounds("physical actor count"))
    );
    // Check every input slot without a second complete physical actor array.
    for (slot, actor) in actors.iter().enumerate() {
        assert_eq!(*actor, if slot == MATCH_WORMS { expected } else { None });
    }
    assert_eq!(random.states(), RNG);
}

#[test]
fn seventeen_physical_slots_are_accepted_with_unchanged_initial_state() {
    // Seventeen is now a legitimate sparse capacity, not the old overflow.
    let random = GameRandomStreams::from_states(RNG);
    let owner = prepare([None; 17], random).unwrap();
    assert_eq!(owner.actors().len(), 17);
    assert!(owner.actors().iter().all(Option::is_none));
    assert_eq!(owner.random(), RNG);
    assert_eq!(owner.next_tick(), TickIndex(17));
}

#[test]
fn outside_physical_input_rejects_without_publishing_state() {
    let mut owner = sparse();
    let before = owner;
    let rows = floor_rows();
    assert_eq!(
        owner.tick(floor(&rows), &[cmd(MATCH_WORMS, 0x400)]),
        Err(MovementSessionError::Bounds("input actor slot"))
    );
    assert_eq!(owner, before);
}

#[test]
fn late_last_slot_failure_rolls_back_earlier_real_control_rng_counters_and_holes() {
    let mut owner = sparse();
    let before = owner;
    let rows = floor_rows();
    let mut visited = [false; MATCH_WORMS];
    let result = owner.tick_actor_stages(
        false,
        floor(&rows),
        &[cmd(0, 0x3ff)],
        |services| {
            services.with_random(|random| {
                random.next_u32(crate::random::GameRandomStream::State1138);
                Ok::<_, MovementSessionError>(())
            })
        },
        |slot, _, _| {
            visited[slot] = true;
            if slot == MATCH_WORMS - 1 {
                Err(MovementSessionError::Bounds(
                    "synthetic last physical receiver failure",
                ))
            } else {
                Ok(false)
            }
        },
        |_, _| {},
    );
    assert_eq!(
        result,
        Err(MovementSessionError::Bounds(
            "synthetic last physical receiver failure"
        ))
    );
    assert!(visited[0] && visited[MATCH_WORMS - 1]);
    assert!(visited[1..MATCH_WORMS - 1].iter().all(|visited| !visited));
    assert_eq!(owner, before);
}
