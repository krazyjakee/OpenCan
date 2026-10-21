use crate::ground_step::GroundPosition;
use crate::launch_record::{LaunchRecordInput, launch_record_words};
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeLaunchInput {
    pub position: GroundPosition,
    /// Actual actor2b8, supplied by the normal human direction control.
    pub direction: i32,
    pub target: GroundPosition,
    pub identity: [u32; 2],
    pub fuse_choice: i32,
    pub bounce_choice: i32,
}

///424090's class3 branch and423b70's shared packet. No muzzle displacement,
/// charge scaling, launch jitter or1138 draw occurs in this route.
pub fn strike_launch_packet(input: StrikeLaunchInput) -> [u32; 11] {
    launch_record_words(LaunchRecordInput {
        position: input.position,
        velocity: MotionVelocity::new(input.direction.wrapping_shl(16), 0),
        descriptor_class: 3,
        descriptor_subtype: 0,
        descriptor_kind: 0,
        actor_21c: 0,
        identity: input.identity,
        auxiliary: [input.target.x as u32, input.target.y as u32],
        selector_290: input.fuse_choice,
        selector_294: input.bounce_choice,
    })
}
