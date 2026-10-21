//! Nuclear factory and retained actor visits over the actual staged owner.
//! The shared controller/environment receivers retain their own typed state.

use super::super::environment_rules::NormalNuclearContext;
use super::Settings;
use crate::StringErr;
use w2_formats::{game_weapon_dispatch::GameWeaponId, game_weapon_settings::GameWeaponSettings};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ground_step::GroundPosition,
    special_weapons::{
        Nuclear73Host, NuclearAdmission, NuclearDispatch, NuclearEntryHost, NuclearHost,
        advance_nuclear73, dispatch_nuclear, enter_nuclear73,
    },
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct NuclearSettings {
    /// Full descriptor6c, passed unchanged to430. It is not a payload size.
    pub mode: u32,
    pub actions: i32,
    /// Signed58, including the initialized-1. Common retirement owns policy.
    pub retirement_ms: i32,
}

pub(in crate::hotseat_match) fn prepare_nuclear(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<NuclearSettings, String> {
    if id.value() != 47 || settings.discriminators(id) != [4, 15, 64] {
        return Err("Nuclear Bomb requires its full kind4/subkind15/mode64 descriptor.".into());
    }
    let source = Settings { settings, id };
    let actions = source.word(0x50, 1) as i32;
    if actions < 1 {
        return Err("Nuclear Bomb requires a positive action count.".into());
    }
    Ok(NuclearSettings {
        mode: source.word(0x6c, 64),
        actions,
        retirement_ms: source.word(0x58, u32::MAX) as i32,
    })
}

/// No retained duplicate EC, countdown, actor state, inventory or RNG. The
/// enclosing normal engine passes its current services and common receiver.
pub(in crate::hotseat_match::engine) struct NormalNuclearActor<'a, 'session, 'host> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub receiver: &'a mut NormalNuclearContext<'host>,
    pub slot: usize,
}

impl NormalNuclearActor<'_, '_, '_> {
    ///After normal physical-owner/stock/epoch guards, apply exact423490 family
    ///admission before any common bookkeeping. Class4/subkind15 enters69
    ///directly. EC is tested only later in the factory; no class1 voice draw.
    ///The common selected-provider primitive binds4238f0's resource100.
    ///False rejects this family action; it must not fall through to a generic
    ///class1 charging delegate for the same selected physical47.
    pub fn begin(&mut self) -> Result<bool, String> {
        let mode = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        let (selected_physical, action_enabled, roster_guard) =
            self.receiver.admission_words(self.services, self.slot)?;
        if !(NuclearAdmission {
            selected_physical,
            actor_mode: mode,
            action_enabled,
            roster_guard,
        })
        .accepts()
        {
            return Ok(false);
        }
        self.receiver
            .begin_common_action(self.services, self.slot)?;
        self.receiver.set_actor_countdown(self.slot, 1);
        self.receiver.enter_state(self.services, self.slot, 0x69)?;
        Ok(true)
    }

    ///Called after the ordinary prefix/provider and common actor reconciliation
    ///at this physical slot. Counter semantics compare OLD zero, as420830 and
    ///420c80 do. A factory transition to73 must survive the caller's reread.
    pub fn control(&mut self) -> Result<bool, String> {
        let mode = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        match mode {
            0x69 => {
                let previous = self.receiver.actor_countdown(self.slot);
                self.receiver
                    .set_actor_countdown(self.slot, previous.wrapping_sub(1));
                if previous == 0 {
                    self.receiver.dispatch_current(self.services, self.slot)?;
                    let current = self
                        .services
                        .actor(self.slot)
                        .string_err()?
                        .words()
                        .body
                        .contact
                        .landing
                        .entry
                        .word_8c;
                    if current == 0x69 {
                        self.receiver.set_actor_countdown(self.slot, 0);
                        self.receiver.enter_state(self.services, self.slot, 0x6a)?;
                    }
                }
                Ok(true)
            }
            0x6a => {
                let previous = self.receiver.actor_countdown(self.slot);
                self.receiver
                    .set_actor_countdown(self.slot, previous.wrapping_sub(1));
                if previous == 0 {
                    let next = if self
                        .receiver
                        .retained_herd_pending(self.services, self.slot)
                    {
                        0x65
                    } else {
                        0x6b
                    };
                    self.receiver.enter_state(self.services, self.slot, next)?;
                }
                Ok(true)
            }
            0x6b => {
                self.receiver.finish_current(self.services, self.slot)?;
                Ok(true)
            }
            0x73 => {
                self.advance73()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Called at the actual42542d factory point, after the normal source/action
    /// admission and424 retirement notification, before later actor visits.
    pub fn fire(&mut self, settings: NuclearSettings) -> Result<NuclearDispatch, String> {
        dispatch_nuclear(settings.mode, self)
    }

    ///Called exactly once AFTER the common73 transition. Both branches issue
    ///430/431/effect5; only this entry first sends3f7 and marks(x,waterline).
    ///It performs no provider reset, direct countdown write or random draw.
    pub fn enter73(&mut self) -> Result<(), String> {
        enter_nuclear73(self)
    }

    /// Only the actual state73 dispatch calls this.65 is entered before the
    /// label is published; a pending global action performs neither operation.
    pub fn advance73(&mut self) -> Result<bool, String> {
        advance_nuclear73(self)
    }
}

impl NuclearHost for NormalNuclearActor<'_, '_, '_> {
    type Error = String;
    fn actor_ec(&mut self) -> Result<bool, String> {
        Ok(self
            .services
            .actor(self.slot)
            .string_err()?
            .combat()
            .word_ec
            != 0)
    }
    fn water_request(&mut self, mode: u32, step: u32) -> Result<(), String> {
        self.receiver
            .water_request(self.services, self.slot, mode, step)
    }
    fn environmental_request(&mut self, value: u32) -> Result<(), String> {
        self.receiver
            .environmental_request(self.services, self.slot, value)
    }
    fn effect(&mut self, effect: u32) -> Result<(), String> {
        self.receiver.effect(self.services, self.slot, effect)
    }
    fn enter_actor_state(&mut self, state: u32) -> Result<(), String> {
        self.receiver.enter_state(self.services, self.slot, state)?;
        if state == 0x73 {
            self.enter73()?;
        }
        Ok(())
    }
    fn finish_factory(&mut self) -> Result<(), String> {
        self.receiver.finish_factory(self.services, self.slot)
    }
}

impl NuclearEntryHost for NormalNuclearActor<'_, '_, '_> {
    fn begin_environmental_action(&mut self) -> Result<(), String> {
        self.receiver
            .begin_environmental_action(self.services, self.slot)
    }
    fn position(&mut self) -> Result<GroundPosition, String> {
        Ok(self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .position)
    }
    fn waterline(&mut self) -> Result<i32, String> {
        Ok(self.services.environment().waterline)
    }
    fn focus_marker(&mut self, position: GroundPosition) -> Result<(), String> {
        self.receiver
            .focus_marker(self.services, self.slot, position)
    }
    fn selected_descriptor_mode(&mut self) -> Result<u32, String> {
        self.receiver.selected_nuclear_mode(self.slot)
    }
}

impl Nuclear73Host for NormalNuclearActor<'_, '_, '_> {
    type Error = String;
    fn action_pending(&mut self) -> Result<bool, String> {
        Ok(self.receiver.shared_action_pending())
    }
    fn enter_idle65(&mut self) -> Result<(), String> {
        self.receiver.enter_state(self.services, self.slot, 0x65)
    }
    fn publish_actor_label(&mut self) -> Result<(), String> {
        self.receiver.publish_actor_label(self.services, self.slot)
    }
}
