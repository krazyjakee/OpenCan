//! Ordinary435b40 body,4509f0 physics and437cc0 selected fuse/impact owner.

use crate::angular_motion::{AngularMotionInput, angular_motion_words};
use crate::body_contact::{BodyContactParameters, body_contact};
use crate::fixed_word::FixedDivError;
use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::launch_motion::{LaunchMotionInput, LaunchMotionWords, launch_motion_words};
use crate::motion_forces::{MotionForceParameters, motion_forces};
use crate::motion_step::{MotionStepError, MotionVelocity, ballistic_motion_step};
use crate::motion_tail::{MotionTailStep, motion_tail};
use crate::random::{GameRandomStream, GameRandomStreams};
use crate::water_motion::{WaterMotionInput, WaterMotionProfile, water_motion};

mod contact;
pub use contact::{ProjectileContactEffect, ProjectileContactState};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BallisticProfile {
    pub force_velocity_percent: i32,
    pub force_wind_percent: i32,
    pub force_random_percent: i32,
    pub force_gravity_percent: i32,
    pub bounce_percent: i32,
    pub friction_percent: i32,
    pub collision_mask: u32,
    pub impact_detonation_mask: u32,
    pub primary_fuse_ms: i32,
    pub secondary_fuse_ms: i32,
    pub late_fuse_notice: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileForces {
    pub vertical: i32,
    pub horizontal: i32,
    pub friction_byte: u8,
    pub registry_counter: i32,
    pub registry_slot: i32,
    pub dry_boundary: i32,
    pub deletion_boundary: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactBody {
    /// Stable physical identity supplied by the match collision registry.
    pub slot: usize,
    pub category: u8,
    pub velocity: MotionVelocity,
}

/// The match owns the actual collision holders, their order and baseline
/// exclusions. Querying does not change a body position or perform rendering.
pub trait ProjectileContacts {
    type Error;
    fn prepare(&mut self, body: &BallisticBody) -> Result<(), Self::Error>;
    fn query(
        &mut self,
        body: &BallisticBody,
        position: GroundPosition,
    ) -> Result<Option<ContactBody>, Self::Error>;
    /// Store the independently thresholded contacted velocity after response.
    fn set_contact_velocity(&mut self, slot: usize, velocity: MotionVelocity);
    /// `414600` asks the contacted body's slot 10 before the mover's own
    /// `414200`. Only a worm (`418d30`) can answer nonzero for these movers;
    /// every other contacted class returns zero, which is `None` here.
    fn contacted_worm(&self, _hit: &ContactBody) -> Option<crate::moving_contact::ContactedWorm> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BallisticError<E> {
    AlreadyRemoved,
    UnsupportedCategory(u8),
    Contact(E),
    Sweep(MotionStepError<E>),
    Angular(FixedDivError),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BallisticReport {
    pub sweeps: u8,
    pub bounces: u8,
    pub exploded: bool,
    pub removed_below_boundary: bool,
    pub skipped_water: bool,
    pub water_changed: bool,
    /// One original1138 draw is consumed at the selected late-fuse boundary.
    /// The match resolves the nearest eligible actor for the presentation cue.
    pub late_fuse_notice: Option<u8>,
    /// The first secondary-fuse visit: 437f33's one-shot 390 latch queues the
    /// descriptor cc cue. The secondary word changes only on these visits and
    /// starts at its descriptor value, so the first visit needs no new state.
    pub secondary_fuse_started: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BallisticBody {
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub profile: BallisticProfile,
    pub collision_mask: u32,
    pub motion: LaunchMotionWords,
    pub primary_fuse_ms: i32,
    pub secondary_fuse_ms: i32,
    pub angular_velocity: i32,
    pub angular_phase: i32,
    pub active_force: u32,
    pub sleeping: u32,
    /// Raw common4138d0 body90/94. Held bodies skip4509f0 before wake or
    /// contacts, and414680 refuses their impulses without clearing damage.
    pub held_word: u32,
    /// Raw EC read by virtualE8/40a8a0, independent of held90.
    pub guard_ec: u32,
    pub impulse_scale: i32,
    pub wet_word: u32,
    pub enabled: bool,
    pub detonation_requested: bool,
    pub removed: bool,
    /// Original3a0/3a4 capture the incoming velocity before impact clears it.
    pub impact_velocity: MotionVelocity,
    pub contact: Option<ProjectileContactState>,
    notice_pending: bool,
}

impl BallisticBody {
    pub const fn notice_pending(&self) -> bool {
        self.notice_pending
    }
    /// Consume the already proved11-word launch packet. Both named weapons
    /// select raw body mode3. A zero descriptor fuse uses packetword10.
    pub fn new(packet: [u32; 11], profile: BallisticProfile, friction_byte: u8) -> Self {
        Self::new_with_mode(packet, profile, friction_byte, 3)
    }

    /// Original435b40 preserves base4138d0 contact words for mode2. The same
    /// force/sweep/contact/water owner advances this body; mode is not an alias
    /// for the bazooka's scheme-bounce branch.
    pub fn new_with_mode(
        packet: [u32; 11],
        profile: BallisticProfile,
        friction_byte: u8,
        mode: u32,
    ) -> Self {
        let bounce = if profile.bounce_percent == 0 {
            packet[9] as i32
        } else {
            profile.bounce_percent
        };
        let velocity = MotionVelocity::new(packet[4] as i32, packet[5] as i32);
        let motion = launch_motion_words(LaunchMotionInput {
            velocity,
            raw_mode: mode,
            scheme_31c: profile.force_velocity_percent,
            scheme_320: profile.force_wind_percent,
            scheme_328: profile.force_gravity_percent,
            scheme_350: bounce,
            scheme_354: profile.friction_percent,
            shared_9b84: friction_byte,
            base_b8: 0,
            base_bc: (i32::from(friction_byte) << 16) / 100,
        });
        Self {
            position: GroundPosition::new(packet[2] as i32, packet[3] as i32),
            velocity,
            profile,
            collision_mask: profile.collision_mask,
            motion,
            primary_fuse_ms: if profile.primary_fuse_ms == 0 {
                packet[10] as i32
            } else {
                profile.primary_fuse_ms
            },
            secondary_fuse_ms: profile.secondary_fuse_ms,
            angular_velocity: 0,
            angular_phase: 0,
            active_force: 0,
            sleeping: 0,
            held_word: 0,
            guard_ec: 0,
            impulse_scale: 0x10000,
            wet_word: 0,
            enabled: true,
            detonation_requested: false,
            removed: false,
            impact_velocity: MotionVelocity { x: 0, y: 0 },
            contact: (mode == 3).then_some(ProjectileContactState::initialized()),
            notice_pending: profile.late_fuse_notice,
        }
    }

    /// One accepted20ms update. The match stages this body, RNG and collision
    /// services together before calling; an error never authorizes a partial
    /// committed match tick. The original supported order is physics followed
    /// by the3ea fuse/impact handler, including boundary removal before blast.
    pub fn advance<C: ProjectileContacts>(
        &mut self,
        forces: ProjectileForces,
        random: &mut GameRandomStreams,
        contacts: &mut C,
    ) -> Result<BallisticReport, BallisticError<C::Error>> {
        let physics = self.advance_physics(forces, random, contacts)?;
        let mut report = self.advance_event(forces, random);
        report.sweeps = physics.sweeps;
        report.bounces = physics.bounces;
        report.skipped_water = physics.skipped_water;
        report.water_changed = physics.water_changed;
        Ok(report)
    }

    /// Original registry visit. The complete match runs all body physics before
    /// input/entity controls; fuse work is a separate3ea event stage below.
    pub fn advance_physics<C: ProjectileContacts>(
        &mut self,
        forces: ProjectileForces,
        random: &mut GameRandomStreams,
        contacts: &mut C,
    ) -> Result<BallisticReport, BallisticError<C::Error>> {
        self.advance_physics_with_contact(forces, contacts, |body, contacts, hit, edge| {
            Ok(body.respond_to_contact(hit, edge, random, contacts))
        })
    }

    /// The same physical sweep, with its immediate contact boundary borrowed
    /// by an installed family adapter. The callback owns the complete selected
    /// contact response and returns whether a base bounce occurred. It runs
    /// before another sweep or contacted-body query; it must not step physics.
    /// Held flight is skipped by the registry owner before entering this method.
    pub fn advance_physics_with_contact<C: ProjectileContacts>(
        &mut self,
        forces: ProjectileForces,
        contacts: &mut C,
        mut contact: impl FnMut(&mut Self, &mut C, ContactBody, u32) -> Result<bool, C::Error>,
    ) -> Result<BallisticReport, BallisticError<C::Error>> {
        if self.removed {
            return Err(BallisticError::AlreadyRemoved);
        }
        let mut report = BallisticReport::default();
        if !self.enabled || self.held_word != 0 {
            return Ok(report);
        }
        if forces.registry_counter.wrapping_add(forces.registry_slot) % 13 == 0
            || self.velocity.x != 0
            || self.velocity.y != 0
            || self.active_force != 0
            || self.wet_word != 0
        {
            self.sleeping = 0;
        }
        if self.enabled && self.sleeping == 0 {
            contacts.prepare(self).map_err(BallisticError::Contact)?;
            let previous_wet = self.wet_word;
            self.wet_word = 0;
            self.active_force = 0;
            let water = water_motion(
                WaterMotionInput {
                    position: self.position,
                    velocity: self.velocity,
                    mask: self.collision_mask,
                    previous_wet,
                    waterline: forces.dry_boundary,
                    vertical_force: forces.vertical,
                    profile: WaterMotionProfile::ORDINARY,
                },
                |position| contacts.query(self, position).map(|hit| hit.is_some()),
            )
            .map_err(BallisticError::Contact)?;
            self.position = water.position;
            self.velocity = water.velocity;
            self.wet_word = water.wet;
            report.skipped_water = water.skipped;
            report.water_changed = previous_wet != self.wet_word;
            if self.wet_word == 0 {
                let initial_velocity = self.velocity;
                let parameters = MotionForceParameters {
                    vertical: forces.vertical,
                    horizontal: forces.horizontal,
                    vertical_scale: self.motion.force_a8,
                    horizontal_scale: self.motion.force_a4,
                    velocity_scale: self.motion.force_a0,
                };
                let vertical = fixed_mul(parameters.vertical, parameters.vertical_scale);
                let support_first = initial_velocity.x == 0 && initial_velocity.y == 0;
                let mut force_queries = 0;
                let step = motion_forces(
                    self.position,
                    initial_velocity,
                    self.active_force,
                    parameters,
                    |x, y| {
                        if !support_first || force_queries != 0 {
                            self.velocity.y = initial_velocity.y.wrapping_add(vertical);
                        }
                        force_queries += 1;
                        contacts
                            .query(self, GroundPosition { x, y })
                            .map(|hit| hit.is_some())
                    },
                )
                .map_err(BallisticError::Contact)?;
                self.velocity = step.velocity;
                self.active_force = step.active_word;
            }
            let mut remaining = 0x1_0000;
            while report.sweeps < 2 && remaining != 0 {
                let step =
                    ballistic_motion_step(self.position, self.velocity, remaining, |x, y| {
                        contacts.query(self, GroundPosition { x, y })
                    })
                    .map_err(BallisticError::Sweep)?;
                self.position = step.position;
                remaining = step.remaining;
                report.sweeps += 1;
                if let Some(hit) = step.contact {
                    if hit.category >= 32 {
                        return Err(BallisticError::UnsupportedCategory(hit.category));
                    }
                    if contact(
                        self,
                        contacts,
                        hit,
                        step.edge_word.expect("checked sweep edge"),
                    )
                    .map_err(BallisticError::Contact)?
                    {
                        report.bounces += 1;
                    }
                }
            }
            let angular = angular_motion_words(AngularMotionInput {
                velocity: self.velocity,
                coefficient_98: 0x10_0000,
                previous_e0: self.angular_velocity,
                previous_d4: self.angular_phase,
            })
            .map_err(BallisticError::Angular)?;
            self.angular_velocity = angular.word_e0;
            self.angular_phase = angular.word_d4;
            self.velocity.x = self.velocity.x.clamp(-0x20_0000, 0x20_0000);
            self.velocity.y = self.velocity.y.clamp(-0x20_0000, 0x20_0000);
            let tail = motion_tail(
                MotionTailStep {
                    position: self.position,
                    velocity: self.velocity,
                    delta_f8: self.wet_word,
                    delta_fc: 0,
                    active_word: self.active_force,
                    sleep_word: self.sleeping,
                    query_word_128: 0,
                    mask_word_7c: self.collision_mask,
                },
                |position, _, _| contacts.query(self, position).map(|hit| hit.is_some()),
            )
            .map_err(BallisticError::Contact)?;
            self.velocity = tail.velocity;
            self.active_force = tail.active_word;
            self.sleeping = tail.sleep_word;
        }
        Ok(report)
    }

    /// Shared414680 virtual114. The full held90 word gates both scaled
    /// translational impulses and the unscaled angular increment. WakeF4,
    /// active100, contact exclusions and accumulated damage are not modified.
    pub fn add_impulse(&mut self, impulse: MotionVelocity, angular: i32) -> bool {
        if self.held_word != 0 {
            return false;
        }
        self.velocity.x = self
            .velocity
            .x
            .wrapping_add(fixed_mul(impulse.x, self.impulse_scale));
        self.velocity.y = self
            .velocity
            .y
            .wrapping_add(fixed_mul(impulse.y, self.impulse_scale));
        self.angular_velocity = self.angular_velocity.wrapping_add(angular);
        true
    }

    /// Accepted ordinary mode2/3 contact continuation. Family adapters may
    /// delegate here when their selected descriptor uses this exact response.
    /// Returns false for both early impact and exhausted-counter detonation.
    pub fn respond_to_contact<C: ProjectileContacts>(
        &mut self,
        hit: ContactBody,
        edge: u32,
        random: &mut GameRandomStreams,
        contacts: &mut C,
    ) -> bool {
        self.respond_to_contact_with_cue(hit, edge, random, contacts, |_| {})
    }

    /// The same continuation, reporting436537's post-continuation velocity
    /// to the mode3 contact cue BEFORE the base414600 response. Neither an
    /// early impact nor an exhausted-counter detonation reaches the cue.
    pub fn respond_to_contact_with_cue<C: ProjectileContacts>(
        &mut self,
        hit: ContactBody,
        edge: u32,
        random: &mut GameRandomStreams,
        contacts: &mut C,
        mut cue: impl FnMut(MotionVelocity),
    ) -> bool {
        if self.profile.impact_detonation_mask & (1_u32 << hit.category) != 0 {
            self.impact_velocity = self.velocity;
            self.detonation_requested = true;
            self.enabled = false;
            return false;
        }
        if let Some(contact) = &mut self.contact {
            match contact.contact(self.velocity, edge, random) {
                ProjectileContactEffect::Continue(velocity) => self.velocity = velocity,
                ProjectileContactEffect::Detonate => {
                    //4364ac returns before base414600 and the chance draw.
                    //It does not write3a0/3a4.
                    self.enabled = false;
                    self.detonation_requested = true;
                    return false;
                }
            }
        }
        cue(self.velocity);
        self.base_contact(hit, edge, contacts);
        true
    }

    /// `414600`'s first step: the contacted worm's `418d30`. These movers
    /// (projectile, mine, crate and oil-drum bodies) are never category 10 or
    /// 11, so only its `414330` momentum exchange can answer nonzero, which
    /// writes both bodies and skips the mover's own `414200`.
    fn contacted_side<C: ProjectileContacts>(
        &mut self,
        hit: ContactBody,
        edge: u32,
        contacts: &mut C,
    ) -> bool {
        use crate::moving_contact::{
            ContactMover, ContactedWormOutcome, MovingBody, contacted_worm_response,
        };
        let Some(worm) = contacts.contacted_worm(&hit) else {
            return false;
        };
        let mover = ContactMover {
            // Read only to test 10/11; no BallisticBody mover has either.
            category: 0,
            mode: 0,
            position: self.position,
            body: MovingBody {
                velocity: self.velocity,
                mass_94: self.impulse_scale,
                tangent_bc: self.motion.contact_bc,
            },
        };
        match contacted_worm_response(worm, mover, edge) {
            Ok(ContactedWormOutcome::Momentum(response)) => {
                self.velocity = response.mover;
                contacts.set_contact_velocity(hit.slot, response.contacted);
                true
            }
            // Bowl/Knock need a category-10/11 mover; an edge or mass the
            // original would fault on keeps the base response.
            _ => false,
        }
    }

    /// Shared414600 response only, after a family's selected prefix. This
    /// updates the same contacted physical slot and independent stop tests.
    pub fn base_contact<C: ProjectileContacts>(
        &mut self,
        hit: ContactBody,
        edge: u32,
        contacts: &mut C,
    ) {
        if self.contacted_side(hit, edge, contacts) {
            return;
        }
        let response = body_contact(
            self.velocity,
            hit.velocity,
            edge,
            0,
            BodyContactParameters {
                horizontal_scale: self.motion.contact_b4,
                vertical_scale: self.motion.contact_b8,
                tangent_scale: self.motion.contact_bc,
            },
        )
        .expect("responseword0 is the supported ordinary-body path");
        self.velocity = response.velocity;
        contacts.set_contact_velocity(hit.slot, response.contact_velocity);
    }

    /// Original414200 nonzero88 branch, selected by the current family state
    /// (e.g. an armed mine). Reuse the checked414090 diagonal position service
    /// and the SAME contact registry/baseline; a query error publishes no body
    /// words. The enclosing match retains external observations transactionally.
    pub fn base_contact_with_position<C: ProjectileContacts>(
        &mut self,
        hit: ContactBody,
        edge: u32,
        response_word: u32,
        contacts: &mut C,
    ) -> Result<(), crate::body_contact::BodyPositionError<C::Error>> {
        use crate::body_contact::{BodyPositionWords, body_contact_position};
        if self.contacted_side(hit, edge, contacts) {
            return Ok(());
        }
        let response = body_contact_position(
            BodyPositionWords {
                position: self.position,
                wake_f4: self.sleeping,
                velocity: self.velocity,
                contact_velocity: hit.velocity,
            },
            edge,
            response_word,
            BodyContactParameters {
                horizontal_scale: self.motion.contact_b4,
                vertical_scale: self.motion.contact_b8,
                tangent_scale: self.motion.contact_bc,
            },
            |_, requested| contacts.query(self, requested).map(|hit| hit.is_none()),
        )?;
        self.position = response.position;
        self.sleeping = response.wake_f4;
        self.velocity = response.velocity;
        contacts.set_contact_velocity(hit.slot, response.contact_velocity);
        Ok(())
    }

    /// Original437cc0 event visit after registry physics and worm controls.
    /// The enclosing owner never dispatches a removed body's handler again.
    pub fn advance_event(
        &mut self,
        forces: ProjectileForces,
        random: &mut GameRandomStreams,
    ) -> BallisticReport {
        self.advance_event_with_fuse_policy(forces, random, None)
    }

    ///Same common event chronology, with an installed stopped-only secondary
    ///timer rule supplied by its checked family. This adds no tick or stream.
    pub fn advance_event_with_fuse_policy(
        &mut self,
        forces: ProjectileForces,
        random: &mut GameRandomStreams,
        policy: Option<crate::placed_explosives::SharedFusePolicy>,
    ) -> BallisticReport {
        let mut report = BallisticReport::default();
        //437cc0 applies two1138 draws on an active dry body even when the
        // selected random-amplitude descriptor is zero. Keep draw order before
        // fuse notice and the eventual blast-power variation draw.
        if self.wet_word == 0
            && (self.velocity.x != 0 || self.velocity.y != 0 || self.active_force != 0)
        {
            let x = random.next_u32(GameRandomStream::State1138);
            let y = random.next_u32(GameRandomStream::State1138);
            let perturb = |draw: u32| {
                self.profile
                    .force_random_percent
                    .wrapping_mul(((draw >> 8 & 0xffff) as i32).wrapping_sub(0x8000))
                    / 100
            };
            self.velocity.x = self.velocity.x.wrapping_add(perturb(x));
            self.velocity.y = self.velocity.y.wrapping_add(perturb(y));
        }
        let old_primary = self.primary_fuse_ms;
        let old_secondary = self.secondary_fuse_ms;
        if let Some(policy) = policy {
            let fuses = crate::placed_explosives::advance_shared_fuses(
                self.primary_fuse_ms,
                self.secondary_fuse_ms,
                self.wet_word != 0,
                self.velocity.x != 0
                    || self.velocity.y != 0
                    || self.active_force != 0
                    || self.wet_word != 0,
                policy,
            );
            self.primary_fuse_ms = fuses.primary_ms;
            self.secondary_fuse_ms = fuses.secondary_ms;
            self.detonation_requested |= fuses.request_detonation;
            report.secondary_fuse_started =
                fuses.secondary_visited && old_secondary == self.profile.secondary_fuse_ms;
            if fuses.primary_visited
                && old_primary != 0
                && self.primary_fuse_ms < 800
                && self.notice_pending
            {
                let draw = random.next_u32(GameRandomStream::State1138);
                report.late_fuse_notice = Some(((draw >> 16 & 0xff) % 3) as u8);
                self.notice_pending = false;
            }
        } else {
            if self.wet_word == 0 && self.primary_fuse_ms != 0 {
                self.primary_fuse_ms = self.primary_fuse_ms.wrapping_sub(20).max(0);
                if self.primary_fuse_ms < 800 && self.notice_pending {
                    let draw = random.next_u32(GameRandomStream::State1138);
                    report.late_fuse_notice = Some(((draw >> 16 & 0xff) % 3) as u8);
                    self.notice_pending = false;
                }
            } else if self.wet_word == 0 && self.secondary_fuse_ms != 0 {
                report.secondary_fuse_started = old_secondary == self.profile.secondary_fuse_ms;
                self.secondary_fuse_ms = self.secondary_fuse_ms.wrapping_sub(20).max(0);
            } else if self.wet_word == 0 {
                self.detonation_requested = true;
            }
        }
        if (self.position.x >> 16).wrapping_sub(960).wrapping_abs() / 25 > 499 {
            self.detonation_requested = true;
        }
        if (self.position.y >> 16) >= forces.deletion_boundary {
            self.removed = true;
            report.removed_below_boundary = true;
        } else if self.detonation_requested {
            self.removed = true;
            report.exploded = true;
        } else if self.wet_word != 0 {
            //437cc0 first-submerge suffix follows boundary/terminal removal.
            self.collision_mask = 0x40_0000;
        }
        report
    }
}
