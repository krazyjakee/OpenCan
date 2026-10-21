use super::*;
use crate::hotseat_match::{PlacementPool, RosterInput};
use crate::terrain::{MaskLayout, MonoMask};
use crate::test_support::{ZERO_CONTEXT, cmd, pixel_mask};
use crate::worm_movement::MovementResourceRecord;

fn profile() -> SpawnProfile {
    let records = [0x28, 0x2b, 0x25].map(|resource| MovementResourceRecord {
        resource,
        rate: 65536,
        loop_word: 1,
        divisor: 15,
    });
    SpawnProfile {
        resources: MovementResources::new(&records).unwrap(),
        friction_byte: 25,
        environment: MovementEnvironment {
            waterline: 696,
            force_x: 0,
            force_y: 0x3d70,
            context: 18,
        },
        control: ZERO_CONTEXT,
    }
}
fn roster() -> (Roster, GameRandomStreams) {
    let mut random = GameRandomStreams::new(7);
    let mut pool = PlacementPool::new(&[(4 << 16) | 2, (20 << 16) | 2]).unwrap();
    let mut health = [[100; 8]; 2];
    health[1][0] = 25;
    let roster = Roster::initialize(
        RosterInput {
            counts: [1, 1],
            health,
        },
        &mut pool,
        &mut random,
    )
    .unwrap();
    (roster, random)
}
fn terrain(rows: &[u8]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 32).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}

#[test]
fn source_keys_settle_above_ground_and_initialize_real_movement_health_provider_and_rng() {
    let (roster, random) = roster();
    let mut rows = [0; 128];
    rows[40..].fill(0xff);
    let geometry = terrain(&rows);
    let mut session = initialize_movement(&roster, random, geometry, profile()).unwrap();
    assert_eq!(session.random(), random.states());
    for (slot, hp, resource) in [(0, 100, 0x28), (8, 25, 0x2b)] {
        let actor = session.actors()[slot].unwrap();
        assert_eq!(actor.words().body.contact.landing.position.y, 9 << 16);
        assert_eq!(actor.words().body.contact.landing.entry.word_8c, 0x65);
        assert_eq!(actor.health().unwrap().current, hp);
        assert_eq!(actor.health().unwrap().pending, 0);
        assert_eq!(actor.words().provider.current.resource_8, resource);
    }
    assert!(session.actors()[1..8].iter().all(Option::is_none));
    let before = session.actors()[0]
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;
    session.tick(geometry, &[cmd(0, 0x400)]).unwrap();
    let actor = session.actors()[0].unwrap();
    assert_eq!(
        actor.words().body.contact.landing.position.x,
        before.x + 32768
    );
    assert_eq!(actor.words().body.contact.landing.position.y, before.y);
    assert_eq!(actor.words().provider.current.resource_8, 0x25);
    assert_eq!(
        session.actors()[8]
            .unwrap()
            .words()
            .provider
            .current
            .resource_8,
        0x2b
    );
}

#[test]
fn invalid_initial_footprint_or_unloaded_breath_sprite_never_constructs_a_partial_session() {
    let (roster, random) = roster();
    let rows = [0xff; 128];
    assert!(matches!(
        initialize_movement(&roster, random, terrain(&rows), profile()),
        Err(SpawnError::BlockedPlacement(0))
    ));
    let mut profile = profile();
    profile.resources = MovementResources::new(&[]).unwrap();
    assert_eq!(
        initialize_movement(&roster, random, terrain(&[0; 128]), profile),
        Err(SpawnError::Resource)
    );
}

#[test]
fn six_team_eighteen_worm_spawn_binds_every_sparse_actor_and_observed_health() {
    let mut random = GameRandomStreams::new(7);
    let keys = core::array::from_fn::<_, 18, _>(|index| ((index as u32 + 2) << 16) | 2);
    let mut health = [[100; 8]; 6];
    health[5][2] = 25;
    let roster = Roster::initialize(
        RosterInput {
            counts: [3; 6],
            health,
        },
        &mut PlacementPool::new(&keys).unwrap(),
        &mut random,
    )
    .unwrap();
    let mut rows = [0; 128];
    rows[40..].fill(0xff);
    let session = initialize_movement(&roster, random, terrain(&rows), profile()).unwrap();
    assert_eq!(session.actors().len(), 48);
    assert_eq!(session.actors().iter().flatten().count(), 18);
    assert_eq!(session.random(), random.states());
    for (team, team_health) in health.iter().enumerate() {
        for (worm, worm_health) in team_health.iter().enumerate() {
            let actor = session.actors()[team * 8 + worm];
            if worm >= 3 {
                assert_eq!(actor, None);
                continue;
            }
            let actor = actor.unwrap();
            let entry = actor.words().body.contact.landing.entry;
            assert_eq!(
                (entry.word_134, entry.word_138),
                (team as u32 + 1, worm as u32 + 1)
            );
            assert_eq!(actor.words().body.contact.landing.position.y, 9 << 16);
            assert_eq!(actor.health().unwrap().current, i32::from(*worm_health));
        }
    }
    let observed = Roster::observe(session.actors(), roster.counts());
    assert_eq!(observed.team_count(), 6);
    assert_eq!(observed.team_health(6), 225);
    assert_eq!(observed.next_living_worm(6, 3), Some(1));
    assert_eq!(observed.worms()[42].unwrap().health, 25);
}
