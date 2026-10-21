/// The exact42542d factory branch. The host obtains the actual actor virtualec
/// result at this firing point, never a label/terrain-derived approximation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NuclearDispatch {
    Requests,
    AlternateActor73,
}

///The current423490 fields for a checked Nuclear profile. Physical turn-owner,
///stock and input-epoch admission stay with the normal command owner. EC is
///deliberately absent: it selects the later factory branch, not this admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NuclearAdmission {
    pub selected_physical: u32,
    pub actor_mode: u32,
    pub action_enabled: u32,
    ///Actual415ed0 result: zero permits the action.
    pub roster_guard: i32,
}

impl NuclearAdmission {
    pub const fn accepts(self) -> bool {
        self.selected_physical == 47
            && self.action_enabled != 0
            && self.roster_guard == 0
            && matches!(self.actor_mode, 0x65..=0x67)
    }
}

/// Borrow the current staged normal actor and controller/environment receiver.
/// Request delivery is synchronous; the enclosing transaction owns rollback.
pub trait NuclearHost {
    type Error;
    fn actor_ec(&mut self) -> Result<bool, Self::Error>;
    /// Lookup1,0 /430 / raw parameter50. Only the two consumed words are
    /// initialized by the original caller; no stack-garbage identity is needed.
    fn water_request(&mut self, descriptor_mode: u32, step: u32) -> Result<(), Self::Error>;
    /// Lookup1,0 /431 / raw parameter50, consumed payload word0.
    fn environmental_request(&mut self, value: u32) -> Result<(), Self::Error>;
    fn effect(&mut self, effect: u32) -> Result<(), Self::Error>;
    fn enter_actor_state(&mut self, state: u32) -> Result<(), Self::Error>;
    /// Common4254ae virtual64(1), after the selected branch, not ammo debit.
    fn finish_factory(&mut self) -> Result<(), Self::Error>;
}

pub fn dispatch_nuclear<H: NuclearHost>(
    descriptor_mode: u32,
    host: &mut H,
) -> Result<NuclearDispatch, H::Error> {
    let outcome = if host.actor_ec()? {
        host.water_request(descriptor_mode, 10)?;
        host.environmental_request(10)?;
        host.effect(5)?;
        NuclearDispatch::Requests
    } else {
        host.enter_actor_state(0x73)?;
        NuclearDispatch::AlternateActor73
    };
    host.finish_factory()?;
    Ok(outcome)
}

/// Exact422560 entry. Common4194f0 has already entered73; this family entry
/// sends3f7, samples current position/waterline, resets the shared focus marker,
/// then reads the selected descriptor and dispatches430/431/effect5 in order.
/// Neither this entry nor its45cc70 marker consumes a random draw.
pub trait NuclearEntryHost: NuclearHost {
    ///Lookup1,0 /3f7 /parameter0 /nullpayload, synchronously before sampling.
    fn begin_environmental_action(&mut self) -> Result<(), Self::Error>;
    fn position(&mut self) -> Result<crate::ground_step::GroundPosition, Self::Error>;
    ///Actual shared27c in integer pixels, sampled after position virtual5c.
    fn waterline(&mut self) -> Result<i32, Self::Error>;
    ///Shared45cc70, also consumed by the animal owner. It replaces the focus
    ///bounds at this exact point; it is not a particle or a timer/RNG helper.
    fn focus_marker(
        &mut self,
        position: crate::ground_step::GroundPosition,
    ) -> Result<(), Self::Error>;
    ///Read current selected6c AFTER the marker callback, not from a label.
    fn selected_descriptor_mode(&mut self) -> Result<u32, Self::Error>;
}

pub fn enter_nuclear73<H: NuclearEntryHost>(host: &mut H) -> Result<(), H::Error> {
    host.begin_environmental_action()?;
    let position = host.position()?;
    let waterline = host.waterline()?;
    host.focus_marker(crate::ground_step::GroundPosition::new(
        position.x,
        waterline.wrapping_shl(16),
    ))?;
    let mode = host.selected_descriptor_mode()?;
    host.water_request(mode, 10)?;
    host.environmental_request(10)?;
    host.effect(5)
}

/// Exact422610 principal. The common45cd10 predicate reads shared278;
/// this does not replace it with a private actor countdown or guessed timer.
pub trait Nuclear73Host {
    type Error;
    fn action_pending(&mut self) -> Result<bool, Self::Error>;
    fn enter_idle65(&mut self) -> Result<(), Self::Error>;
    fn publish_actor_label(&mut self) -> Result<(), Self::Error>;
}

/// True only on the actual transition. Repeated active visits do no other work.
pub fn advance_nuclear73<H: Nuclear73Host>(host: &mut H) -> Result<bool, H::Error> {
    if host.action_pending()? {
        return Ok(false);
    }
    host.enter_idle65()?;
    host.publish_actor_label()?;
    Ok(true)
}
