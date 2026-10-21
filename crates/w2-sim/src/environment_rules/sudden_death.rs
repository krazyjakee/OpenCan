//! Selected438720/43aa40 round and settled-transition rules.
//! The common turn controller decides WHEN the settled-transition branch runs;
//! this code does not advance a second turn, elapsed clock or actor registry.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundEligibility {
    pub ending: u32,
    pub shot_ack_pending: u32,
    pub retreat_ms: i32,
    pub active_team: u32,
    pub blocked_4b0: u32,
    pub roster_guard: i32,
}
impl RoundEligibility {
    pub const fn accepts(self) -> bool {
        self.ending == 0
            && self.shot_ack_pending == 0
            && self.retreat_ms == 0
            && self.active_team != 0
            && self.blocked_4b0 == 0
            && self.roster_guard == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuddenDeathRules {
    /// Controller4dc: decremented only in43aa40's actual active-owner gate.
    pub round_ms: i32,
    /// Controller4a4, decremented by settled transitions, not milliseconds.
    pub transition_delay: i32,
    /// Controller4a8 and4ac.
    pub active: bool,
    pub water_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettledEnvironmentStep {
    /// Continue the EXISTING crate/turn selection path.
    Continue,
    /// Water request consumes this one transition; ordinary selection waits.
    WaterRequested,
    /// Activation consumes this transition and installs shared pending50.
    Activated,
}

/// Neutral operations on the SAME staged roster/RNG/action/selection owner.
/// Forward419 uses BASE core dispatch: never call the derived419 setter again.
pub trait SuddenDeathHost {
    type Error;
    fn draw_round_delay(&mut self) -> Result<u32, Self::Error>;
    fn registered_team_count(&mut self) -> Result<u32, Self::Error>;
    fn invalid_team_count(&mut self) -> Self::Error;
    fn request_water(&mut self, pixels: u32, coefficient: u32) -> Result<(), Self::Error>;
    fn announce_sudden_death(&mut self) -> Result<(), Self::Error>;
    fn forward_energy_reduction_419(&mut self) -> Result<(), Self::Error>;
    fn selection_mode(&self) -> u8;
    fn set_selection_mode(&mut self, value: u8) -> Result<(), Self::Error>;
    /// Original415d80 then415d60, preserving normal roster bookkeeping.
    fn refresh_roster(&mut self) -> Result<(), Self::Error>;
    fn set_action_pending(&mut self, value: u32) -> Result<(), Self::Error>;
}

impl SuddenDeathRules {
    pub const WORDS: usize = 4;
    ///Pinned ordinary438720 preparation has no separate disable input:
    ///round0 arms the immediate transition; positive limits expire through
    ///43aa40. Independent zero water/energy settings only omit their effects.
    ///Manual/build differences are documented, never mapped to a guessed flag.
    pub const fn new(round_seconds: u16) -> Self {
        let round_ms = round_seconds as i32 * 1000;
        Self {
            round_ms,
            transition_delay: if round_ms == 0 { 1 } else { 0 },
            active: false,
            water_pending: false,
        }
    }

    /// One ACTUAL controller3ea eligible visit. There is no delta-time input.
    /// The host draws1138 before reading4158e0, matching the original order.
    /// The enclosing staged transaction must roll back both on failure.
    pub fn advance_round<H: SuddenDeathHost>(
        &mut self,
        eligibility: RoundEligibility,
        host: &mut H,
    ) -> Result<(), H::Error> {
        if !eligibility.accepts() || self.round_ms == 0 {
            return Ok(());
        }
        self.round_ms = self.round_ms.wrapping_sub(20);
        if self.round_ms < 1 {
            self.round_ms = 0;
            let draw = host.draw_round_delay()?;
            let teams = host.registered_team_count()?;
            if teams == 0 {
                return Err(host.invalid_team_count());
            }
            self.transition_delay = ((draw & 0xff) % teams).wrapping_add(1) as i32;
        }
        Ok(())
    }

    /// Derived419 expiry notification, distinct from BASE419 health forwarding.
    pub fn expire_round(&mut self) {
        self.transition_delay = 1;
        self.round_ms = 0;
    }

    ///438fd0 rounds the retained round counter UP at actual turn start, before
    ///the selected-provider/focus/wind work. This is separate from the later
    ///43aa40 water-pending rearm after the complete next-team path.
    pub fn begin_next_turn(&mut self) {
        self.round_ms = (self.round_ms.wrapping_add(999) / 1000).wrapping_mul(1000);
    }

    /// Invoke only at the existing43aa40 settled between-turn branch, AFTER
    ///439400 pause and previous-owner clearing, BEFORE crates/next selection.
    pub fn settled_transition<H: SuddenDeathHost>(
        &mut self,
        water_pixels: u8,
        reduce_energy: bool,
        turn_off_user_select: bool,
        host: &mut H,
    ) -> Result<SettledEnvironmentStep, H::Error> {
        if self.water_pending {
            host.request_water(u32::from(water_pixels), 1)?;
            self.water_pending = false;
            return Ok(SettledEnvironmentStep::WaterRequested);
        }
        if self.transition_delay != 0 {
            self.transition_delay = self.transition_delay.wrapping_sub(1);
            if self.transition_delay < 1 {
                host.announce_sudden_death()?;
                if reduce_energy {
                    host.forward_energy_reduction_419()?;
                }
                if turn_off_user_select && host.selection_mode() == 2 {
                    host.set_selection_mode(0)?;
                }
                host.refresh_roster()?;
                self.transition_delay = 0;
                self.active = true;
                self.water_pending = true;
                self.round_ms = 0;
                host.set_action_pending(50)?;
                return Ok(SettledEnvironmentStep::Activated);
            }
        }
        Ok(SettledEnvironmentStep::Continue)
    }

    /// Call AFTER the ordinary next-team path has actually completed.
    pub fn next_turn_selected(&mut self) {
        if self.active {
            self.water_pending = true;
        }
    }

    pub const fn words(self) -> [u32; Self::WORDS] {
        [
            self.round_ms as u32,
            self.transition_delay as u32,
            self.active as u32,
            self.water_pending as u32,
        ]
    }
}

#[cfg(test)]
mod tests;
