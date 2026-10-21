//! Mode4 continuation in the cached complete4363a0 instruction capture.
use super::{AnimalPhase, AnimalState};
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimalContactAction {
    Detonate,
    /// Invoke existing virtualfc accept_position at current(x,y+1pixel).
    /// Clear positions commit; a zero result stops before the shared response.
    ProbeGround,
}

pub const fn animal_contact_action(
    phase: AnimalPhase,
    impact_mask: u32,
    contacted_category: u8,
) -> AnimalContactAction {
    if impact_mask & (1_u32 << (contacted_category & 31)) != 0
        || matches!(phase, AnimalPhase::RetiredFlight)
    {
        AnimalContactAction::Detonate
    } else {
        AnimalContactAction::ProbeGround
    }
}

/// Added to body15c before either early exit. Signed word overflow precedes
/// division toward zero; i32::MIN is not widened or saturated into a magnitude.
pub const fn animal_contact_motion(incoming: MotionVelocity) -> i32 {
    incoming
        .x
        .wrapping_abs()
        .wrapping_add(incoming.y.wrapping_abs())
        / 2
}

impl AnimalState {
    /// Call only after the nonzero accepted-position continuation and shared414600
    /// response. The X local was read immediately BEFORE414600, not after it.
    /// One1138 draw occurs even when its high nibble rejects the facing change.
    pub fn finish_contact(
        &mut self,
        velocity_before_base: MotionVelocity,
        random: &mut GameRandomStreams,
    ) {
        let draw = random.next_u32(GameRandomStream::State1138);
        if draw & 0xf0000000 == 0 {
            self.facing = if velocity_before_base.x < 0 { -1 } else { 1 };
        }
    }
}
