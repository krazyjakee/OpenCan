use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

/// A borrowed observation at an actual actor operation, not retained pose or
/// another physics owner. Constructor198 comes from4061a0's actual registry1c
///accumulation; angle104 is the virtual getter, not the attachment104 flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobilityView {
    pub position: GroundPosition,
    pub mask_7c: u32,
    pub word_13c: u32,
    pub word_140: u32,
    pub word_168: u32,
    pub word_198: i32,
    pub facing_1a0: i32,
    pub angle_104: i32,
    pub mode_8c: u32,
}

/// Operations are synchronous against the existing actor/registry transaction.
/// Virtual names preserve the distinct original attachment/constraint boundaries.
/// C8/D0/D4 must not be replaced with a terrain predicate or absolute bodyY.
/// Retained cells (`rest_1d4`, `spring_1d8`, `clock_180`) belong to the same
/// physical actor's control owner; each access ends before a synchronous world
/// callback so no substate is copied out and written back over callback changes.
pub trait MobilityWorld {
    type Error;

    fn view(&self, source: usize) -> Result<MobilityView, Self::Error>;
    fn waterline(&self) -> i32;
    fn collision_mask(&mut self, source: usize, value: u32) -> Result<(), Self::Error>;
    ///40a940/fc: accepted coordinates commit and clearF4; rejected coordinates
    ///remain unchanged. Preserve the current physical collision/cache owner.
    fn try_position(&mut self, source: usize, target: GroundPosition) -> Result<bool, Self::Error>;
    ///414af0 creates attachment104/anchor108+10c/length110/segments130 in the
    ///shared body owner. False is a gameplay result and may retain an earlier
    ///accepted FC pose; do not turn it into rollback or negate a terrain test.
    fn attach_c8(&mut self, source: usize, target: GroundPosition) -> Result<bool, Self::Error>;
    ///414d20 reads the constraint's length110, not the actor's positionD0.
    fn value_d0(&self, source: usize) -> Result<i32, Self::Error>;
    ///414d30 uses existing polyline/FC collision and adjusts actual velocity
    ///by oldLength/newLength on success. This is not a bodyY setter.
    fn update_d4(&mut self, source: usize, target: i32) -> Result<bool, Self::Error>;
    fn provider_phase(&mut self, source: usize, phase: i32) -> Result<(), Self::Error>;
    fn coefficient_a8(&mut self, source: usize, value: i32) -> Result<(), Self::Error>;
    fn enter(&mut self, source: usize, mode: u32) -> Result<(), Self::Error>;
    fn bank_voice(&mut self, source: usize, cue: u32) -> Result<(), Self::Error>;
    ///Increment258, snapshot actual424090/423b70 packet, deliver424/factory
    ///synchronously, then419480/425 exactly once. No second launch queue.
    fn finish_tool_use(&mut self, source: usize) -> Result<(), Self::Error>;
    fn clear_teleport_slope(&mut self, source: usize) -> Result<(), Self::Error>;
    fn actor_update(&mut self, source: usize) -> Result<(), Self::Error>;
    fn rest_1d4(&self, source: usize) -> Result<i32, Self::Error>;
    fn set_rest_1d4(&mut self, source: usize, value: i32) -> Result<(), Self::Error>;
    fn spring_1d8(&self, source: usize) -> Result<i32, Self::Error>;
    fn set_spring_1d8(&mut self, source: usize, value: i32) -> Result<(), Self::Error>;
    fn clock_180(&self, source: usize) -> Result<i32, Self::Error>;
    fn set_clock_180(&mut self, source: usize, value: i32) -> Result<(), Self::Error>;
    fn input_gate_9d3a(&self, source: usize) -> Result<u8, Self::Error>;
    fn override_ec(&mut self, source: usize) -> Result<u32, Self::Error>;
    fn fall_damage_byte(&self) -> u8;
    fn fall_context_154(&mut self, source: usize, value: u32) -> Result<(), Self::Error>;
    fn detach_impulse_114(
        &mut self,
        source: usize,
        impulse: MotionVelocity,
    ) -> Result<(), Self::Error>;
}
