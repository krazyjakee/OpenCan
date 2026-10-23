//! Bounded match access to the existing movement owner.
//!
//! The enclosing match chooses turn, wind, blast and death rules. These services
//! retain physical slots, provider ownership and the same random streams used by
//! movement. They neither schedule a match nor infer timing or damage amounts.

use super::{
    MovementEnvironment, MovementHealth, MovementSessionError, PreparedControl,
    PreparedControlError, PreparedMovementSession,
};
use crate::motion_step::MotionVelocity;
use crate::movement_common::CommonControlWords;
use crate::random::GameRandomStreams;
use crate::worm_movement::{MovementTerrain, WormControlContext};

/// Exists only during `PreparedMovementSession::transact_match`. No mutable
/// session, actor, metadata, provider or request-array reference escapes it.
/// Callers can use the inferred closure argument without naming this type.
pub struct MovementMatchServices<'a, const N: usize> {
    owner: &'a mut PreparedMovementSession<N>,
    drained: [bool; N],
}

impl<const N: usize> PreparedMovementSession<N> {
    /// Stage the complete existing movement owner for recovered match callers.
    /// An error retains every slot, request, health cell, environment word, RNG
    /// stream and movement counter. Success advances no tick on its own.
    ///
    /// External projectile/roster/turn/terrain storage must be staged by the
    /// enclosing match. Values observed within the closure are provisional;
    /// presentation and external callbacks must wait for successful commit.
    pub fn transact_match<R, E>(
        &mut self,
        consumer: impl FnOnce(&mut MovementMatchServices<'_, N>) -> Result<R, E>,
    ) -> Result<R, E> {
        let mut staged = *self;
        let result = consumer(&mut MovementMatchServices {
            owner: &mut staged,
            drained: [false; N],
        })?;
        *self = staged;
        Ok(result)
    }
}

impl<const N: usize> MovementMatchServices<'_, N> {
    pub(super) fn from_owner(
        owner: &mut PreparedMovementSession<N>,
    ) -> MovementMatchServices<'_, N> {
        MovementMatchServices {
            owner,
            drained: [false; N],
        }
    }

    pub(super) fn request_windows_drained(&self) -> [bool; N] {
        self.drained
    }

    /// Complete one actor-local prefix/principal using the same staged RNG.
    /// Commit both together only on success, then allow synchronous services
    /// to reach other actual actors before the next physical control visit.
    pub fn with_actor<R>(
        &mut self,
        slot: usize,
        consume: impl FnOnce(
            &mut PreparedControl,
            &mut GameRandomStreams,
        ) -> Result<R, MovementSessionError>,
    ) -> Result<R, MovementSessionError> {
        let mut actor = *self.actor(slot)?;
        let mut random = self.owner.random;
        let result = consume(&mut actor, &mut random)?;
        self.owner.actors[slot] = Some(actor);
        self.owner.random = random;
        Ok(result)
    }

    /// Copy a completed synchronous request window to its enclosing match
    /// receipt before releasing capacity. The consumer must retain every row
    /// and full health payload; errors leave both buffers unchanged. This
    /// advances no actor, RNG, health, provider, registry or tick state.
    pub fn drain_match_requests<R>(
        &mut self,
        slot: usize,
        consume: impl FnOnce(
            &[Option<super::MovementRequest>],
            &[Option<super::MovementHealthRequest>; 2],
        ) -> Result<R, MovementSessionError>,
    ) -> Result<R, MovementSessionError> {
        let actor = self.actor(slot)?;
        let result = consume(actor.movement().requests(), actor.health_requests())?;
        let actor = self.actor_mut(slot)?;
        actor.movement.requests = [None; super::MAX_MOVEMENT_REQUESTS];
        actor.movement.request_count = 0;
        actor.health_requests = [None; 2];
        self.drained[slot] = true;
        Ok(result)
    }

    /// Immutable physical slots, including holes. There is no compact roster.
    pub fn actors(&self) -> &[Option<PreparedControl>; N] {
        &self.owner.actors
    }

    pub fn actor(&self, slot: usize) -> Result<&PreparedControl, MovementSessionError> {
        self.owner
            .actors
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or(MovementSessionError::Bounds("match actor slot"))
    }

    pub fn accepted_counter(&self) -> u32 {
        self.owner.accepted_counter()
    }

    pub fn environment(&self) -> MovementEnvironment {
        self.owner.environment
    }

    /// Caller supplies the recovered waterline/wind/gravity/context words.
    /// Entry and registry read the same context; update all occupied actors
    /// together rather than allowing their snapshots to diverge.
    pub fn set_environment(&mut self, environment: MovementEnvironment) {
        for actor in self.owner.actors.iter_mut().flatten() {
            actor.movement.context_9d1d = environment.context;
        }
        self.owner.environment = environment;
    }

    /// Use the same streams for recovered wind/projectile/other match calls.
    /// The temporary copy is transaction staging, not a separately retained RNG.
    /// An error also retains RNG when the outer caller elects to handle it.
    pub fn with_random<R, E>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, E>,
    ) -> Result<R, E> {
        let mut staged = self.owner.random;
        let result = consume(&mut staged)?;
        self.owner.random = staged;
        Ok(result)
    }

    pub fn control_context(&self, slot: usize) -> Result<WormControlContext, MovementSessionError> {
        Ok(self.actor(slot)?.movement.context)
    }

    pub fn set_control_context(
        &mut self,
        slot: usize,
        context: WormControlContext,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.context = context;
        Ok(())
    }

    ///413 actor event opens pickup;41d3c0 clears it after the virtual4C call
    ///when idle/uncontrolled or carrying pending damage. No tick is advanced.
    pub fn set_match_pickup_gate(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.words.control.word_14c = value;
        Ok(())
    }

    /// Common timers/inputs are already owned actor fields. No time is advanced.
    pub fn set_common(
        &mut self,
        slot: usize,
        common: CommonControlWords,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.common = common;
        Ok(())
    }

    pub fn set_combat(
        &mut self,
        slot: usize,
        combat: super::MatchCombatState,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.combat = combat;
        Ok(())
    }

    /// Direct original task/principal position write; leaves velocity and f4
    /// unchanged. This does not run collision, physics or another registry.
    pub fn set_position(
        &mut self,
        slot: usize,
        position: crate::ground_step::GroundPosition,
    ) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.position = position;
        Ok(())
    }

    /// Virtual114/414680: body90 blocks the write; body94 scales X/Y before
    /// addition. Zero angular input is the ordinary direct-contact contract.
    /// Unlike set_motion this call does not synthesize a wake_f4 change.
    pub fn add_match_impulse(
        &mut self,
        slot: usize,
        velocity: MotionVelocity,
    ) -> Result<bool, MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        if actor.movement.words.body.word_90 != 0 {
            return Ok(false);
        }
        let scale = actor.movement.words.control.word_94;
        actor
            .movement
            .words
            .body
            .contact
            .landing
            .add_scaled_velocity(velocity, scale);
        Ok(true)
    }

    pub fn set_match_fall_context(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.entry.word_154 = value;
        Ok(())
    }

    pub fn emit_match_tool_cue(
        &mut self,
        slot: usize,
        cue: u32,
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.emit_match_tool_cue(cue))
    }

    pub fn emit_match_effect(&mut self, slot: usize, cue: u32) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.emit_match_effect(cue))
    }

    pub fn emit_match_effect_kind(
        &mut self,
        slot: usize,
        cue: u32,
        kind: u32,
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.emit_match_effect_kind(cue, kind))
    }

    /// Dispatch an already ordered movement input at the match's FIFO stage.
    /// This delegates to the existing actor consumer without advancing control.
    pub fn apply_input(
        &mut self,
        slot: usize,
        terrain: MovementTerrain<'_>,
        tag: u32,
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.apply_input(terrain, tag))
    }

    pub fn enter_match_pose(
        &mut self,
        slot: usize,
        mode: u32,
        clear: bool,
        poses: &[crate::provider_phase::ProviderPhaseEntry],
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.enter_match_pose(mode, clear, poses))
    }

    pub fn set_match_provider(
        &mut self,
        slot: usize,
        clear: bool,
        poses: &[crate::provider_phase::ProviderPhaseEntry],
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.set_match_provider(clear, poses))
    }

    /// Actual virtual110 setter; no physics/provider/control visit occurs.
    pub fn set_angular_velocity(
        &mut self,
        slot: usize,
        value: i32,
    ) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.angular_velocity_e0 = value;
        Ok(())
    }

    pub fn set_match_herd_total(
        &mut self,
        slot: usize,
        total: i32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.set_match_herd_total(total);
        Ok(())
    }

    ///Actual41a9a0 post-principal415ed0/415f00 tail for this physical actor.
    pub fn release_match_roster(&mut self, slot: usize) -> Result<bool, MovementSessionError> {
        Ok(self.actor_mut(slot)?.release_match_roster())
    }

    pub fn set_match_phase(&mut self, slot: usize, phase: u32) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.set_match_phase(phase);
        Ok(())
    }

    pub fn emit_match_voice(&mut self, slot: usize, cue: u32) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| actor.emit_match_voice(cue))
    }

    /// Retain the actual actor's queued fixed-unity call at this FIFO boundary.
    pub fn emit_match_queued_cue(
        &mut self,
        slot: usize,
        cue: u32,
        priority: u32,
        banked: bool,
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| {
            actor.emit_match_queued_cue(cue, priority, banked)
        })
    }

    /// Apply velocity/wake values already computed by the recovered blast caller.
    /// Does not synthesize a launch, alter position or bypass mode/provider entry.
    pub fn set_motion(
        &mut self,
        slot: usize,
        velocity: MotionVelocity,
        wake_f4: u32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        actor
            .movement
            .words
            .body
            .contact
            .landing
            .set_velocity(velocity);
        actor.movement.words.body.contact.landing.wake_f4 = wake_f4;
        Ok(())
    }

    /// Direct facing write from the recovered blast/principal suffix.
    pub fn set_facing(&mut self, slot: usize, facing: i32) -> Result<(), MovementSessionError> {
        if !matches!(facing, -1 | 1) {
            return Err(MovementSessionError::Bounds("match facing"));
        }
        self.actor_mut(slot)?.movement.words.body.contact.word_1a0 = facing as u32;
        Ok(())
    }

    /// Replace already-bound roster/fall cells with a caller's recovered update.
    /// No new roster owner is manufactured. Previous committed notifications
    /// remain retained until the ordinary movement log lifecycle clears them.
    pub fn set_health(
        &mut self,
        slot: usize,
        health: MovementHealth,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        if actor.health.is_none() {
            return Err(MovementSessionError::Bounds("match health binding"));
        }
        actor.health = Some(health);
        Ok(())
    }

    /// Reuse the existing scalar419f60 consumer after the match computes damage.
    /// Preserve its context/force/clamp arithmetic and full notification payload.
    /// Request-capacity rejection changes neither health nor either request log,
    /// even if the enclosing match handles the error and commits other work.
    pub fn damage(
        &mut self,
        slot: usize,
        amount: i32,
        force: u32,
    ) -> Result<i32, MovementSessionError> {
        if self.actor(slot)?.health().is_none() {
            return Err(MovementSessionError::Bounds("match health binding"));
        }
        self.on_actor(slot, |actor| actor.apply_match_damage(amount, force))
    }

    /// Execute the existing supported entry, including provider/category/request
    /// ownership and any actual recovery voice draw from the shared streams.
    /// Unsupported entry/resource/capacity failures retain both actor and RNG.
    pub fn enter_mode(
        &mut self,
        slot: usize,
        terrain: MovementTerrain<'_>,
        mode: u32,
    ) -> Result<(), MovementSessionError> {
        let mut actor = *self.actor(slot)?;
        let mut random = self.owner.random;
        let mut words = *actor.words();
        actor
            .movement
            .transact(&mut words, terrain, |words, services| {
                services.enter_fall(words, mode, &mut random)
            })
            .map_err(|error| actor_error(slot, error))?;
        self.owner.actors[slot] = Some(actor);
        self.owner.random = random;
        Ok(())
    }

    /// Remove exactly one occupied physical slot. Return the complete outgoing
    /// provider/request/health owner for the match's explicit removal lifecycle.
    /// Never compact survivors or silently consume their queued observations.
    /// The match must cancel external controls targeting the removed slot.
    pub fn remove_actor(&mut self, slot: usize) -> Result<PreparedControl, MovementSessionError> {
        self.actor(slot)?;
        self.owner.actors[slot]
            .take()
            .ok_or(MovementSessionError::Bounds("match actor slot"))
    }

    pub(super) fn landing_mut(
        &mut self,
        slot: usize,
    ) -> Result<&mut crate::worm_landing::WormLandingWords, MovementSessionError> {
        Ok(&mut self.actor_mut(slot)?.movement.words.body.contact.landing)
    }

    /// Run one actor operation, reporting its error against that slot.
    pub(super) fn on_actor<R>(
        &mut self,
        slot: usize,
        operation: impl FnOnce(&mut PreparedControl) -> Result<R, PreparedControlError>,
    ) -> Result<R, MovementSessionError> {
        operation(self.actor_mut(slot)?)
            .map_err(|error| MovementSessionError::Actor { slot, error })
    }

    pub(super) fn actor_mut(
        &mut self,
        slot: usize,
    ) -> Result<&mut PreparedControl, MovementSessionError> {
        self.owner
            .actors
            .get_mut(slot)
            .and_then(Option::as_mut)
            .ok_or(MovementSessionError::Bounds("match actor slot"))
    }
}

fn actor_error(slot: usize, error: super::MovementPreparedError) -> MovementSessionError {
    MovementSessionError::Actor {
        slot,
        error: PreparedControlError::from(error),
    }
}

#[cfg(test)]
mod tests;
