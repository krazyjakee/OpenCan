use super::*;
use crate::{
    ground_step::{GroundStep, ground_step},
    world_objects::{CratePointHost, TerrainPoint, crate_terrain_points},
};
struct Flat {
    queries: usize,
    fail: bool,
    mines: bool,
}
impl CratePointHost for Flat {
    type Error = &'static str;
    fn blocked(&mut self, p: GroundPosition) -> Result<bool, Self::Error> {
        self.queries += 1;
        if self.fail {
            Err("geometry")
        } else {
            Ok(p.y >= 65536)
        }
    }
    fn ground(
        &mut self,
        p: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.queries += 1;
        Ok(ground_step(p, delta, limit, |_, y| y >= 65536).unwrap())
    }
    fn nearby_mine(&mut self, _: GroundPosition) -> Result<bool, Self::Error> {
        Ok(self.mines)
    }
}
#[test]
fn actual_point_query_orders_origin_forward_then_reverse_sixteen_visit_samples_without_rng() {
    for direction in [-1, 1] {
        let mut host = Flat {
            queries: 0,
            fail: false,
            mines: false,
        };
        let result = crate_terrain_points(
            &mut host,
            GroundPosition { x: 100 << 16, y: 0 },
            0x65,
            direction,
            696,
            20,
            1000,
            0,
        )
        .unwrap();
        let points = result.points();
        assert_eq!(points.len(), 33);
        assert_eq!(points[0], TerrainPoint { x: 100, y: 0 });
        for n in 0..16 {
            assert_eq!(
                points[n + 1],
                TerrainPoint {
                    x: (100 + direction * (15 + n as i32 * 16)) as i16,
                    y: 0
                }
            );
            assert_eq!(
                points[n + 17],
                TerrainPoint {
                    x: (100 - direction * (15 + n as i32 * 16)) as i16,
                    y: 0
                }
            );
        }
        assert!(host.queries > 512);
    }
}
#[test]
fn mode_support_and_shared_input_gate_preserve_exact_early_point_output() {
    for mode in [0x64, 0x66, 0x68, 0x69, 0x78] {
        let mut host = Flat {
            queries: 0,
            fail: false,
            mines: false,
        };
        assert!(
            crate_terrain_points(
                &mut host,
                GroundPosition { x: 0, y: 0 },
                mode,
                1,
                696,
                20,
                1000,
                0
            )
            .unwrap()
            .points()
            .is_empty()
        );
        assert_eq!(host.queries, 0);
    }
    for mode in [0x65, 0x67] {
        let mut host = Flat {
            queries: 0,
            fail: false,
            mines: false,
        };
        assert_eq!(
            crate_terrain_points(
                &mut host,
                GroundPosition { x: 0, y: 0 },
                mode,
                1,
                696,
                20,
                1000,
                1
            )
            .unwrap()
            .points(),
            [TerrainPoint { x: 0, y: 0 }]
        );
        assert_eq!(host.queries, 1);
    }
    let mut host = Flat {
        queries: 0,
        fail: true,
        mines: false,
    };
    assert!(matches!(
        crate_terrain_points(
            &mut host,
            GroundPosition { x: 0, y: 0 },
            0x65,
            1,
            696,
            20,
            1000,
            0
        ),
        Err("geometry")
    ));
    assert_eq!(host.queries, 1);
}
#[test]
fn ungrounded_actor_returns_no_points_and_does_not_start_path_search() {
    let mut host = Flat {
        queries: 0,
        fail: false,
        mines: false,
    };
    assert!(
        crate_terrain_points(
            &mut host,
            GroundPosition::new(5 << 16, -65536),
            0x65,
            1,
            696,
            20,
            1000,
            0
        )
        .unwrap()
        .points()
        .is_empty()
    );
    assert_eq!(host.queries, 1);
}
