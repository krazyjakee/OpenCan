use super::MobilityWorld;
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobilityDetachOutcome {
    NotHandled,
    Unchanged,
    Detached,
}

///Cached41a9a0/41b41b..438,79 at41b5ac..5db,7a at41b5e0..5fb.
///Route before ordinary Jump's clear104 rejection.405 detaches;406 has no
///79/7a branch. Bungee impulse happens BEFORE common entry releases its tether.
pub fn detach_mobility<W: MobilityWorld>(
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
