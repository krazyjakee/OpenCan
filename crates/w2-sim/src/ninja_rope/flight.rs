use super::{RopeField, RopeWords};
use crate::{
    firearms::{FirearmRay, terrain_distance},
    ground_step::GroundPosition,
    hotseat_match::phase_vector,
    motion_step::MotionVelocity,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeActorView {
    pub position: GroundPosition,
    pub mode_8c: u32,
    pub word_13c: u32,
    pub word_140: u32,
}

///Existing actual actor command cells, sampled when421ec7 reaches its first
///attachment acknowledgment. These are not a second ammunition/turn owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeUseWords {
    pub identity: [u32; 2],
    pub uses_258: u32,
    pub word_25c: u32,
    pub word_264: u32,
    pub word_268: u32,
    pub selected_168: u32,
}

///The actual common geometry/actor services are shared with the mobility
///consumer. These additional immediate boundaries are rope-owned call sites;
///their implementations borrow the one common registry, roster and journal.
pub trait RopeFlightWorld {
    type Error;
    fn view(&self, source: usize) -> Result<RopeActorView, Self::Error>;
    fn try_position(&mut self, source: usize, target: GroundPosition) -> Result<bool, Self::Error>;
    fn attach_c8(&mut self, source: usize, target: GroundPosition) -> Result<bool, Self::Error>;
    fn enter(&mut self, source: usize, mode: u32) -> Result<(), Self::Error>;
    ///Publish to the SAME staged actor at the original store boundary, so
    ///subsequent immediate callbacks observe the new22c/228/224 values.
    fn publish_word(
        &mut self,
        source: usize,
        field: RopeField,
        value: i32,
    ) -> Result<(), Self::Error>;
    fn current_word(&self, source: usize, field: RopeField) -> Result<i32, Self::Error>;
    fn velocity(&self, source: usize) -> Result<MotionVelocity, Self::Error>;
    fn terrain_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error>;
    fn sound(&mut self, source: usize, cue: u32) -> Result<(), Self::Error>;
    fn roster_415f80(&mut self, source: usize, value: u32) -> Result<(), Self::Error>;
    fn roster_415f00(&mut self, source: usize, value: u32) -> Result<(), Self::Error>;
    fn use_words(&self, source: usize) -> Result<RopeUseWords, Self::Error>;
    fn uses_258(&mut self, source: usize, count: u32) -> Result<(), Self::Error>;
    fn command_424(&mut self, source: usize, words: [u32; 8]) -> Result<(), Self::Error>;
    fn reset_419480(&mut self, source: usize) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeFlightOutcome {
    Inactive,
    Cancelled,
    Extending,
    Blocked,
    Attached,
}

///421c90 after424330, before425520 and the principal switch. The caller's
///outer transaction stages common geometry, provider, roster and requests as
///well as these operation words. No physical integration or RNG occurs here.
pub fn advance_flying_head<W: RopeFlightWorld>(
    world: &mut W,
    source: usize,
    words: &mut RopeWords,
) -> Result<RopeFlightOutcome, W::Error> {
    if words.word_22c == 0 {
        return Ok(RopeFlightOutcome::Inactive);
    }
    let mut next = *words;
    let velocity = world.velocity(source)?;
    let actor = world.view(source)?;
    //Exact421f50 five-pointer table and twelve-byte421f64 mode remap.
    if !matches!(actor.mode_8c, 0x70 | 0x72 | 0x75 | 0x76 | 0x77 | 0x7b)
        && (actor.word_13c == 0 || actor.word_140 != 0 || velocity.y.wrapping_abs() >= 0x80000)
    {
        next.word_22c = 0;
        world.publish_word(source, RopeField::Word22c, 0)?;
        *words = next;
        return Ok(RopeFlightOutcome::Cancelled);
    }
    next.word_230 = next.word_230.wrapping_add(20);
    world.publish_word(source, RopeField::Word230, next.word_230)?;
    if next.word_234 <= next.word_230 {
        next.word_22c = 0;
        world.publish_word(source, RopeField::Word22c, 0)?;
        *words = next;
        return Ok(RopeFlightOutcome::Cancelled);
    }
    let origin = world.view(source)?.position;
    //Existing exact42c6f0 sine /42c6d0 positive cosine; no host trig.
    let mut direction = phase_vector(next.word_238 as u16);
    direction.y = direction.y.wrapping_neg();
    //Reuse the accepted53 original4175c0 sampler. Its artificial firearm
    //mask gate is satisfied here because421c90 always requests terrain.
    let ray = FirearmRay {
        origin,
        direction,
        range_pixels: next.word_230,
        collision_mask: 0x40000,
    };
    let Some(distance) = terrain_distance(ray, |x, y| world.terrain_solid(x, y))? else {
        *words = next;
        return Ok(RopeFlightOutcome::Extending);
    };
    next.word_22c = 0;
    world.publish_word(source, RopeField::Word22c, 0)?;
    let target = GroundPosition::new(
        origin.x.wrapping_add(direction.x.wrapping_mul(distance)),
        origin.y.wrapping_add(direction.y.wrapping_mul(distance)),
    );
    world.sound(source, 0x37)?;
    for dy in [-65536_i32, 0, 65536] {
        for dx in [-65536_i32, 0, 65536] {
            //The first return is deliberately ignored. Both operations use
            //the SAME current common physical collision/cache owner.
            world.try_position(
                source,
                GroundPosition::new(origin.x.wrapping_add(dx), origin.y.wrapping_add(dy)),
            )?;
            //At421e23, two pushed arguments move the saved C8 pointer from
            //stack+2c to+34. This is ATTACHMENT, not a second FC pose setter.
            if world.attach_c8(source, target)? {
                world.roster_415f80(source, 1)?;
                next.word_228 = world.current_word(source, RopeField::Word228)?;
                if next.word_228 > 0 {
                    next.word_228 = next.word_228.wrapping_sub(1);
                    world.publish_word(source, RopeField::Word228, next.word_228)?;
                }
                world.roster_415f00(source, 0)?;
                world.enter(source, 0x78)?;
                next.word_224 = world.current_word(source, RopeField::Word224)?;
                if next.word_224 == 0 {
                    let usage = world.use_words(source)?;
                    let count = usage.uses_258.wrapping_add(1);
                    world.uses_258(source, count)?;
                    world.command_424(
                        source,
                        [
                            usage.identity[0],
                            usage.identity[1],
                            count,
                            usage.word_25c,
                            usage.word_264,
                            usage.word_268,
                            0,
                            usage.selected_168,
                        ],
                    )?;
                    world.reset_419480(source)?;
                }
                next.word_224 = 1;
                world.publish_word(source, RopeField::Word224, 1)?;
                *words = next;
                return Ok(RopeFlightOutcome::Attached);
            }
        }
    }
    //At421e58 stack+2c is saved FC at+24 plus the two pushed arguments.
    //Restore through FC; false can retain prior C8 partial common writes.
    let _ = world.try_position(source, origin)?;
    *words = next;
    Ok(RopeFlightOutcome::Blocked)
}

#[cfg(test)]
mod shared_constraint;
#[cfg(test)]
mod tests;
