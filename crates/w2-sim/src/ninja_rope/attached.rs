///Actual selected descriptor and actor cells read by422ef0. Selection is a
///current raw control word, not the rope's identity or a retained family ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachedFireWords {
    pub selected_168: u32,
    pub input_260: u32,
    pub discriminators: [u32; 3],
    pub uses_258: u32,
    pub aim_lock_23c: u32,
    pub charge_21c: i32,
    pub word_264: u32,
    pub word_268: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachedFireOutcome {
    Ignored,
    ThrownClass1,
    DeployedClass2,
    DispatchedClass3,
    UsedClass4,
}

///Immediate borrowed family consumers and common raw stores. The actual normal
///adapter delegates423190 to the owned55 child; the remaining family entrypoints
///retain their current owners. No branch moves to a common deferred work queue.
pub trait AttachedFireHost {
    type Error;
    fn words(&self) -> Result<AttachedFireWords, Self::Error>;
    fn stop_sound(&mut self) -> Result<(), Self::Error>;
    ///Direct423060 body, AFTER the one45bee0; no repeated outer422d30.
    fn throw_423060(&mut self) -> Result<(), Self::Error>;
    ///Direct423190 body, AFTER the one45bee0; no repeated outer422d30.
    fn deploy_423190(&mut self) -> Result<(), Self::Error>;
    ///Direct4232d0 body, AFTER the one45bee0; selected7/10/15/16 only.
    fn tool_4232d0(&mut self) -> Result<(), Self::Error>;
    ///Store changed23c/258/21c/264/268 in that source order, common cells only.
    fn class3_words(&mut self, words: AttachedFireWords) -> Result<(), Self::Error>;
    ///Existing actual424090 direction/origin then423b70 synchronous consumer.
    fn dispatch_class3(&mut self) -> Result<(), Self::Error>;
    fn reset_419480(&mut self) -> Result<(), Self::Error>;
}

///Complete422ef0, including both captured selector tables. Caller routes
///78/79/7a here FIRST regardless of which descriptor was selected afterward.
///There is no roster gate or explicit entry65/70/detachment in this body.
///Current rope kind5 and Bungee6 are draw-free no-ops, not invented re-fires.
pub fn attached_fire<H: AttachedFireHost>(host: &mut H) -> Result<AttachedFireOutcome, H::Error> {
    use AttachedFireOutcome::*;
    let words = host.words()?;
    if words.selected_168 == 0 || words.input_260 == 0 {
        return Ok(Ignored);
    }
    match words.discriminators {
        [1, _, 2] => {
            host.stop_sound()?;
            host.throw_423060()?;
            Ok(ThrownClass1)
        }
        [2, _, _] => {
            host.stop_sound()?;
            host.deploy_423190()?;
            Ok(DeployedClass2)
        }
        [3, _, _] => {
            host.stop_sound()?;
            let mut current = host.words()?;
            if current.selected_168 == 0 || current.input_260 == 0 || current.discriminators[0] != 3
            {
                return Ok(Ignored);
            }
            current.aim_lock_23c = 0;
            current.uses_258 = current.uses_258.wrapping_add(1);
            current.charge_21c = 0;
            current.word_264 = 1;
            current.word_268 = 1;
            host.class3_words(current)?;
            host.dispatch_class3()?;
            host.reset_419480()?;
            Ok(DispatchedClass3)
        }
        [4, 7 | 10 | 15 | 16, _] => {
            host.stop_sound()?;
            host.tool_4232d0()?;
            Ok(UsedClass4)
        }
        _ => Ok(Ignored),
    }
}

#[cfg(test)]
mod tests;
