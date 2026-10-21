//!Combined consumers of the single shared kernel; synthetic common FC only.
//!Actual normal PreparedControl/registry installation remains Root's batch.
use super::*;
use crate::mobility_tools::constraint::ConstraintError;
use crate::test_support::Trace;
use crate::{
    mobility_tools::constraint::{
        ConstraintCoefficients, ConstraintField, ConstraintSegmentField, ConstraintState,
        ConstraintWorld, attach_constraint, constraint_coefficients, constraint_length,
        release_constraint, resize_constraint,
    },
    ninja_rope::{HangInputs, HangSteeringWorld, control_hang},
};

#[derive(Debug, PartialEq, Eq)]
enum Error {
    Host(&'static str),
    Phase(i32),
    Count(i32),
    Segment(i32),
    Divide(crate::fixed_word::FixedDivError),
}
impl From<&'static str> for Error {
    fn from(value: &'static str) -> Self {
        Self::Host(value)
    }
}
fn constraint_error(error: ConstraintError<Error>) -> Error {
    match error {
        ConstraintError::World(error) => error,
        ConstraintError::CountOutsideBuffer(value) => Error::Count(value),
        ConstraintError::SegmentOutsideBuffer(value) => Error::Segment(value),
        ConstraintError::FixedDivision(error) => Error::Divide(error),
    }
}

struct World {
    position: GroundPosition,
    velocity: MotionVelocity,
    mode: u32,
    active_104: u32,
    angle_d4: u32,
    buffer_130: bool,
    constraint: ConstraintState,
    words: RopeWords,
    inputs: HangInputs,
    flag_2ac: u32,
    input_writes: usize,
    positions: Trace<GroundPosition, 64>,
    uses: u32,
    commands: Trace<[u32; 8], 4>,
    unavailable_phase: Option<i32>,
}

impl World {
    fn new() -> Self {
        let mut constraint = ConstraintState::default();
        constraint.segments_130[255].word_0 = 0xdead_beef;
        constraint.segments_130[255].angle_delta_4 = -5678;
        Self {
            position: GroundPosition::new(3 << 16, 10 << 16),
            velocity: MotionVelocity { x: 0, y: 0 },
            mode: 0x70,
            active_104: 0,
            angle_d4: 0,
            buffer_130: false,
            constraint,
            words: RopeWords {
                word_22c: 1,
                word_228: 3,
                ..RopeWords::new()
            },
            inputs: HangInputs::default(),
            flag_2ac: 0,
            input_writes: 0,
            positions: Trace::new(),
            uses: u32::MAX,
            commands: Trace::new(),
            unavailable_phase: None,
        }
    }
    fn prefix(&mut self) -> Result<RopeFlightOutcome, Error> {
        let mut projection = self.words;
        //No projection writeback: immediate shared callbacks own live cells.
        advance_flying_head(self, 0, &mut projection)
    }
}

impl ConstraintWorld for World {
    type Error = Error;
    fn read(&self, field: ConstraintField) -> Result<u32, Error> {
        Ok(match field {
            ConstraintField::Active104 => self.active_104,
            ConstraintField::AnchorX108 => self.constraint.anchor_108.x as u32,
            ConstraintField::AnchorY10c => self.constraint.anchor_108.y as u32,
            ConstraintField::Length110 => self.constraint.length_110 as u32,
            ConstraintField::Count114 => self.constraint.count_114 as u32,
            ConstraintField::VelocityXd8 => self.velocity.x as u32,
            ConstraintField::VelocityYdc => self.velocity.y as u32,
            ConstraintField::AngleD4 => self.angle_d4,
        })
    }
    fn write(&mut self, field: ConstraintField, value: u32) -> Result<(), Error> {
        match field {
            ConstraintField::Active104 => self.active_104 = value,
            ConstraintField::AnchorX108 => self.constraint.anchor_108.x = value as i32,
            ConstraintField::AnchorY10c => self.constraint.anchor_108.y = value as i32,
            ConstraintField::Length110 => self.constraint.length_110 = value as i32,
            //A late source count257 is a scalar store, not backend rejection.
            ConstraintField::Count114 => self.constraint.count_114 = value as i32,
            ConstraintField::VelocityXd8 => self.velocity.x = value as i32,
            ConstraintField::VelocityYdc => self.velocity.y = value as i32,
            ConstraintField::AngleD4 => self.angle_d4 = value,
        }
        Ok(())
    }
    fn read_segment(&self, index: usize, field: ConstraintSegmentField) -> Result<u32, Error> {
        let segment = self
            .constraint
            .segments_130
            .get(index)
            .ok_or("segment outside shared buffer")?;
        Ok(match field {
            ConstraintSegmentField::Word0 => segment.word_0,
            ConstraintSegmentField::Angle4 => segment.angle_delta_4 as u32,
        })
    }
    fn write_segment(
        &mut self,
        index: usize,
        field: ConstraintSegmentField,
        value: u32,
    ) -> Result<(), Error> {
        let segment = self
            .constraint
            .segments_130
            .get_mut(index)
            .ok_or("segment outside shared buffer")?;
        match field {
            ConstraintSegmentField::Word0 => segment.word_0 = value,
            ConstraintSegmentField::Angle4 => segment.angle_delta_4 = value as i32,
        }
        Ok(())
    }
    fn allocate_segments_130(&mut self) -> Result<(), Error> {
        self.buffer_130 = true;
        Ok(())
    }
    fn release_segments_130(&mut self) -> Result<(), Error> {
        self.buffer_130 = false;
        Ok(())
    }
    fn position(&self) -> Result<GroundPosition, Error> {
        Ok(self.position)
    }
    fn try_position_fc(&mut self, target: GroundPosition) -> Result<bool, Error> {
        self.positions.push(target);
        //Synthetic one-pixel vertical corridor: the first outer corner FC
        //fails, but the shared C8 reconstruction can accept the actual pose.
        let clear = target.x == 3 << 16 && (0..30 << 16).contains(&target.y);
        if clear {
            self.position = target;
        }
        Ok(clear)
    }
    fn coefficients(&self, phase: i32) -> Result<ConstraintCoefficients, Error> {
        if self.unavailable_phase == Some(phase) {
            return Err(Error::Phase(phase));
        }
        Ok(constraint_coefficients(phase))
    }
}

