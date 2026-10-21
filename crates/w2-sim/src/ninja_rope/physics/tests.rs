use super::*;
use crate::test_support::Trace;
use crate::{
    mobility_tools::constraint::{
        ConstraintCoefficients, ConstraintState, constraint_coefficients,
    },
    motion_step::MotionVelocity,
};

struct World {
    state: ConstraintState,
    position: GroundPosition,
    velocity: MotionVelocity,
    angle: u32,
    point_hit: bool,
    body_hit: bool,
    queries: u32,
    points: u32,
}
impl World {
    fn new(count: i32) -> Self {
        let mut state = ConstraintState {
            length_110: 12 * 65536,
            count_114: count,
            ..ConstraintState::default()
        };
        state.segments_130[0].angle_delta_4 = 0x8000;
        Self {
            state,
            position: GroundPosition::new(0, 12 * 65536),
            velocity: MotionVelocity { x: 65536, y: 0 },
            angle: 0,
            point_hit: false,
            body_hit: false,
            queries: 0,
            points: 0,
        }
    }
}
impl ConstraintWorld for World {
    type Error = &'static str;
    fn read(&self, f: F) -> Result<u32, Self::Error> {
        Ok(match f {
            F::Active104 => 1,
            F::AnchorX108 => self.state.anchor_108.x as u32,
            F::AnchorY10c => self.state.anchor_108.y as u32,
            F::Length110 => self.state.length_110 as u32,
            F::Count114 => self.state.count_114 as u32,
            F::VelocityXd8 => self.velocity.x as u32,
            F::VelocityYdc => self.velocity.y as u32,
            F::AngleD4 => self.angle,
        })
    }
    fn write(&mut self, f: F, v: u32) -> Result<(), Self::Error> {
        match f {
            F::Active104 => return Err("unexpected activation write"),
            F::AnchorX108 => self.state.anchor_108.x = v as i32,
            F::AnchorY10c => self.state.anchor_108.y = v as i32,
            F::Length110 => self.state.length_110 = v as i32,
            F::Count114 => self.state.count_114 = v as i32,
            F::VelocityXd8 => self.velocity.x = v as i32,
            F::VelocityYdc => self.velocity.y = v as i32,
            F::AngleD4 => self.angle = v,
        }
        Ok(())
    }
    fn read_segment(&self, i: usize, f: S) -> Result<u32, Self::Error> {
        let row = self.state.segments_130.get(i).ok_or("segment")?;
        Ok(match f {
            S::Word0 => row.word_0,
            S::Angle4 => row.angle_delta_4 as u32,
        })
    }
    fn write_segment(&mut self, i: usize, f: S, v: u32) -> Result<(), Self::Error> {
        let row = self.state.segments_130.get_mut(i).ok_or("segment")?;
        match f {
            S::Word0 => row.word_0 = v,
            S::Angle4 => row.angle_delta_4 = v as i32,
        }
        Ok(())
    }
    fn allocate_segments_130(&mut self) -> Result<(), Self::Error> {
        Err("unexpected allocation")
    }
    fn release_segments_130(&mut self) -> Result<(), Self::Error> {
        Err("unexpected release")
    }
    fn position(&self) -> Result<GroundPosition, Self::Error> {
        Ok(self.position)
    }
    fn try_position_fc(&mut self, _: GroundPosition) -> Result<bool, Self::Error> {
        Err("sweep must not call FC")
    }
    fn coefficients(&self, phase: i32) -> Result<ConstraintCoefficients, Self::Error> {
        Ok(constraint_coefficients(phase))
    }
}
impl RopeSweepWorld for World {
    type Contact = u32;
    fn segment_point(&mut self, _: [i32; 2]) -> Result<bool, Self::Error> {
        self.points += 1;
        Ok(self.point_hit)
    }
    fn sweep_contact(&mut self, _: GroundPosition) -> Result<Option<u32>, Self::Error> {
        self.queries += 1;
        //Synchronous query effects on unrelated live cells must survive.
        self.state.segments_130[255].word_0 = 0xaabbccdd;
        Ok(self.body_hit.then_some(99))
    }
    fn swept_position(&mut self, p: GroundPosition) -> Result<(), Self::Error> {
        self.position = p;
        Ok(())
    }
}

#[test]
fn zero_tangent_stops_without_query_or_position_acceptance() {
    let mut w = World::new(2);
    w.velocity = MotionVelocity { x: 0, y: 65536 };
    let position = w.position;
    let mut remaining = 0x8765;
    assert_eq!(attached_sweep(&mut w, &mut remaining), Ok(None));
    assert_eq!(remaining, 0);
    assert_eq!(w.velocity, MotionVelocity { x: 0, y: 0 });
    assert_eq!(w.position, position);
    assert_eq!((w.points, w.queries), (0, 0));
}

#[test]
fn first_body_contact_keeps_time_and_pose_for_the_shared_receiver() {
    let mut w = World::new(2);
    w.body_hit = true;
    let position = w.position;
    let velocity = w.velocity;
    let mut remaining = 0x8000;
    assert_eq!(attached_sweep(&mut w, &mut remaining), Ok(Some(99)));
    assert_eq!(remaining, 0x8000);
    assert_eq!(w.position, position);
    assert_eq!(w.velocity, velocity);
    assert_eq!(w.state.segments_130[0].angle_delta_4, 0x8000);
    assert_eq!(w.state.segments_130[255].word_0, 0xaabbccdd);
    assert_eq!((w.points, w.queries), (1, 1));
}

