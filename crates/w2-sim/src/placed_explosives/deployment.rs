//! Ordinary class2 firing input, not a rope/swing/world generation simulator.
use super::PlacedFamily;
use crate::ground_step::GroundPosition;
use crate::hotseat_match::phase_vector;
use crate::launch_record::{LaunchRecordInput, launch_record_words};

///423490 enters69 directly for class2 without the class1 charging voice draw.
/// Mode1/Mine uses literalccc; mode2/Dynamite scales the actual descriptor74.
pub fn deployment_charge(family: PlacedFamily, fixed_power_percent: i32) -> Option<i32> {
    match family {
        PlacedFamily::Dynamite | PlacedFamily::MingVase => {
            Some(fixed_power_percent.wrapping_shl(16) / 100)
        }
        PlacedFamily::DeployableMine => Some(0xccc),
        PlacedFamily::HolyGrenade => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeploymentInput {
    pub family: PlacedFamily,
    pub position: GroundPosition,
    pub facing: i32,
    pub identity: [u32; 2],
    pub auxiliary: [u32; 2],
    pub fixed_power_percent: i32,
    pub fuse_selector: i32,
    pub bounce_selector: i32,
}

///424090 class2 chooses full anglecccc/13334 by facing and draws no random
/// value.423b70 preserves the actor origin, then uses the existing class2
/// packet scaling. No launch/charging draw from the class1 route is invented.
/// Actual input/turn/rope admission and69 countdown remain with the actor owner.
pub fn deployment_packet(input: DeploymentInput) -> Option<[u32; 11]> {
    let charge = deployment_charge(input.family, input.fixed_power_percent)?;
    let angle = if input.facing < 0 { 0x13334 } else { 0xcccc };
    let mut direction = phase_vector((angle / 2) as u16);
    direction.y = direction.y.wrapping_neg();
    Some(launch_record_words(LaunchRecordInput {
        position: input.position,
        velocity: direction,
        descriptor_class: 2,
        descriptor_subtype: input.family.discriminators()[2],
        descriptor_kind: 0,
        actor_21c: charge,
        identity: input.identity,
        auxiliary: input.auxiliary,
        selector_294: input.bounce_selector,
        selector_290: input.fuse_selector,
    }))
}
