//! Synchronous split points for the installed normal mobility actor.
//! Tokens live only on the current actor visit's stack. No tick, provider,
//! pose, input or constraint is retained in a second owner.
use super::{PreparedControl, PreparedControlError};
use crate::{
    provider_phase::provider_phase_step,
    worm_movement::{CONTROL_PHASE_DELTA, MovementTerrain},
};

impl PreparedControl {
    ///Provider and health/fall scalar prefix through the original fast-fall
    ///callsite, BEFORE422470 and BEFORE41cd40 consumes directional inputs.
    ///The caller runs its actual tool callback, then complete_mobility_prefix.
    pub fn begin_mobility_prefix(
        &mut self,
        terrain: MovementTerrain<'_>,
    ) -> Result<bool, PreparedControlError> {
        let mut staged = *self;
        staged.combat.hit_latch_158 = 0;
        let mut words = *staged.words();
        let mode = words.body.contact.landing.entry.word_8c;
        if !matches!(mode, 0x65..=0x7e) {
            return Err(PreparedControlError::Movement(
                crate::worm_movement::WormMovementError::UnsupportedMode(mode),
            ));
        }
        provider_phase_step(&mut words.provider, CONTROL_PHASE_DELTA)
            .map_err(PreparedControlError::Provider)?;
        let velocity_y = words.body.contact.landing.entry.velocity_y;
        let fall_context = staged.movement.context_9d1d;
        staged
            .movement
            .transact(&mut words, terrain, |words, services| {
                if let Some(health) = &mut staged.health {
                    super::fall::fall_prefix_for_tools(words, health, services)?;
                }
                Ok::<_, PreparedControlError>(())
            })?;
        //The existing normal profile previously proved422470 a no-op via13c0.
        //Now suspend at exactly its callsite, not after entering fallback7d.
        let fast_fall = matches!(mode, 0x6c | 0x76 | 0x7b | 0x7c) && velocity_y >= 0x80000;
        if matches!(mode, 0x6c | 0x76 | 0x7b | 0x7c) {
            staged.movement.words.body.contact.landing.entry.word_154 = u32::from(fall_context);
        }
        *self = staged;
        Ok(fast_fall)
    }

    ///Continue the one prefix after422470. On true,422160 must run BEFORE
    ///clear_mobility_inputs and the current principal/suffix. Its C8/FC writes
    ///are visible immediately through the existing MovementMatchServices.
    pub fn complete_mobility_prefix(
        &mut self,
        terrain: MovementTerrain<'_>,
        fast_fall: bool,
    ) -> Result<bool, PreparedControlError> {
        let mut staged = *self;
        let mut words = *staged.words();
        let pending=staged.movement.transact(&mut words,terrain,|words,services| {
            if fast_fall && matches!(words.body.contact.landing.entry.word_8c,0x6c|0x76|0x7b|0x7c) {
                crate::worm_movement::WormMovementServices::enter(services,words,0x7d)
                    ?;
            }
            if matches!(words.body.contact.landing.entry.word_8c,0x65|0x66|0x74..=0x77|0x7b..=0x7e) {
                crate::movement_common::worm_common_control_until_tool(words,&mut staged.common,services)
                    .map_err(PreparedControlError::Common)
            } else if matches!(words.body.contact.landing.entry.word_8c,0x67..=0x73) {
                //41cd40 ordinary timer arm, identical to the existing action
                //prefix. Hanging78/79 and parachute7a instead use sole60/61
                //steering BEFORE these ordinary timers, so are not cleared here.
                let common=&mut staged.common;
                if common.word_1a8>0 {common.word_1a8-=1;}
                if common.word_1ac>0 {common.word_1ac-=1;}
                if common.word_1c4==0 && common.word_1a8<0 {common.word_1a8=0;}
                if common.word_1c8==0 && common.word_1ac<0 {common.word_1ac=0;}
                common.word_1c4=0;common.word_1c8=0;common.word_1d0=0;words.control.word_1cc=0;
                Ok(false)
            } else if matches!(words.body.contact.landing.entry.word_8c,0x78..=0x7a) {Ok(false)}
            else {Err(PreparedControlError::unsupported("normal mobility common mode"))}
        })?;
        *self = staged;
        Ok(pending)
    }

    ///41cecf runs after the synchronous off-edge helper returns, including
    ///its false outcome. No timers/provider or principal are repeated here.
    pub fn clear_mobility_inputs(&mut self) {
        self.common.word_1c4 = 0;
        self.common.word_1c8 = 0;
        self.common.word_1d0 = 0;
        self.movement.words.control.word_1cc = 0;
    }
}

impl<const N: usize> super::match_services::MovementMatchServices<'_, N> {
    ///Use the existing41fd10 table and metadata producer for a tool's real
    ///return to idle. A matching13e/135 row requires actual13b metadata.
    pub fn enter_match_tool_idle(
        &mut self,
        slot: usize,
        terrain: MovementTerrain<'_>,
    ) -> Result<(), super::MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        let mut staged = *actor;
        let mut words = *staged.words();
        let old = words.body.contact.landing.entry.word_8c;
        if old == 0x6f {
            words.body.word_90 = 0;
            words.body.word_84 = 1;
        }
        if old == 0x7a {
            words.body.word_a4 = 0;
        }
        let context = staged.movement.context_9d1d;
        staged
            .movement
            .transact(&mut words, terrain, |words, services| {
                crate::movement_idle::movement_idle_entry(words, context, services).map_err(
                    |_| PreparedControlError::unsupported("normal tool idle provider/entry"),
                )?;
                Ok::<_, PreparedControlError>(())
            })
            .map_err(|error| super::MovementSessionError::Actor { slot, error })?;
        staged.tools.roster_f00 = 0;
        *actor = staged;
        Ok(())
    }
}
