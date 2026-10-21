//! Exact scalar actor/roster writes used by the normal digging principals.
use super::{MovementSessionError, match_services::MovementMatchServices};

impl<const N: usize> MovementMatchServices<'_, N> {
    ///Actual41fd10 table/tail, after the caller has run OLD71 exit. The
    ///checked optional metadata is borrowed from the normal resource owner.
    pub fn enter_dig_idle(
        &mut self,
        slot: usize,
        terrain: crate::worm_movement::MovementTerrain<'_>,
        pose: Option<crate::provider_phase::ProviderPhaseEntry>,
    ) -> Result<(), MovementSessionError> {
        if pose.is_some_and(|pose| pose.divisor_18 <= 0 || !matches!(pose.resource_8, 0x61 | 0x94))
        {
            return Err(MovementSessionError::Bounds("digging idle metadata"));
        }
        let actor = self.actor_mut(slot)?;
        let mut staged = *actor;
        let mut words = *staged.words();
        let context = staged.movement.context_9d1d;
        staged
            .movement
            .transact(&mut words, terrain, |words, services| {
                crate::movement_idle::movement_idle_entry_bound(words, context, pose, services)
                    .map_err(|_| {
                        super::PreparedControlError::unsupported("digging idle provider/entry")
                    })?;
                Ok::<_, super::PreparedControlError>(())
            })
            .map_err(|error| MovementSessionError::Actor { slot, error })?;
        //Retain the SAME415f00 value emitted by movement_idle_selected,
        //as4194f0 does for ordinary mode entry. Idle entry rejects22c;
        //the retained herd word is its remaining full roster guard.
        staged.tools.roster_f00 = u32::from(words.body.contact.landing.entry.word_2a0 != 0);
        *actor = staged;
        Ok(())
    }
    pub fn set_dig_body90(&mut self, slot: usize, value: u32) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.words.body.word_90 = value;
        Ok(())
    }
    pub fn set_dig_entry18c(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.entry.word_18c = value;
        Ok(())
    }
    ///Distinct immutable observations of416080/4160c0. Internal receipt27/28
    ///must not alias4194f0's mode7/activity8 records: an acknowledgement5 is
    ///not an actor mode5. No movement, random draw or second roster occurs.
    pub fn emit_dig_roster(
        &mut self,
        slot: usize,
        mark: bool,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        let entry = actor.words().body.contact.landing.entry;
        actor
            .movement
            .emit(
                if mark { 27 } else { 28 },
                [entry.word_134, entry.word_138, value],
            )
            .map_err(|error| MovementSessionError::Actor {
                slot,
                error: super::PreparedControlError::from(error),
            })
    }
}