impl RopeFlightWorld for World {
    type Error = Error;
    fn view(&self, _: usize) -> Result<RopeActorView, Error> {
        Ok(RopeActorView {
            position: self.position,
            mode_8c: self.mode,
            word_13c: 0,
            word_140: 0,
        })
    }
    fn velocity(&self, _: usize) -> Result<MotionVelocity, Error> {
        Ok(self.velocity)
    }
    fn terrain_solid(&mut self, _: i32, y: i32) -> Result<bool, Error> {
        Ok(y >= 30)
    }
    fn try_position(&mut self, _: usize, target: GroundPosition) -> Result<bool, Error> {
        ConstraintWorld::try_position_fc(self, target)
    }
    fn attach_c8(&mut self, _: usize, target: GroundPosition) -> Result<bool, Error> {
        attach_constraint(self, target).map_err(constraint_error)
    }
    fn publish_word(&mut self, _: usize, field: RopeField, value: i32) -> Result<(), Error> {
        match field {
            RopeField::Word224 => self.words.word_224 = value,
            RopeField::Word228 => self.words.word_228 = value,
            RopeField::Word22c => self.words.word_22c = value,
            RopeField::Word230 => self.words.word_230 = value,
            RopeField::Word238 => self.words.word_238 = value,
            RopeField::Word23c => self.words.word_23c = value,
        }
        Ok(())
    }
    fn current_word(&self, _: usize, field: RopeField) -> Result<i32, Error> {
        match field {
            RopeField::Word224 => Ok(self.words.word_224),
            RopeField::Word228 => Ok(self.words.word_228),
            _ => Err(Error::Host("unexpected live rope projection")),
        }
    }
    fn enter(&mut self, _: usize, mode: u32) -> Result<(), Error> {
        self.mode = mode;
        Ok(())
    }
    fn sound(&mut self, _: usize, _: u32) -> Result<(), Error> {
        Ok(())
    }
    fn roster_415f80(&mut self, _: usize, _: u32) -> Result<(), Error> {
        Ok(())
    }
    fn roster_415f00(&mut self, _: usize, _: u32) -> Result<(), Error> {
        Ok(())
    }
    fn use_words(&self, _: usize) -> Result<RopeUseWords, Error> {
        Ok(RopeUseWords {
            identity: [1, 2],
            uses_258: self.uses,
            word_25c: 0,
            word_264: 1,
            word_268: 1,
            selected_168: 29,
        })
    }
    fn uses_258(&mut self, _: usize, value: u32) -> Result<(), Error> {
        self.uses = value;
        Ok(())
    }
    fn command_424(&mut self, _: usize, packet: [u32; 8]) -> Result<(), Error> {
        self.commands.push(packet);
        Ok(())
    }
    fn reset_419480(&mut self, _: usize) -> Result<(), Error> {
        Ok(())
    }
}

