//!Crate's one selected contact prefix within the existing physical sweep.
use w2_sim::{
    hotseat_match::{
        BallisticBody, BallisticError, BallisticReport, ProjectileContacts, ProjectileForces,
    },
    motion_step::MotionVelocity,
};

///458620 passes these exact virtual48 arguments before shared414600. The
///audio owner retains/replaces the same body128 handle; this is not a new
///kind-tagged45c000 effect. Both absolute values and their sum wrap at32bits.
pub(super) fn collision_sound(velocity: MotionVelocity) -> [u32; 4] {
    contact_sound(0x4c, velocity)
}

///The shared virtual48 contact prefix of458620 (crate4c), 452320 (mine49),
///40ac30 (oil drum49) and42c1a0 (grave4b): the contact-time velocity, then
///unity frequency and `(|vx|+|vy|)/5` gain, before414600.
pub(in crate::hotseat_match::engine) fn contact_sound(
    cue: u32,
    velocity: MotionVelocity,
) -> [u32; 4] {
    let speed = velocity
        .x
        .wrapping_abs()
        .wrapping_add(velocity.y.wrapping_abs())
        / 5;
    [cue, 65536, speed as u32, 0]
}

pub(in crate::hotseat_match::engine) fn normal_crate_physics<
    C: ProjectileContacts<Error = String>,
>(
    body: &mut BallisticBody,
    forces: ProjectileForces,
    contacts: &mut C,
    mut replace_sound: impl FnMut([u32; 4]) -> Result<(), String>,
) -> Result<BallisticReport, BallisticError<String>> {
    body.advance_physics_with_contact(forces, contacts, |body, contacts, hit, edge| {
        replace_sound(collision_sound(body.velocity))?;
        body.base_contact(hit, edge, contacts);
        Ok(true)
    })
}
