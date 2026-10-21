//! Direct423060, after the attached-input owner's single45bee0.
use super::AttachedFireWords;
use crate::{
    ground_step::GroundPosition, hotseat_match::normalize_vector, motion_step::MotionVelocity,
};

///Original scalar stores, in their source order; no stale whole-word writeback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class1ThrowField {
    AimLock23c,
    Word264,
    Uses258,
    Word268,
    Charge21c,
}

///Borrow the actual selected descriptor, actor velocity/position and immediate
///factory. Geometry and common stores remain with the one normal owner.
pub trait Class1ThrowHost {
    type Error;
    fn words(&self) -> Result<AttachedFireWords, Self::Error>;
    fn write_word(&mut self, field: Class1ThrowField, value: u32) -> Result<(), Self::Error>;
    fn velocity_60(&mut self) -> Result<MotionVelocity, Self::Error>;
    fn position_5c(&mut self) -> Result<GroundPosition, Self::Error>;
    fn descriptor_kind(&self) -> Result<u32, Self::Error>;
    ///Actual423b70 incoming four words; construct/dispatch immediately using
    ///the existing selected descriptor and common launch-record consumer.
    fn dispatch(
        &mut self,
        position: GroundPosition,
        direction: MotionVelocity,
    ) -> Result<(), Self::Error>;
    fn reset_419480(&mut self) -> Result<(), Self::Error>;
}

///Full300-byte423060 body. Recheck168/260 and exact class1/mode2 AFTER the
///outer stop. Charge is signed length/24 with no cap, then values below28f
///replace only direction with(0,10000). Kind3/7 adds direction*14 to the
///current origin. No charging/launch-angle random draw or common mode entry.
pub fn throw_attached_class1<H: Class1ThrowHost>(host: &mut H) -> Result<bool, H::Error> {
    let words = host.words()?;
    if words.selected_168 == 0 || words.input_260 == 0 || !matches!(words.discriminators, [1, _, 2])
    {
        return Ok(false);
    }
    host.write_word(Class1ThrowField::AimLock23c, 0)?;
    host.write_word(Class1ThrowField::Word264, 1)?;
    host.write_word(Class1ThrowField::Uses258, words.uses_258.wrapping_add(1))?;
    host.write_word(Class1ThrowField::Word268, 1)?;
    let vector = normalize_vector(host.velocity_60()?);
    //For zero speed the length is zero and the following threshold replaces
    //both direction cells; no invalid normalized direction reaches the owner.
    let magnitude = vector.map_or(0, |vector| vector.magnitude as i32);
    let charge = magnitude / 24;
    host.write_word(Class1ThrowField::Charge21c, charge as u32)?;
    let direction = if charge < 0x28f {
        MotionVelocity { x: 0, y: 0x10000 }
    } else {
        vector
            .expect("a nonzero signed charge requires a nonzero vector")
            .direction
    };
    let mut position = host.position_5c()?;
    if matches!(host.descriptor_kind()?, 3 | 7) {
        position.x = position.x.wrapping_add(direction.x.wrapping_mul(14));
        position.y = position.y.wrapping_add(direction.y.wrapping_mul(14));
    }
    host.dispatch(position, direction)?;
    host.reset_419480()?;
    Ok(true)
}

#[cfg(test)]
mod tests;
