//! Class3 actor principal on the actual prepared movement/service transaction.
use super::super::strike_host::NormalStrikeActorContext;
use super::StrikeSettings;
use crate::StringErr;
use w2_sim::air_strikes::{environment_allows, strike_launch_packet};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::ShotPhase;
use w2_sim::random::GameRandomStream;
use w2_sim::worm_movement::MovementMatchServices;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct StrikeAdmission {
    pub selected: u32,
    pub action_260: u32,
    pub roster_guard: u32,
    pub stock_available: bool,
    pub target_admitted: bool,
    pub raw_lnd_scalar: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct StrikeControlOutcome {
    pub finished: bool,
    pub continues_suffix: bool,
}

/// The actual actor lives exclusively in services. Receiver borrows the same
/// controls/ordered registry/resources/journal that normal MatchCore already
/// supplies to its other family adapters.
pub(in crate::hotseat_match::engine) struct NormalStrikeActor<'a, 'session, 'host> {
    pub settings: StrikeSettings,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub receiver: &'a mut NormalStrikeActorContext<'host>,
    pub slot: usize,
}

impl NormalStrikeActor<'_, '_, '_> {
    fn mode(&self) -> Result<u32, String> {
        Ok(self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c)
    }

    ///423490 class3: skips418a80 and class1 charge/voice path. Its ONE1138
    ///voice-selection draw instead occurs in420580 AFTER provider303 append.
    pub fn begin(&mut self) -> Result<bool, String> {
        let admission = self.receiver.admission(self.slot);
        if admission.selected != self.settings.id.physical()
            || admission.action_260 == 0
            || admission.roster_guard != 0
            || !admission.stock_available
            || !admission.target_admitted
            || !environment_allows(admission.raw_lnd_scalar, self.settings.descriptor_4c)
            || !matches!(self.mode()?, 0x65..=0x67)
            || self.receiver.phase(self.slot) != ShotPhase::Aiming
        {
            return Ok(false);
        }
        self.receiver
            .begin_common_action(self.services, self.slot)?;
        self.enter_before()?;
        Ok(true)
    }

    fn enter_before(&mut self) -> Result<(), String> {
        let aim = self.receiver.aim_phase(self.slot);
        self.receiver
            .set_phase(self.slot, ShotPhase::BeforeLaunch, 1);
        self.receiver.enter_mode(self.services, self.slot, 0x69)?;
        //4238f0 class3 returns300, then420580 appends303 unconditionally.
        self.receiver
            .reset_or_replace_provider(self.services, self.slot, 300, aim)?;
        self.receiver
            .append_provider(self.services, self.slot, 303)?;
        let draw = self
            .services
            .with_random(|random| Ok::<_, String>(random.next_u32(GameRandomStream::State1138)))?;
        let (cue, kind) = if draw & 0x10000 != 0 {
            (0x18, 5)
        } else {
            (0x2a, 3)
        };
        self.receiver
            .bank_sound(self.services, self.slot, cue, kind)
    }

    ///Run once after the common actor prefix. Caller runs its existing suffix
    ///once according to the result; neither input nor physics is stepped here.
    pub fn control(&mut self) -> Result<StrikeControlOutcome, String> {
        if self
            .services
            .actors()
            .get(self.slot)
            .and_then(Option::as_ref)
            .is_none()
        {
            return Ok(StrikeControlOutcome {
                finished: false,
                continues_suffix: false,
            });
        }
        let mode = self.mode()?;
        let expected = match self.receiver.phase(self.slot) {
            ShotPhase::BeforeLaunch => Some(0x69),
            ShotPhase::AfterLaunch => Some(0x6a),
            ShotPhase::Finishing => Some(0x6b),
            _ => None,
        };
        if expected.is_some_and(|expected| expected != mode) {
            self.receiver.finish_action(self.services, self.slot)?;
            return Ok(StrikeControlOutcome {
                finished: true,
                continues_suffix: true,
            });
        }
        match mode {
            0x69 => {
                let phase = self
                    .services
                    .actor(self.slot)
                    .string_err()?
                    .words()
                    .provider
                    .current
                    .phase_c;
                //420830 gates the decrement AND launch on the provider phase.
                if phase < 0x10000 {
                    return Ok(StrikeControlOutcome {
                        finished: false,
                        continues_suffix: true,
                    });
                }
                let old = self.receiver.counter(self.slot);
                self.receiver
                    .set_phase(self.slot, ShotPhase::BeforeLaunch, old.wrapping_sub(1));
                if old == 0 {
                    let packet =
                        strike_launch_packet(self.receiver.launch_input(self.services, self.slot));
                    self.receiver.construct_carrier(
                        self.services,
                        self.slot,
                        self.settings,
                        packet,
                    )?;
                    if self.services.actors()[self.slot].is_none() {
                        self.receiver.finish_action(self.services, self.slot)?;
                        return Ok(StrikeControlOutcome {
                            finished: true,
                            continues_suffix: false,
                        });
                    }
                    //Synchronous payload constructors can choose hit/death.
                    if self.mode()? == 0x69 {
                        self.receiver
                            .set_phase(self.slot, ShotPhase::AfterLaunch, 0);
                        self.receiver.enter_mode(self.services, self.slot, 0x6a)?;
                        //420a90 class3 changes no provider, counter278=0.
                    }
                }
            }
            0x6a => {
                let old = self.receiver.counter(self.slot);
                self.receiver
                    .set_phase(self.slot, ShotPhase::AfterLaunch, old.wrapping_sub(1));
                if old == 0 {
                    //No class3 herd and420d40 makes no provider changes.
                    self.receiver
                        .set_phase(self.slot, ShotPhase::Finishing, old.wrapping_sub(1));
                    self.receiver.enter_mode(self.services, self.slot, 0x6b)?;
                }
            }
            0x6b => {
                //Class3 initializes264=268=1 and consumes one action in the
                //shared admission.420df0 therefore returns to65, then419480.
                self.receiver.enter_mode(self.services, self.slot, 0x65)?;
                self.receiver.finish_action(self.services, self.slot)?;
                return Ok(StrikeControlOutcome {
                    finished: true,
                    continues_suffix: true,
                });
            }
            _ => {}
        }
        Ok(StrikeControlOutcome {
            finished: false,
            continues_suffix: true,
        })
    }
}
