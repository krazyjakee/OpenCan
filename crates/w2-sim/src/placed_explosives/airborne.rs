use super::{DeploymentInput, PlacedFamily, deployment_packet};

///Actual current actor/descriptor cells. Read again after each synchronous
///dispatch; a prior input snapshot is not authority for later branches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Class2DropWords {
    pub selected_168: u32,
    pub input_260: u32,
    pub descriptor_64: u32,
    pub descriptor_68: u32,
    pub word_298: u32,
    pub aim_lock_23c: u32,
    pub charge_21c: i32,
    pub uses_258: u32,
    pub word_264: u32,
    pub word_268: u32,
}

pub trait Class2DropHost {
    type Error;
    fn words(&self) -> Result<Class2DropWords, Self::Error>;
    fn stop_sound(&mut self) -> Result<(), Self::Error>;
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), Self::Error>;
    ///Read the actual actor origin/facing/identity/target/fuse/bounce NOW.
    ///No inherited actor velocity is an input to424090's class2 branch.
    fn deployment_input(&self, family: PlacedFamily) -> Result<DeploymentInput, Self::Error>;
    ///Existing423b70 command/factory consumer, synchronous before reset/425.
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), Self::Error>;
    ///Actual post-dispatch nonzero-kind branch:2a8=selected,29c=2,
    ///2a4=500,2a0=298. It is not an extra initial manual-use decrement.
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), Self::Error>;
    fn reset_419480(&mut self) -> Result<(), Self::Error>;
}

///422d30 class2 ->423190. Deployment/drop is immediate on this input visit;
///it does not enter69 or borrow a renderer-dependent rope firing clock.
///The enclosing normal owner stages every actor/registry/RNG/terrain/health/
///inventory word. Callback errors do not authorize partial publication.
pub fn drop_class2<H: Class2DropHost>(
    host: &mut H,
    family: PlacedFamily,
    fixed_power_percent: i32,
) -> Result<bool, H::Error> {
    if family == PlacedFamily::HolyGrenade {
        return Ok(false);
    }
    let first = host.words()?;
    if first.selected_168 == 0 || first.input_260 == 0 || first.descriptor_64 != 2 {
        return Ok(false);
    }
    host.stop_sound()?;
    deploy_class2(host, family, fixed_power_percent)
}

///Direct423190 entry.422d30 and422ef0 each stop45bee0 before calling here;
///the shared attached input must not re-enter the outer wrapper and stop twice.
pub fn deploy_class2<H: Class2DropHost>(
    host: &mut H,
    family: PlacedFamily,
    fixed_power_percent: i32,
) -> Result<bool, H::Error> {
    if family == PlacedFamily::HolyGrenade {
        return Ok(false);
    }
    deploy_current_class2(&mut PlacedDropHost {
        host,
        family,
        fixed_power_percent,
    })
}

///The same423190 operation over any CURRENT checked class2 descriptor.
///This adds no animal/family algorithm; the installed factory owns the body.
pub trait CurrentClass2DropHost {
    type Error;
    fn words(&self) -> Result<Class2DropWords, Self::Error>;
    ///Readonly current descriptor6c and74, sampled at its source branch.
    fn charge_parameters(&self) -> Result<(u32, i32), Self::Error>;
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), Self::Error>;
    ///Actual424090/423b70 input from current actor and descriptor, AFTER stores.
    fn packet_424090(&self) -> Result<[u32; 11], Self::Error>;
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), Self::Error>;
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), Self::Error>;
    fn reset_419480(&mut self) -> Result<(), Self::Error>;
}

///DIRECT423190 after the caller's one stop. Live post-constructor reads decide
///herd and completion; no ordinary69 entry, actor velocity or draw is added.
pub fn deploy_current_class2<H: CurrentClass2DropHost>(host: &mut H) -> Result<bool, H::Error> {
    let mut words = host.words()?;
    if words.selected_168 == 0 || words.input_260 == 0 || words.descriptor_64 != 2 {
        return Ok(false);
    }
    words.aim_lock_23c = 0;
    words.charge_21c = 0;
    words.word_264 = 1;
    words.word_268 = 1;
    words.uses_258 = words.uses_258.wrapping_add(1);
    if words.descriptor_68 != 0 {
        words.word_268 = words.word_298;
    }
    let (mode, power) = host.charge_parameters()?;
    words.charge_21c = match mode {
        1 => 0xccc,
        2 => power.wrapping_shl(16) / 100,
        _ => 0,
    };
    host.publish_words(words)?;
    let packet = host.packet_424090()?;
    host.dispatch(packet)?;
    let after = host.words()?;
    if after.selected_168 != 0 && after.descriptor_64 == 2 && after.descriptor_68 != 0 {
        host.repeat_gate(after.selected_168, after.word_298)?;
    }
    if after.word_268 == 1 {
        host.reset_419480()?;
    }
    Ok(true)
}

struct PlacedDropHost<'a, H> {
    host: &'a mut H,
    family: PlacedFamily,
    fixed_power_percent: i32,
}
impl<H: Class2DropHost> CurrentClass2DropHost for PlacedDropHost<'_, H> {
    type Error = H::Error;
    fn words(&self) -> Result<Class2DropWords, H::Error> {
        self.host.words()
    }
    fn charge_parameters(&self) -> Result<(u32, i32), H::Error> {
        Ok((self.family.discriminators()[2], self.fixed_power_percent))
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), H::Error> {
        self.host.publish_words(words)
    }
    fn packet_424090(&self) -> Result<[u32; 11], H::Error> {
        let mut input = self.host.deployment_input(self.family)?;
        input.fixed_power_percent = self.fixed_power_percent;
        Ok(deployment_packet(input).expect("admitted class2 deployment"))
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), H::Error> {
        self.host.dispatch(packet)
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), H::Error> {
        self.host.repeat_gate(selected, count)
    }
    fn reset_419480(&mut self) -> Result<(), H::Error> {
        self.host.reset_419480()
    }
}

#[cfg(test)]
mod tests;
