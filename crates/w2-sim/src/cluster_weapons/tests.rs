use super::*;
use crate::ground_step::GroundPosition;
use crate::homing_weapons::MortarChildren;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

const IMPACT: GroundPosition = GroundPosition::new(200 << 16, 100 << 16);
const INCOMING: MotionVelocity = MotionVelocity { x: 0, y: 4 << 16 };
const PARENT: [u32; 11] = [7, 2, 0, 0, 0, 0, 500 << 16, 300 << 16, 0, 60, 5000];

fn fragmentation(count: u8) -> Fragmentation {
    Fragmentation {
        children: MortarChildren {
            count,
            power_percent: 100,
            power_variation_percent: 30,
            angle_degrees: 0,
            spread_degrees: 90,
        },
    }
}

struct Host {
    random: GameRandomStreams,
    packets: [[u32; 11]; 255],
    states_at_construction: [u32; 255],
    visits: usize,
    fail_allocation: u32,
    blocked: u32,
    error: u32,
}

impl Host {
    fn new() -> Self {
        Self {
            random: GameRandomStreams::new(0),
            packets: [[0; 11]; 255],
            states_at_construction: [0; 255],
            visits: 0,
            fail_allocation: 0,
            blocked: 0,
            error: 0,
        }
    }
}

impl FragmentHost for Host {
    type Error = u32;
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, u32>,
    ) -> Result<R, u32> {
        let mut random = self.random;
        let result = consume(&mut random)?;
        self.random = random;
        Ok(result)
    }
    fn construct_child(&mut self, packet: [u32; 11]) -> Result<ChildConstruction, u32> {
        self.packets[self.visits] = packet;
        self.states_at_construction[self.visits] = self.random.states().state_1138;
        self.visits += 1;
        if packet[8] == self.error {
            return Err(packet[8]);
        }
        if packet[8] == self.fail_allocation {
            return Ok(ChildConstruction::AllocationFailed);
        }
        if packet[8] == self.blocked {
            // Actual blast-power leaf, even zero variation, precedes the next
            // fragment's two draws. The real engine also applies its terrain
            // and health effects within this callback.
            self.random.percentage_variation(50, 0);
            return Ok(ChildConstruction::ExplodedAtConstruction);
        }
        Ok(ChildConstruction::Placed)
    }
}

#[test]
fn physical_family_ids_are_distinct_from_scheme_rows_and_shared_class_label() {
    for (id, row, mode, target, remote) in [
        (6, 3, 3, false, RemoteSelector::None),
        (7, 4, 3, false, RemoteSelector::None),
        (8, 6, 2, true, RemoteSelector::None),
        (33, 37, 3, false, RemoteSelector::Detonate),
    ] {
        let family = ClusterFamily::from_physical_id(id).unwrap();
        assert_eq!(family.physical_id(), id);
        assert_eq!(family.scheme_row(), row);
        assert_eq!(family.child_body_mode(), mode);
        assert_eq!(family.needs_world_target(), target);
        assert_eq!(family.remote_selector(), remote);
    }
    for id in [0, 3, 5, 9, 32, 34, 37, 49, 255] {
        assert_eq!(ClusterFamily::from_physical_id(id), None);
    }
}

#[test]
fn allocation_failure_consumes_both_draws_and_preserves_later_ordinals() {
    let mut host = Host::new();
    host.fail_allocation = 2;
    let result = fragmentation(3)
        .emit(PARENT, IMPACT, INCOMING, &mut host)
        .unwrap();
    assert_eq!(
        result,
        FragmentationOutcome {
            placed: 2,
            allocation_failed: 1,
            exploded_at_construction: 0
        }
    );
    assert_eq!(host.visits, 3);
    assert_eq!(
        host.states_at_construction[..3],
        [1_196_435_762, 2_868_466_484, 2_670_642_822]
    );
    for (index, packet) in host.packets[..3].iter().enumerate() {
        assert_eq!(packet[8], index as u32 + 1);
        assert_eq!(packet[..2], PARENT[..2]);
        assert_eq!(packet[6..8], PARENT[6..8]);
        assert_eq!(packet[9..11], PARENT[9..11]);
    }
    assert_eq!(host.random.states().state_30c8, 0);
    assert_eq!(host.random.states().state_113c, 0);
}