impl HangSteeringWorld for World {
    type Error = Error;
    fn velocity_60(&mut self) -> Result<MotionVelocity, Error> {
        Ok(self.velocity)
    }
    fn mode(&self) -> Result<u32, Error> {
        Ok(self.mode)
    }
    fn inputs(&self) -> Result<HangInputs, Error> {
        Ok(self.inputs)
    }
    fn write_inputs(&mut self, value: HangInputs) -> Result<(), Error> {
        self.inputs = value;
        self.input_writes += 1;
        Ok(())
    }
    fn impulse_114(&mut self, x: i32, y: i32, _: u32) -> Result<(), Error> {
        self.velocity.x = self.velocity.x.wrapping_add(x);
        self.velocity.y = self.velocity.y.wrapping_add(y);
        Ok(())
    }
    fn word_2ac(&mut self, value: u32) -> Result<(), Error> {
        self.flag_2ac = value;
        Ok(())
    }
    fn limit_234(&self) -> Result<i32, Error> {
        Ok(self.words.word_234)
    }
    fn value_d0(&mut self) -> Result<i32, Error> {
        constraint_length(self)
    }
    fn update_d4(&mut self, value: i32) -> Result<bool, Error> {
        resize_constraint(self, value).map_err(constraint_error)
    }
    fn value_1d8(&self) -> Result<i32, Error> {
        Err(Error::Host("rope78 must not read a copied79 spring"))
    }
    fn update_1d8(&mut self, _: i32) -> Result<(), Error> {
        Err(Error::Host("rope78 must not write a copied79 spring"))
    }
}

#[test]
fn rope_prefix_attaches_through_the_same_live_constraint_after_rejected_outer_corner_fc() {
    let mut world = World::new();
    assert_eq!(world.prefix().unwrap(), RopeFlightOutcome::Extending);
    assert_eq!(world.prefix().unwrap(), RopeFlightOutcome::Attached);
    assert_eq!(
        world.positions,
        [
            GroundPosition::new(2 << 16, 9 << 16),
            GroundPosition::new(3 << 16, 10 << 16)
        ]
    );
    assert_eq!(
        (world.active_104, world.buffer_130, world.mode),
        (1, true, 0x78)
    );
    assert_eq!(
        world.constraint.anchor_108,
        GroundPosition::new(3 << 16, 30 << 16)
    );
    assert_eq!(
        (
            world.constraint.length_110,
            world.constraint.count_114,
            world.angle_d4
        ),
        (20 << 16, 3, 0x8000)
    );
    assert_eq!(
        (
            world.words.word_224,
            world.words.word_228,
            world.words.word_22c
        ),
        (1, 2, 0)
    );
    assert_eq!(world.commands, [[1, 2, 0, 0, 1, 1, 0, 29]]);
    assert_eq!(
        world.constraint.segments_130[255].word_0, 0xdead_beef,
        "only the live prefix is zeroed"
    );
}

#[test]
fn rope_reel_uses_shared_d0_d4_velocity_ratio_and_release_retains_numeric_cells() {
    let mut world = World::new();
    world.prefix().unwrap();
    world.prefix().unwrap();
    world.velocity = MotionVelocity::new(2 << 16, -0x10000);
    world.inputs = HangInputs([1, 0, 0, 0]);
    assert!(control_hang(&mut world).unwrap());
    assert_eq!(constraint_length(&world).unwrap(), 16 << 16);
    assert_eq!(world.position, GroundPosition::new(3 << 16, 14 << 16));
    assert_eq!(world.velocity, MotionVelocity::new(0x28000, -0x14000));
    assert_eq!(
        (world.inputs, world.input_writes),
        (HangInputs::default(), 1)
    );
    let retained = world.constraint;
    release_constraint(&mut world).unwrap();
    assert_eq!((world.active_104, world.buffer_130), (0, false));
    assert_eq!(
        world.constraint, retained,
        "CC does not reset anchor/length/count or inline words"
    );
}

#[test]
fn coefficient_callback_failure_propagates_through_rope_input_without_collision_false() {
    let mut world = World::new();
    world.prefix().unwrap();
    world.prefix().unwrap();
    world.constraint.segments_130[0].angle_delta_4 = 0x10000;
    world.unavailable_phase = Some(0x10000);
    world.inputs = HangInputs([1, 0, 0, 0]);
    world.positions.clear();
    let error = control_hang(&mut world).unwrap_err();
    assert_eq!(
        error,
        Error::Phase(65536),
        "retain the exact full-signed coefficient callback diagnostic"
    );
    assert!(
        world.positions.is_empty(),
        "unavailable coefficients must not become an accepted geometry request"
    );
    assert_eq!(world.constraint.length_110, 20 << 16);
    assert_eq!(
        world.inputs,
        HangInputs([1, 0, 0, 0]),
        "the outer transaction owns error rollback, not an invented success clear"
    );
}
