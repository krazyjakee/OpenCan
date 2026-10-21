use super::MobilityWorld;
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobilityDetachOutcome {
    NotHandled,
    Unchanged,
    Detached,
}

///Actual borrowed Jump405 admission, common154 store and virtual114. Spring
///reads the SAME retained Bungee1d8; no copied tether, retreat or jump scalar.
pub trait MobilityDetachWorld: MobilityWorld {
    fn input_gate_9d3a(&self, source: usize) -> Result<u8, Self::Error>;
    fn override_ec(&mut self, source: usize) -> Result<u32, Self::Error>;
    fn fall_damage_byte(&self) -> u8;
    fn fall_context_154(&mut self, source: usize, value: u32) -> Result<(), Self::Error>;
    fn spring_1d8(&self, source: usize) -> Result<i32, Self::Error>;
    fn detach_impulse_114(
        &mut self,
        source: usize,
        impulse: MotionVelocity,
    ) -> Result<(), Self::Error>;
}

///Cached41a9a0/41b41b..438,79 at41b5ac..5db,7a at41b5e0..5fb.
///Route before ordinary Jump's clear104 rejection.405 detaches;406 has no
///79/7a branch. Bungee impulse happens BEFORE common entry releases its tether.
pub fn detach_mobility<W: MobilityDetachWorld>(
    world: &mut W,
    source: usize,
    tag: u32,
) -> Result<MobilityDetachOutcome, W::Error> {
    if !matches!(tag, 0x405 | 0x406) || !matches!(world.view(source)?.mode_8c, 0x79 | 0x7a) {
        return Ok(MobilityDetachOutcome::NotHandled);
    }
    if tag == 0x406 {
        return Ok(MobilityDetachOutcome::Unchanged);
    }
    if world.input_gate_9d3a(source)? != 0 && world.override_ec(source)? == 0 {
        return Ok(MobilityDetachOutcome::Unchanged);
    }
    let mode = world.view(source)?.mode_8c;
    if !matches!(mode, 0x79 | 0x7a) {
        return Ok(MobilityDetachOutcome::NotHandled);
    }
    let fall = u32::from(world.fall_damage_byte());
    world.fall_context_154(source, fall)?;
    if mode == 0x79 {
        let y = world.spring_1d8(source)?;
        world.detach_impulse_114(source, MotionVelocity { x: 0, y })?;
        world.enter(source, 0x72)?;
    } else {
        world.enter(source, 0x65)?;
    }
    Ok(MobilityDetachOutcome::Detached)
}