#[test]
fn blocked_constructor_finishes_its_blast_before_next_fragment_draws() {
    let mut host = Host::new();
    host.blocked = 1;
    let result = fragmentation(3)
        .emit(PARENT, IMPACT, INCOMING, &mut host)
        .unwrap();
    assert_eq!(result.exploded_at_construction, 1);
    assert_eq!(result.placed, 2);
    // First speed/angle, synchronous variation, second speed/angle, third
    // speed/angle. A batch packet precomputation produces a different trace.
    assert_eq!(
        host.states_at_construction[..3],
        [1_196_435_762, 1_649_599_747, 1_476_291_629]
    );
    let mut uninterrupted = Host::new();
    fragmentation(3)
        .emit(PARENT, IMPACT, INCOMING, &mut uninterrupted)
        .unwrap();
    assert_ne!(host.packets[1], uninterrupted.packets[1]);
    assert_eq!(host.packets[1][8], 2);
}

#[test]
fn host_error_stops_before_later_draws_and_does_not_masquerade_as_allocation_failure() {
    let mut host = Host::new();
    host.error = 2;
    assert_eq!(
        fragmentation(3).emit(PARENT, IMPACT, INCOMING, &mut host),
        Err(2)
    );
    assert_eq!(host.visits, 2);
    assert_eq!(host.random.states().state_1138, 2_868_466_484);
}

#[test]
fn secondary_never_recurses_and_zero_or_max_count_have_bounded_ordered_work() {
    let mut host = Host::new();
    let mut child = PARENT;
    child[8] = 1;
    assert_eq!(
        fragmentation(255)
            .emit(child, IMPACT, INCOMING, &mut host)
            .unwrap(),
        FragmentationOutcome::default()
    );
    assert_eq!(
        fragmentation(0)
            .emit(PARENT, IMPACT, INCOMING, &mut host)
            .unwrap(),
        FragmentationOutcome::default()
    );
    assert_eq!(host.visits, 0);
    assert_eq!(host.random.states().state_1138, 0);
    let result = fragmentation(255)
        .emit(PARENT, IMPACT, INCOMING, &mut host)
        .unwrap();
    assert_eq!(result.placed, 255);
    assert_eq!(host.visits, 255);
    assert_eq!(host.packets[254][8], 255);
}

#[test]
fn remote_rejects_wrong_owner_and_submerged_body_without_consuming_selector_or_rng() {
    for mut selector in [RemoteSelector::Detonate, RemoteSelector::RandomFuse] {
        let original = selector;
        let mut random = GameRandomStreams::new(0);
        for (owner, submerged) in [(8, false), (7, true), (8, true)] {
            assert_eq!(
                accept_remote_event(&mut selector, 7, owner, submerged, &mut random),
                RemoteEffect::Ignored
            );
            assert_eq!(selector, original);
            assert_eq!(random.states(), GameRandomStreams::new(0).states());
        }
    }
}

#[test]
fn super_banana_remote_requests_existing_detonation_without_random_fuse_or_draw() {
    let mut random = GameRandomStreams::new(0);
    let mut selector = ClusterFamily::SuperBanana.remote_selector();
    assert_eq!(
        accept_remote_event(&mut selector, 7, 7, false, &mut random),
        RemoteEffect::RequestDetonation
    );
    assert_eq!(selector, RemoteSelector::Detonate);
    assert_eq!(random.states(), GameRandomStreams::new(0).states());
}

#[test]
fn distinct_random_fuse_selector_is_consumed_once_with_unsigned_low_word_remainder() {
    let mut random = GameRandomStreams::new(0);
    let mut selector = RemoteSelector::RandomFuse;
    assert_eq!(
        accept_remote_event(&mut selector, 7, 7, false, &mut random),
        RemoteEffect::ReplaceFuse { milliseconds: 303 }
    );
    assert_eq!(selector, RemoteSelector::None);
    assert_eq!(random.states().state_1138, 1_013_904_223);
    assert_eq!(
        accept_remote_event(&mut selector, 7, 7, false, &mut random),
        RemoteEffect::Ignored
    );
    assert_eq!(random.next_u32(GameRandomStream::State1138), 1_196_435_762);
    assert_eq!(RemoteSelector::from_word(3), None);
}
