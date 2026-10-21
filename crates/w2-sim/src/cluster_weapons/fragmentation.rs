use crate::ground_step::GroundPosition;
use crate::homing_weapons::MortarChildren;
use crate::motion_step::MotionVelocity;
use crate::random::GameRandomStreams;

/// Actual constructor outcomes. Allocation failure skips only this ordinal;
/// blocked placement has already exploded and destroyed the child on return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildConstruction {
    AllocationFailed,
    Placed,
    ExplodedAtConstruction,
}

/// Adapter to the match's existing transaction and live child registry.
pub trait FragmentHost {
    type Error;

    /// Delegate to the movement owner's existing staged `with_random` method.
    /// No mutable RNG reference needs to escape that transaction service.
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, Self::Error>,
    ) -> Result<R, Self::Error>;

    /// Register a successful child in creation order and complete a blocked
    /// constructor's blast/removal before returning. The callback may consume
    /// the same RNG; its draws precede the next speed/angle pair.
    fn construct_child(&mut self, packet: [u32; 11]) -> Result<ChildConstruction, Self::Error>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FragmentationOutcome {
    pub placed: u16,
    pub allocation_failed: u16,
    pub exploded_at_construction: u16,
}

/// Shared436bb0 producer. Packet generation delegates to the accepted Mortar
/// leaf, preserving its signed wrapping arithmetic, trig and two1138 draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fragmentation {
    pub children: MortarChildren,
}

impl Fragmentation {
    /// Call only after the parent blast/crater has been accepted in the host's
    /// staged terrain. Secondary packets never spawn another cluster. A host
    /// error propagates to the enclosing whole-tick rollback boundary.
    pub fn emit<H: FragmentHost>(
        self,
        parent: [u32; 11],
        impact: GroundPosition,
        incoming: MotionVelocity,
        host: &mut H,
    ) -> Result<FragmentationOutcome, H::Error> {
        let mut outcome = FragmentationOutcome::default();
        if parent[8] != 0 {
            return Ok(outcome);
        }
        // u16 is intentional: ordinal255 must finish without wrapping to0.
        for ordinal in 1..=u16::from(self.children.count) {
            let packet = host.with_random(|random| {
                Ok(self
                    .children
                    .packet(parent, ordinal as u8, impact, incoming, random)
                    .expect("ordinal is bounded by the checked child count"))
            })?;
            match host.construct_child(packet)? {
                ChildConstruction::AllocationFailed => outcome.allocation_failed += 1,
                ChildConstruction::Placed => outcome.placed += 1,
                ChildConstruction::ExplodedAtConstruction => outcome.exploded_at_construction += 1,
            }
        }
        Ok(outcome)
    }
}
