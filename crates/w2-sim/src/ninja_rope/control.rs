use super::{ACTOR_MODE, DISCRIMINATORS, RopeEntryHost, RopeField, RopeWords};

///Actual current actor and selected descriptor at423490's Fire visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeControlWords {
    pub mode_8c: u32,
    pub selected_168: u32,
    pub input_260: u32,
    pub discriminators: [u32; 3],
}

pub trait RopeControlHost {
    type Error;
    fn words(&self) -> Result<RopeControlWords, Self::Error>;
    ///415ed0 for the actual team/worm, only after168/260 guards.
    fn roster_blocked(&mut self) -> Result<bool, Self::Error>;
    ///Only the three numeric stores21c=0,264=1,268=1, in that order.
    fn fire_words(&mut self, values: [u32; 3]) -> Result<(), Self::Error>;
    fn stop_sound(&mut self) -> Result<(), Self::Error>;
    ///Common4194f0 plus the owned421f70 entry, immediate, not queued.
    fn enter(&mut self, mode: u32) -> Result<(), Self::Error>;
}

///The ordinary65/66/67 branch of423490 for physical29. It does NOT increment
///258 or charge, emit the class1 voice, or call the weapon factory at this point.
///The first successful attachment owns the later424 acknowledgement.
pub fn begin_rope_use<H: RopeControlHost>(host: &mut H) -> Result<bool, H::Error> {
    let words = host.words()?;
    if !matches!(words.mode_8c, 0x65..=0x67)
        || words.selected_168 == 0
        || words.input_260 == 0
        || words.discriminators != DISCRIMINATORS
    {
        return Ok(false);
    }
    if host.roster_blocked()? {
        return Ok(false);
    }
    host.fire_words([0, 1, 1])?;
    host.stop_sound()?;
    host.enter(ACTOR_MODE)?;
    Ok(true)
}

///423490 mode72: retain238, request45bf10, reset230 then22c, cue36. Actual
///224!=0 makes the nested setting-reload branch unreachable. Negative228 is
///nonzero; this is not a positive-only stock test. Input260/selected168 are
///not read by this branch and must not be invented by its normal caller.
pub fn repeat_swing_shot<H: RopeEntryHost>(
    words: &mut RopeWords,
    mode: u32,
    host: &mut H,
) -> Result<bool, H::Error> {
    if mode != 0x72 || words.word_224 == 0 || words.word_22c != 0 || words.word_228 == 0 {
        return Ok(false);
    }
    let mut next = *words;
    host.request_turn_busy()?;
    next.word_230 = 0;
    next.word_22c = 1;
    host.publish_word(RopeField::Word230, 0)?;
    host.publish_word(RopeField::Word22c, 1)?;
    host.firing_sound()?;
    *words = next;
    Ok(true)
}

#[cfg(test)]
mod tests;
