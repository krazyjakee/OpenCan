//! Actual animal-family adapter over the common transaction's borrowed body.
//! ROOT implements only these body/service primitives on NormalAnimalContext.

use super::super::animal_host::NormalAnimalContext;
use super::AnimalSettings;
use w2_sim::animal_weapons::{
    AnimalContactAction, AnimalFuseAction, AnimalGait, AnimalMovementHost, AnimalPhase,
    AnimalRemoteIntent, AnimalState, Steering, advance_animal_fuse, animal_contact_action,
    animal_contact_motion, animal_flight_particle, animal_flight_velocity, animal_phase_marker,
};
use w2_sim::cluster_weapons::RemoteSelector;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::ContactBody;
use w2_sim::random::GameRandomStream;

pub(in crate::hotseat_match::engine) struct NormalAnimalBody<'a> {
    pub settings: &'a AnimalSettings,
    pub state: &'a mut AnimalState,
    /// Original packet168 identity, supplied by the common registry entry.
    pub packet_owner: u32,
}

impl NormalAnimalBody<'_> {
    ///All six direct primary templates use animation kind6 and omit37bb0's
    ///bit24 particle flag. This replaces their shared event prelude exactly
    ///once after physical stepping; active bodies draw twice even at0% jitter.
    pub fn advance_prelude(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        self.state.animation_phase = self
            .state
            .animation_phase
            .wrapping_add(self.state.animation_rate / 25);
        let environment = host.environment();
        if environment.active && !environment.wet && !environment.guard_e8 {
            let x = host.next_random(GameRandomStream::State1138)?;
            let y = host.next_random(GameRandomStream::State1138)?;
            let percent = self.settings.ballistic.force_random_percent;
            let perturb = |draw: u32| {
                percent.wrapping_mul(((draw >> 8 & 0xffff) as i32).wrapping_sub(0x8000)) / 100
            };
            host.add_velocity(w2_sim::motion_step::MotionVelocity::new(
                perturb(x),
                perturb(y),
            ))?;
        }
        Ok(())
    }

    ///4363a0's mode4 branch in the SAME common physics contact callback.
    pub fn contact(
        &mut self,
        contact: ContactBody,
        edge: u32,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<bool, String> {
        let incoming = host.body().velocity;
        self.state.contact_motion_rate = self
            .state
            .contact_motion_rate
            .wrapping_add(animal_contact_motion(incoming));
        if animal_contact_action(
            self.state.phase,
            self.settings.ballistic.impact_detonation_mask,
            contact.category,
        ) == AnimalContactAction::Detonate
        {
            let body = host.body_mut();
            body.enabled = false;
            body.detonation_requested = true;
            body.impact_velocity = incoming;
            return Ok(false);
        }
        let position = host.position();
        if !host.accept_position(GroundPosition::new(
            position.x,
            position.y.wrapping_add(1 << 16),
        ))? {
            host.body_mut().velocity = w2_sim::motion_step::MotionVelocity { x: 0, y: 0 };
            return Ok(false);
        }
        host.accept_position(position)?;
        let before_base = host.body().velocity;
        host.base_contact(contact, edge)?;
        host.with_random(|random| {
            self.state.finish_contact(before_base, random);
            Ok(true)
        })
    }

    /// Called once instead of ordinary mode3's timer branch, after the common
    ///437cc0 prelude and before boundary/owner/family movement/suffix handling.
    pub fn advance_fuse(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        let environment = host.environment();
        let body = host.body_mut();
        let outcome = advance_animal_fuse(
            self.state.phase,
            self.settings.flight_words[0] != 0,
            environment.wet,
            environment.active,
            self.settings.secondary_requires_rest,
            &mut body.primary_fuse_ms,
            &mut body.secondary_fuse_ms,
            &mut self.state.secondary_cue_started,
        );
        if outcome.stop_primary_loop {
            host.stop_loop()?;
        }
        if outcome.start_secondary_cue {
            host.sound(self.settings.secondary_fuse_cue, 4)?;
        }
        match outcome.action {
            AnimalFuseAction::None => Ok(()),
            AnimalFuseAction::RetireFlight => self.retire_flight(host),
            AnimalFuseAction::Detonate => host.request_detonation(),
        }
    }

    ///437cc0 after horizontal guard and BEFORE deletion-boundary removal.
    ///A wet flying body restores owner input even if deletion follows later.
    pub fn before_deletion_check(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        if self.state.phase != AnimalPhase::Ground {
            host.phase_marker(animal_phase_marker(host.position()))?;
        }
        if host.body().wet_word != 0 && self.state.phase == AnimalPhase::Flight {
            self.retire_flight(host)?;
        }
        Ok(())
    }

    /// Existing qualified40b owner/epoch/turn admission calls this before
    /// ordinary charge admission, including when that owner's stock is zero.
    pub fn remote(
        &mut self,
        event_owner: u32,
        selector: &mut RemoteSelector,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<AnimalRemoteIntent, String> {
        let wet = host.body().wet_word != 0;
        let intent = host.with_random(|random| {
            Ok(self.state.remote_intent(
                selector,
                self.packet_owner,
                event_owner,
                wet,
                self.settings.flight_words[0] != 0,
                random,
            ))
        })?;
        match intent {
            AnimalRemoteIntent::BeginFlight => self.begin_flight(host)?,
            AnimalRemoteIntent::RetireFlight => self.retire_flight(host)?,
            AnimalRemoteIntent::Detonate => host.request_detonation()?,
            AnimalRemoteIntent::ReplaceFuse { milliseconds } => {
                host.body_mut().primary_fuse_ms = milliseconds
            }
            AnimalRemoteIntent::Ignored => {}
        }
        Ok(intent)
    }

    pub fn steer(&mut self, event_owner: u32, steering: Steering) -> bool {
        self.state.steer(self.packet_owner, event_owner, steering)
    }

    pub fn begin_flight(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        host.body_mut().velocity = w2_sim::motion_step::MotionVelocity { x: 0, y: 0 };
        self.state.steering_word = 0;
        self.state.animation_phase = 0;
        self.state.phase = AnimalPhase::Flight;
        host.set_held(true);
        if self.packet_owner != 0 {
            host.owner_input_request(0x42a, self.packet_owner)?;
        }
        if self.settings.flight_words[2] != 0 {
            host.sound(self.settings.flight_words[2], 5)?;
        }
        if self.settings.flight_words[3] != 0 {
            host.stop_loop()?;
            host.start_loop(self.settings.flight_words[3])?;
        }
        Ok(())
    }

    pub fn retire_flight(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        let result = self
            .state
            .retire_flight(self.packet_owner, host.body().velocity);
        host.body_mut().velocity = result.velocity;
        host.set_held(false);
        if result.restore_owner_input {
            host.owner_input_request(0x42b, self.packet_owner)?;
        }
        if self.settings.flight_words[3] != 0 {
            host.stop_loop()?;
        }
        Ok(())
    }

    ///437cc0's surviving mode4 branch, after its existing owner-group check.
    /// Retired flight uses the ground helper until its next contact detonates.
    pub fn advance_motion(
        &mut self,
        host: &mut NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        if self.state.phase != AnimalPhase::Flight {
            return self.state.walk(
                AnimalGait::from_words(self.settings.mode4_words),
                host.environment(),
                host,
            );
        }
        let velocity = animal_flight_velocity(self.state.steering_word);
        host.body_mut().velocity = velocity;
        let position = host.position();
        let candidate = GroundPosition::new(
            position.x.wrapping_add(velocity.x),
            position.y.wrapping_add(velocity.y),
        );
        if !host.accept_position(candidate)? {
            host.request_detonation()?;
        }
        if candidate.y >> 16 >= host.environment().waterline {
            self.retire_flight(host)?;
        }
        let mut draws = [0; 4];
        for draw in &mut draws {
            *draw = host.next_random(GameRandomStream::State113c)?;
        }
        host.particle(animal_flight_particle(candidate, draws))
    }
}