#[test]
fn first_corner_collision_publishes_direction_before_any_body_query() {
    let mut w = World::new(2);
    w.point_hit = true;
    let mut remaining = 0x10000;
    let position = w.position;
    assert_eq!(attached_sweep(&mut w, &mut remaining), Ok(None));
    assert_eq!(remaining, 0x10000);
    assert_eq!(w.position, position);
    assert_eq!(w.state.segments_130[0].word_0, u32::MAX);
    assert_eq!((w.points, w.queries), (1, 0));
}

#[test]
fn accepted_steps_rotate_velocity_and_keep_live_query_side_effects() {
    let mut w = World::new(2);
    let mut remaining = 0x10000;
    assert_eq!(attached_sweep(&mut w, &mut remaining), Ok(None));
    assert_eq!(remaining, 0);
    assert_eq!(w.queries, 2);
    let phase = w.state.segments_130[0].angle_delta_4;
    assert!(phase < 0x8000);
    let c = constraint_coefficients(phase);
    assert_eq!(
        w.position,
        GroundPosition::new(
            fixed_mul(12 * 65536, c.sine),
            fixed_mul(12 * 65536, c.cosine).wrapping_neg()
        )
    );
    assert_eq!(
        w.velocity,
        MotionVelocity::new(fixed_mul(-65536, c.cosine), fixed_mul(-65536, c.sine))
    );
    assert_eq!(w.state.segments_130[255].word_0, 0xaabbccdd);
    finish_attached_motion(&mut w, 0).unwrap();
    assert_eq!(w.angle, phase.wrapping_add(0x8000) as u32 & 0xffff);
}

#[test]
fn crossing_a_prior_corner_clears_only_its_live_pair_without_consuming_time() {
    let mut w = World::new(2);
    w.state.segments_130[0].word_0 = 1;
    w.state.segments_130[1].angle_delta_4 = 10;
    let mut remaining = 0xabcd;
    assert_eq!(attached_sweep(&mut w, &mut remaining), Ok(None));
    assert_eq!(remaining, 0xabcd);
    assert_eq!(w.state.segments_130[0].word_0, 0);
    assert_eq!(w.state.segments_130[0].angle_delta_4, 0x8000);
    assert_eq!(w.state.segments_130[1].angle_delta_4, 0);
    assert_eq!((w.points, w.queries), (0, 0));
}

#[test]
fn late_attachment_count257_remains_a_diagnostic_without_buffer_access() {
    let mut w = World::new(257);
    let mut remaining = 0x10000;
    assert_eq!(
        attached_sweep(&mut w, &mut remaining),
        Err(ConstraintError::CountOutsideBuffer(257))
    );
    assert_eq!(w.state.count_114, 257);
    assert_eq!(remaining, 0x10000);
    assert_eq!((w.points, w.queries), (0, 0));
}

struct ContactHost {
    velocity: MotionVelocity,
    latch: u32,
    held: bool,
    events: Trace<u8, 4>,
}
impl ContactHost {
    fn event(&mut self, id: u8) {
        self.events.push(id);
    }
}
impl RopeAttachedContactHost for ContactHost {
    type Error = &'static str;
    type Contact = u32;
    fn base_contact_414630(&mut self, hit: u32) -> Result<(), Self::Error> {
        assert_eq!(hit, 99);
        self.event(1);
        self.velocity = attached_base_velocity(self.velocity, 0x9999);
        Ok(())
    }
    fn current_velocity(&mut self) -> Result<MotionVelocity, Self::Error> {
        self.event(2);
        Ok(self.velocity)
    }
    fn word_2ac(&self) -> Result<u32, Self::Error> {
        Ok(self.latch)
    }
    fn clear_2ac(&mut self) -> Result<(), Self::Error> {
        self.event(4);
        self.latch = 0;
        Ok(())
    }
    fn impulse_114(&mut self, v: MotionVelocity) -> Result<(), Self::Error> {
        self.event(3);
        if !self.held {
            self.velocity.x = self.velocity.x.wrapping_add(v.x);
            self.velocity.y = self.velocity.y.wrapping_add(v.y);
        }
        Ok(())
    }
}

#[test]
fn attached_contact_runs_base_then_postbase_impulse_and_clears_latch_even_when_held() {
    for held in [false, true] {
        let initial = MotionVelocity::new(65536, -32768);
        let base = attached_base_velocity(initial, 0x9999);
        let mut host = ContactHost {
            velocity: initial,
            latch: 9,
            held,
            events: Trace::new(),
        };
        attached_contact(&mut host, 99).unwrap();
        assert_eq!(host.events, [1, 2, 3, 4]);
        assert_eq!(host.latch, 0);
        assert_eq!(
            host.velocity,
            if held {
                base
            } else {
                MotionVelocity::new(base.x.wrapping_add(base.x), base.y.wrapping_add(base.y))
            }
        );
    }
}

#[test]
fn attached_contact_large_postbase_speed_retains_latch_without_impulse() {
    let initial = MotionVelocity { x: 0x200000, y: 0 };
    let mut host = ContactHost {
        velocity: initial,
        latch: 1,
        held: false,
        events: Trace::new(),
    };
    attached_contact(&mut host, 99).unwrap();
    assert_eq!(host.events, [1, 2]);
    assert_eq!(host.latch, 1);
    assert_eq!(host.velocity, attached_base_velocity(initial, 0x9999));
}
