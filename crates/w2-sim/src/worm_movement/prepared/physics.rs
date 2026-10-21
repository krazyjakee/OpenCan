//! Concrete single-terrain physics stage for the selected movement owner.

use super::{
    MovementPreparedError, MovementPreparedServices, PreparedControl, PreparedControlError,
};
use crate::dry_motion_update::{
    AttachedMotionRoute, DryMotionError, DryMotionOutcome, DryMotionRegistryWords,
    DryMotionServices, DryMotionWords, WaterMotionEvent, WetMotionRoute, motion_update_routed,
};
use crate::ground_step::{GroundPosition, GroundStep};
use crate::motion_step::MotionVelocity;
use crate::movement_contact::{
    MovementContactContext, MovementContactOutcome, MovementContactServices, movement_contact,
};
use crate::provider_phase::ProviderPhaseState;
use crate::random::GameRandomStreams;
use crate::worm_landing::{WormLandingServices, WormLandingWords};
use crate::worm_movement::{
    MovementContact, MovementObstacle, MovementTerrain, ObstacleOwner, WormControlWords,
    WormMovementServices, WormMovementWords,
};
use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

/// Supplied immutable terrain body, with distinct raw registry category and
/// virtual+50 class domains. This profile requires zero body velocity and the
/// ordinary contacted virtual+28 zero-return contract. Neither number is a
/// universal inferred terrain class/category or a spawn default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementTerrainBody {
    pub category: u32,
    pub class_word_50: u32,
    pub velocity: MotionVelocity,
}

impl PreparedControl {
    /// Run exactly one original body-kernel visit before the control stage.
    /// Whole actor/control/provider/request and supplied RNG owners stage
    /// together. A late entry, sound, contact or arithmetic error publishes none.
    /// This pixel single-terrain profile is explicit; it never substitutes for
    /// other holder shapes or a mutable multi-body registration/cache profile.
    pub fn registry_step(
        &mut self,
        terrain: MovementTerrain<'_>,
        body: MovementTerrainBody,
        registry: DryMotionRegistryWords,
        random: &mut GameRandomStreams,
    ) -> Result<DryMotionOutcome<()>, PreparedControlError> {
        self.registry_step_contacts(terrain, body, registry, random, false, None)
    }

    /// Normal match opt-in to the same body kernel's recovered450700 water
    /// branch. Constructor4138d0 supplies its explicit ordinary drag/skip words.
    pub fn registry_match_step(
        &mut self,
        terrain: MovementTerrain<'_>,
        body: MovementTerrainBody,
        registry: DryMotionRegistryWords,
        random: &mut GameRandomStreams,
    ) -> Result<DryMotionOutcome<()>, PreparedControlError> {
        self.registry_step_contacts(terrain, body, registry, random, true, None)
    }

    /// The match body kernel against the terrain's obstacle view. A contacted
    /// worm or mine answers through its slot 10 (`418d30`/`452300`) and the
    /// changes to the other worm land in `contacts.others` at once, as the
    /// original's synchronous handlers do; world-body velocity writes are
    /// queued in `contacts.world` for the match to apply.
    pub fn registry_match_step_contacts(
        &mut self,
        terrain: MovementTerrain<'_>,
        body: MovementTerrainBody,
        registry: DryMotionRegistryWords,
        random: &mut GameRandomStreams,
        contacts: RegistryContacts<'_>,
    ) -> Result<DryMotionOutcome<()>, PreparedControlError> {
        self.registry_step_contacts(terrain, body, registry, random, true, Some(contacts))
    }

    fn registry_step_contacts(
        &mut self,
        terrain: MovementTerrain<'_>,
        body: MovementTerrainBody,
        registry: DryMotionRegistryWords,
        random: &mut GameRandomStreams,
        with_water: bool,
        contacts: Option<RegistryContacts<'_>>,
    ) -> Result<DryMotionOutcome<()>, PreparedControlError> {
        if body.category >= 32 || body.velocity != (MotionVelocity { x: 0, y: 0 }) {
            return Err(PreparedControlError::unsupported("static terrain body"));
        }
        if self.movement.context_9d1d != registry.context_9d1d {
            return Err(PreparedControlError::unsupported(
                "registry/entry context binding",
            ));
        }
        let mut staged = *self;
        let mut words = *staged.words();
        let mut next_random = *random;
        let constraint = &mut staged.constraint;
        let tools = &mut staged.tools;
        let result = staged
            .movement
            .transact(&mut words, terrain, |words, prepared| {
                let obstacles = terrain.obstacles();
                let mut services = PhysicsServices {
                    prepared,
                    body,
                    control: &mut words.control,
                    provider: &mut words.provider,
                    contact_velocity: body.velocity,
                    cached: None,
                    excluded: false,
                    constraint,
                    tools,
                    registry: RegistryHook {
                        obstacles,
                        hit: None,
                        answered: false,
                        contacts,
                        terrain,
                    },
                };
                let response =
                    |actor: &mut DryMotionWords,
                     edge: u32,
                     registry: &DryMotionRegistryWords,
                     services: &mut PhysicsServices<'_, '_, '_>| {
                        let mut movement = WormMovementWords {
                            body: *actor,
                            control: *services.control,
                            provider: *services.provider,
                        };
                        let mut contact_velocity = movement.body.contact.contact_velocity;
                        let context = MovementContactContext {
                            raw_edge: edge,
                            contacted_class: services.registry.contacted_class(services.body),
                            context_9d1d: registry.context_9d1d,
                            accepted_counter_268: registry.accepted_counter_268,
                        };
                        //418f60 enters7d from detached72 BEFORE selecting
                        //the damageable fall enclosure for this SAME contact.
                        if movement.body.contact.landing.entry.word_8c == 0x72 {
                            WormMovementServices::enter(services.prepared, &mut movement, 0x7d)?;
                        }
                        let result =
                            if matches!(movement.body.contact.landing.entry.word_8c, 0x7c..=0x7e) {
                                super::fall::fall_contact(
                                    &mut movement,
                                    &mut contact_velocity,
                                    context,
                                    staged.health.as_mut().ok_or(DryMotionError::Service(
                                        MovementPreparedError::UnsupportedProfile(
                                            "unbound fall health",
                                        ),
                                    ))?,
                                    &mut staged.health_requests,
                                    &mut next_random,
                                    &mut services.registry,
                                    services.prepared,
                                )?
                            } else {
                                movement_contact(
                                    &mut movement,
                                    &mut contact_velocity,
                                    context,
                                    &mut next_random,
                                    &mut services.registry,
                                    services.prepared,
                                )
                                .map_err(DryMotionError::MovementContact)?
                            };
                        *actor = movement.body;
                        *services.control = movement.control;
                        *services.provider = movement.provider;
                        actor.contact.contact_velocity = contact_velocity;
                        Ok(result == MovementContactOutcome::Reflected)
                    };
                let water = with_water.then_some(WetMotionRoute {
                    profile: crate::water_motion::WaterMotionProfile::ORDINARY,
                    notify: water_notification,
                });
                let attached = (with_water && words.body.contact.landing.entry.word_104 != 0)
                    .then_some(AttachedMotionRoute {
                        coefficient_c0: attached_c0,
                        sweep: attached_sweep,
                        contact: attached_contact,
                        finish: attached_finish,
                    });
                let updated = motion_update_routed(
                    &mut words.body,
                    registry,
                    &mut services,
                    water,
                    attached,
                    response,
                );
                updated.map_err(PreparedControlError::Physics)
            })?;
        let result = match result {
            DryMotionOutcome::UnsupportedContact { raw_edge, .. } => {
                return Err(PreparedControlError::UnavailableContact(raw_edge));
            }
            DryMotionOutcome::Skipped(skip) => DryMotionOutcome::Skipped(skip),
            DryMotionOutcome::Updated(progress) => DryMotionOutcome::Updated(progress),
        };
        *self = staged;
        *random = next_random;
        Ok(result)
    }
}

fn water_notification(
    event: WaterMotionEvent,
    actor: &mut DryMotionWords,
    services: &mut PhysicsServices<'_, '_, '_>,
) -> Result<(), MovementPreparedError> {
    match event {
        WaterMotionEvent::Changed => {
            let landing = actor.contact.landing;
            let gain = landing
                .velocity_x
                .wrapping_abs()
                .wrapping_add(landing.entry.velocity_y.wrapping_abs())
                / 5;
            // Rust committed-presentation DTO11: raw team/effect19/gain. The
            // original414980 +38 callback changes no gameplay state or RNG.
            services.prepared.owner.emit(
                11,
                [
                    landing.entry.word_134,
                    0x19,
                    gain.wrapping_add(0x8000) as u32,
                ],
            )
        }
        WaterMotionEvent::Skipped => {
            //418a50 first calls414960, then enters7e unless already there.
            // Its shared30c4 presentation notification is represented by this
            // committed request, rather than a second simulation controller.
            services
                .prepared
                .owner
                .emit(11, [actor.contact.landing.entry.word_134, 0x1a, 0x10000])?;
            if actor.contact.landing.entry.word_8c != 0x7e {
                let mut words = WormMovementWords {
                    body: *actor,
                    control: *services.control,
                    provider: *services.provider,
                };
                services.prepared.enter(&mut words, 0x7e)?;
                *actor = words.body;
                *services.control = words.control;
                *services.provider = words.provider;
            }
            Ok(())
        }
    }
}

struct PhysicsServices<'a, 'b, 'c> {
    prepared: &'a mut MovementPreparedServices<'b, 'c>,
    body: MovementTerrainBody,
    control: &'a mut WormControlWords,
    provider: &'a mut ProviderPhaseState,
    contact_velocity: MotionVelocity,
    cached: Option<(GroundPosition, u32, u32)>,
    excluded: bool,
    constraint: &'a mut crate::mobility_tools::constraint::ConstraintState,
    tools: &'a mut super::MatchToolWords,
    registry: RegistryHook<'a>,
}

/// Bound on queued world-body velocity writes from one tick (import policy).
pub const MAX_WORLD_CONTACT_EFFECTS: usize = 96;

/// World-body velocity writes made by worm contacts, in order, for the match
/// to apply to its own bodies. The latest write for a key wins.
#[derive(Clone, Copy, Debug)]
pub struct WorldContactEffects {
    entries: [(usize, MotionVelocity); MAX_WORLD_CONTACT_EFFECTS],
    len: usize,
    overflowed: bool,
}

impl Default for WorldContactEffects {
    fn default() -> Self {
        Self {
            entries: [(0, MotionVelocity { x: 0, y: 0 }); MAX_WORLD_CONTACT_EFFECTS],
            len: 0,
            overflowed: false,
        }
    }
}

impl WorldContactEffects {
    pub fn entries(&self) -> &[(usize, MotionVelocity)] {
        &self.entries[..self.len]
    }

    /// A write past capacity; the match must reject the tick.
    pub const fn overflowed(&self) -> bool {
        self.overflowed
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.overflowed = false;
    }

    fn push(&mut self, key: usize, velocity: MotionVelocity) -> Result<(), MovementPreparedError> {
        let entry = self
            .entries
            .get_mut(self.len)
            .ok_or(MovementPreparedError::RequestsFull)?;
        *entry = (key, velocity);
        self.len += 1;
        Ok(())
    }

    fn latest(&self, key: usize) -> Option<MotionVelocity> {
        self.entries()
            .iter()
            .rev()
            .find(|entry| entry.0 == key)
            .map(|entry| entry.1)
    }
}

/// The other registry owners a worm's sweep may change: the session's other
/// worms (the moving worm's own slot is empty while it visits) and the queue
/// of world-body velocity writes.
pub struct RegistryContacts<'a> {
    pub others: &'a mut [Option<PreparedControl>],
    pub world: &'a mut WorldContactEffects,
}

/// The contacted side of one visit's sweep contacts.
struct RegistryHook<'a> {
    obstacles: &'a [MovementObstacle<'a>],
    hit: Option<MovementContact>,
    /// The contacted body's slot 10 answered this response; its own changes
    /// are already made, so the base contacted-velocity write is skipped.
    answered: bool,
    contacts: Option<RegistryContacts<'a>>,
    terrain: MovementTerrain<'a>,
}

impl RegistryHook<'_> {
    fn obstacle(&self, contact: MovementContact) -> Option<&MovementObstacle<'_>> {
        match contact {
            MovementContact::Obstacle(index) => self.obstacles.get(index),
            MovementContact::Terrain => None,
        }
    }

    fn live_worm(&self, slot: usize) -> Option<&PreparedControl> {
        self.contacts.as_ref()?.others.get(slot)?.as_ref()
    }

    /// A worm whose category or enable word changed during this visit has
    /// left the bucket the snapshot recorded, as the original re-registers it.
    fn admits(&self, index: usize) -> bool {
        let Some(obstacle) = self.obstacles.get(index) else {
            return false;
        };
        match obstacle.owner {
            ObstacleOwner::Worm(slot) => self.contacts.as_ref().is_none_or(|_| {
                self.live_worm(slot).is_some_and(|actor| {
                    let body = actor.words().body;
                    body.word_84 != 0
                        && body.contact.landing.entry.word_78 == u32::from(obstacle.category)
                })
            }),
            ObstacleOwner::World(_) => true,
        }
    }

    /// The class the worm's `418f60` prefix reads through virtual `+0x50`:
    /// a body's registry category, or the terrain body's own class word.
    fn contacted_class(&self, terrain: MovementTerrainBody) -> u32 {
        self.hit
            .and_then(|contact| self.obstacle(contact))
            .map_or(terrain.class_word_50, |obstacle| {
                u32::from(obstacle.category)
            })
    }

    fn velocity(&self, contact: MovementContact, terrain: MotionVelocity) -> MotionVelocity {
        let Some(obstacle) = self.obstacle(contact) else {
            return terrain;
        };
        match obstacle.owner {
            ObstacleOwner::Worm(slot) => self.live_worm(slot).map_or(obstacle.velocity, |actor| {
                let landing = actor.words().body.contact.landing;
                landing.velocity()
            }),
            ObstacleOwner::World(key) => self
                .contacts
                .as_ref()
                .and_then(|contacts| contacts.world.latest(key))
                .unwrap_or(obstacle.velocity),
        }
    }

    fn write_velocity(
        &mut self,
        owner: ObstacleOwner,
        velocity: MotionVelocity,
    ) -> Result<(), MovementPreparedError> {
        let Some(contacts) = self.contacts.as_mut() else {
            return Ok(());
        };
        match owner {
            ObstacleOwner::Worm(slot) => {
                if let Some(Some(actor)) = contacts.others.get_mut(slot) {
                    let landing = &mut actor.movement.words.body.contact.landing;
                    landing.set_velocity(velocity);
                }
                Ok(())
            }
            ObstacleOwner::World(key) => contacts.world.push(key, velocity),
        }
    }

    /// `418d30` bowling: `+0x114(vx, 0, 0)`, the mover's mode when it differs,
    /// then one `45ca70` draw for the team speech that replaces `+0x318`.
    fn bowl(
        &mut self,
        slot: usize,
        velocity_x: i32,
        mode: Option<u32>,
        random: &mut GameRandomStreams,
    ) -> Result<(), MovementPreparedError> {
        let terrain = self.terrain;
        let Some(contacts) = self.contacts.as_mut() else {
            return Ok(());
        };
        let Some(Some(actor)) = contacts.others.get_mut(slot) else {
            return Ok(());
        };
        if actor.movement.words.body.word_90 == 0 {
            let scale = actor.movement.words.control.word_94;
            let landing = &mut actor.movement.words.body.contact.landing;
            landing.velocity_x = landing
                .velocity_x
                .wrapping_add(crate::fixed_word::fixed_mul(velocity_x, scale));
        }
        if let Some(mode) = mode {
            enter_other(actor, terrain, mode, random)?;
        }
        let cue = (random.next_u32(crate::random::GameRandomStream::State1138) & 0xff) % 3 + 0x26;
        let team = actor.movement.words.body.contact.landing.entry.word_134;
        actor.movement.emit(9, [team, cue, 1])
    }

    /// `418d30` parachute knock: mode `7d`, then `+0x100(0, vy)`.
    fn knock(
        &mut self,
        slot: usize,
        velocity_y: i32,
        random: &mut GameRandomStreams,
    ) -> Result<(), MovementPreparedError> {
        let terrain = self.terrain;
        let Some(contacts) = self.contacts.as_mut() else {
            return Ok(());
        };
        let Some(Some(actor)) = contacts.others.get_mut(slot) else {
            return Ok(());
        };
        if actor.movement.words.body.contact.landing.entry.word_8c != 0x7d {
            enter_other(actor, terrain, 0x7d, random)?;
        }
        let landing = &mut actor.movement.words.body.contact.landing;
        landing.velocity_x = 0;
        landing.entry.velocity_y = velocity_y;
        Ok(())
    }
}

/// Full state entry of another worm through its own prepared services, with
/// the moving worm's staged RNG so draw order matches the original handler.
fn enter_other(
    actor: &mut PreparedControl,
    terrain: MovementTerrain<'_>,
    mode: u32,
    random: &mut GameRandomStreams,
) -> Result<(), MovementPreparedError> {
    let mut words = *actor.words();
    actor
        .movement
        .transact(&mut words, terrain, |words, services| {
            services.enter_fall(words, mode, random)
        })
}

impl crate::movement_contact::ContactedSlot10<MovementPreparedError> for RegistryHook<'_> {
    fn respond(
        &mut self,
        words: &WormMovementWords,
        raw_edge: u32,
        contact_velocity: &mut MotionVelocity,
        random: &mut GameRandomStreams,
    ) -> Result<Option<MotionVelocity>, MovementPreparedError> {
        use crate::moving_contact::{
            ContactMover, ContactedWorm, ContactedWormOutcome, MovingBody, contacted_worm_response,
            moving_body_contact,
        };
        self.answered = false;
        let Some(contact) = self.hit else {
            return Ok(None);
        };
        let Some(obstacle) = self.obstacle(contact).copied() else {
            return Ok(None);
        };
        let landing = words.body.contact.landing;
        let mover_velocity = landing.velocity();
        let mover_body = MovingBody {
            velocity: mover_velocity,
            mass_94: words.control.word_94,
            tangent_bc: words.body.contact.parameters.tangent_scale,
        };
        let fault = |_| MovementPreparedError::UnsupportedProfile("contacted body response");
        let mover = match obstacle.owner {
            ObstacleOwner::Worm(slot) => {
                let (mode, position, body) = match self.live_worm(slot) {
                    Some(actor) => {
                        let words = actor.words();
                        let live = words.body.contact.landing;
                        (
                            live.entry.word_8c,
                            live.position,
                            MovingBody {
                                velocity: live.velocity(),
                                mass_94: words.control.word_94,
                                tangent_bc: words.body.contact.parameters.tangent_scale,
                            },
                        )
                    }
                    None => (
                        obstacle.mode,
                        obstacle.position,
                        MovingBody {
                            velocity: obstacle.velocity,
                            mass_94: obstacle.mass_94,
                            tangent_bc: obstacle.tangent_bc,
                        },
                    ),
                };
                let outcome = contacted_worm_response(
                    ContactedWorm {
                        mode,
                        position,
                        body,
                    },
                    ContactMover {
                        category: landing.entry.word_78,
                        mode: landing.entry.word_8c,
                        position: landing.position,
                        body: mover_body,
                    },
                    raw_edge,
                )
                .map_err(fault)?;
                match outcome {
                    ContactedWormOutcome::Base => return Ok(None),
                    ContactedWormOutcome::Momentum(response) => {
                        self.write_velocity(obstacle.owner, response.contacted)?;
                        *contact_velocity = response.contacted;
                        response.mover
                    }
                    ContactedWormOutcome::Bowl { velocity_x, mode } => {
                        self.bowl(slot, velocity_x, mode, random)?;
                        *contact_velocity = self.velocity(contact, *contact_velocity);
                        mover_velocity
                    }
                    ContactedWormOutcome::Knock { velocity_y } => {
                        self.knock(slot, velocity_y, random)?;
                        *contact_velocity = self.velocity(contact, *contact_velocity);
                        mover_velocity
                    }
                }
            }
            ObstacleOwner::World(_) if obstacle.mine => {
                let response = moving_body_contact(
                    MovingBody {
                        velocity: self.velocity(contact, obstacle.velocity),
                        mass_94: obstacle.mass_94,
                        tangent_bc: obstacle.tangent_bc,
                    },
                    mover_body,
                    raw_edge,
                )
                .map_err(fault)?;
                self.write_velocity(obstacle.owner, response.contacted)?;
                *contact_velocity = response.contacted;
                response.mover
            }
            ObstacleOwner::World(_) => return Ok(None),
        };
        self.answered = true;
        Ok(Some(mover))
    }
}

///A short-lived view into this very body update, not another retained host or
///constraint. FC/allocation are outside451150; segment/velocity stores reach
///the same PreparedControl fields used by public match services and rollback.
struct AttachedPhysics<'a, 'b, 'c, 'd> {
    body: &'a mut DryMotionWords,
    services: &'a mut PhysicsServices<'b, 'c, 'd>,
}
use crate::mobility_tools::constraint::{
    ConstraintCoefficients, ConstraintError, ConstraintField as CF, ConstraintSegmentField as CS,
    ConstraintWorld,
};

impl ConstraintWorld for AttachedPhysics<'_, '_, '_, '_> {
    type Error = MovementPreparedError;
    fn read(&self, field: CF) -> Result<u32, Self::Error> {
        let state = &self.services.constraint;
        let entry = &self.body.contact.landing.entry;
        Ok(match field {
            CF::Active104 => entry.word_104,
            CF::AnchorX108 => state.anchor_108.x as u32,
            CF::AnchorY10c => state.anchor_108.y as u32,
            CF::Length110 => state.length_110 as u32,
            CF::Count114 => state.count_114 as u32,
            CF::VelocityXd8 => self.body.contact.landing.velocity_x as u32,
            CF::VelocityYdc => entry.velocity_y as u32,
            CF::AngleD4 => self.body.contact.landing.angle_d4,
        })
    }
    fn write(&mut self, field: CF, value: u32) -> Result<(), Self::Error> {
        let state = &mut self.services.constraint;
        let entry = &mut self.body.contact.landing.entry;
        match field {
            CF::Active104 => entry.word_104 = value,
            CF::AnchorX108 => state.anchor_108.x = value as i32,
            CF::AnchorY10c => state.anchor_108.y = value as i32,
            CF::Length110 => state.length_110 = value as i32,
            CF::Count114 => state.count_114 = value as i32,
            CF::VelocityXd8 => self.body.contact.landing.velocity_x = value as i32,
            CF::VelocityYdc => entry.velocity_y = value as i32,
            CF::AngleD4 => self.body.contact.landing.angle_d4 = value,
        }
        Ok(())
    }
    fn read_segment(&self, index: usize, field: CS) -> Result<u32, Self::Error> {
        if self.body.contact.landing.entry.word_130 == 0 {
            return Err(MovementPreparedError::EntryTail {
                offset: 0x130,
                word: 0,
            });
        }
        let row = self.services.constraint.segments_130.get(index).ok_or(
            MovementPreparedError::EntryTail {
                offset: 0x130,
                word: index as u32,
            },
        )?;
        Ok(match field {
            CS::Word0 => row.word_0,
            CS::Angle4 => row.angle_delta_4 as u32,
        })
    }
    fn write_segment(&mut self, index: usize, field: CS, value: u32) -> Result<(), Self::Error> {
        if self.body.contact.landing.entry.word_130 == 0 {
            return Err(MovementPreparedError::EntryTail {
                offset: 0x130,
                word: 0,
            });
        }
        let row = self.services.constraint.segments_130.get_mut(index).ok_or(
            MovementPreparedError::EntryTail {
                offset: 0x130,
                word: index as u32,
            },
        )?;
        match field {
            CS::Word0 => row.word_0 = value,
            CS::Angle4 => row.angle_delta_4 = value as i32,
        }
        Ok(())
    }
    fn allocate_segments_130(&mut self) -> Result<(), Self::Error> {
        Err(MovementPreparedError::UnsupportedProfile(
            "allocation is outside451150",
        ))
    }
    fn release_segments_130(&mut self) -> Result<(), Self::Error> {
        Err(MovementPreparedError::UnsupportedProfile(
            "release is outside451150",
        ))
    }
    fn position(&self) -> Result<GroundPosition, Self::Error> {
        Ok(self.body.contact.landing.position)
    }
    fn try_position_fc(&mut self, _: GroundPosition) -> Result<bool, Self::Error> {
        Err(MovementPreparedError::UnsupportedProfile(
            "FC is outside451150",
        ))
    }
    fn coefficients(&self, phase: i32) -> Result<ConstraintCoefficients, Self::Error> {
        Ok(crate::mobility_tools::constraint::constraint_coefficients(
            phase,
        ))
    }
}
impl crate::ninja_rope::RopeSweepWorld for AttachedPhysics<'_, '_, '_, '_> {
    type Contact = MovementContact;
    fn segment_point(&mut self, pixel: [i32; 2]) -> Result<bool, Self::Error> {
        //4166a0 passes38c0 to45d300, retained as38c4+18.451150
        //therefore reads the same mono collision plane, without a worm mask.
        Ok(self
            .services
            .prepared
            .terrain
            .terrain()
            .get(pixel[0], pixel[1])
            != 0)
    }
    fn sweep_contact(
        &mut self,
        position: GroundPosition,
    ) -> Result<Option<MovementContact>, Self::Error> {
        self.services.query_contact(self.body, position)
    }
    fn swept_position(&mut self, position: GroundPosition) -> Result<(), Self::Error> {
        self.body.contact.landing.position = position;
        Ok(())
    }
}

fn attached_error(error: ConstraintError<MovementPreparedError>) -> MovementPreparedError {
    match error {
        ConstraintError::World(error) => error,
        ConstraintError::CountOutsideBuffer(count) => MovementPreparedError::EntryTail {
            offset: 0x114,
            word: count as u32,
        },
        ConstraintError::SegmentOutsideBuffer(index) => MovementPreparedError::EntryTail {
            offset: 0x130,
            word: index as u32,
        },
        ConstraintError::FixedDivision(_) => {
            MovementPreparedError::UnsupportedProfile("451150 fixed division fault")
        }
    }
}
fn attached_c0(services: &PhysicsServices<'_, '_, '_>) -> Result<i32, MovementPreparedError> {
    services
        .tools
        .coefficient_c0
        .ok_or(MovementPreparedError::UnsupportedProfile(
            "attached coefficient C0",
        ))
}
fn attached_sweep(
    body: &mut DryMotionWords,
    remaining: &mut u32,
    services: &mut PhysicsServices<'_, '_, '_>,
) -> Result<Option<MovementContact>, MovementPreparedError> {
    crate::ninja_rope::attached_sweep(&mut AttachedPhysics { body, services }, remaining)
        .map_err(attached_error)
}
fn attached_finish(
    body: &mut DryMotionWords,
    services: &mut PhysicsServices<'_, '_, '_>,
) -> Result<(), MovementPreparedError> {
    let coefficient =
        services
            .tools
            .coefficient_c8
            .ok_or(MovementPreparedError::UnsupportedProfile(
                "attached coefficient C8",
            ))?;
    crate::ninja_rope::finish_attached_motion(&mut AttachedPhysics { body, services }, coefficient)
        .map_err(attached_error)
}
fn attached_contact(
    body: &mut DryMotionWords,
    hit: MovementContact,
    services: &mut PhysicsServices<'_, '_, '_>,
) -> Result<(), MovementPreparedError> {
    crate::ninja_rope::attached_contact(&mut AttachedPhysics { body, services }, hit)
}
impl crate::ninja_rope::RopeAttachedContactHost for AttachedPhysics<'_, '_, '_, '_> {
    type Error = MovementPreparedError;
    type Contact = MovementContact;
    fn base_contact_414630(&mut self, _: MovementContact) -> Result<(), Self::Error> {
        //Complete4138d0 (saved reader275/445) initializes class9C4=9999.
        //None of the admitted worm setters changes C4; it is an immutable
        //constructor parameter of this same normal body profile, like E4/E8.
        let velocity =
            crate::ninja_rope::attached_base_velocity(self.body.contact.landing.velocity(), 0x9999);
        self.body.contact.landing.set_velocity(velocity);
        Ok(())
    }
    fn current_velocity(&mut self) -> Result<MotionVelocity, Self::Error> {
        Ok(self.body.contact.landing.velocity())
    }
    fn word_2ac(&self) -> Result<u32, Self::Error> {
        Ok(self.services.tools.word_2ac)
    }
    fn clear_2ac(&mut self) -> Result<(), Self::Error> {
        self.services.tools.word_2ac = 0;
        Ok(())
    }
    fn impulse_114(&mut self, velocity: MotionVelocity) -> Result<(), Self::Error> {
        if self.body.word_90 == 0 {
            let scale = self.services.control.word_94;
            self.body
                .contact
                .landing
                .add_scaled_velocity(velocity, scale);
        }
        Ok(())
    }
}
impl WormStateEntryServices for PhysicsServices<'_, '_, '_> {
    type Error = MovementPreparedError;
    fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
        self.prepared.get_sprite_pair(actor)
    }
    fn clear_sprite(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.prepared.clear_sprite(actor)
    }
    fn push_sprite(&mut self, actor: &WormStateEntryWords, id: u32) -> Result<(), Self::Error> {
        self.prepared.push_sprite(actor, id)
    }
    fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.prepared.remove_registry(actor)
    }
    fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.prepared.insert_registry(actor)
    }
    fn free_word(&mut self, actor: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        self.prepared.free_word(actor, word)
    }
    fn register_state(
        &mut self,
        actor: &WormStateEntryWords,
        id: [u32; 2],
        mode: u32,
    ) -> Result<(), Self::Error> {
        self.prepared.register_state(actor, id, mode)
    }
    fn state_flag(
        &mut self,
        actor: &WormStateEntryWords,
        id: [u32; 2],
        flag: u32,
    ) -> Result<u32, Self::Error> {
        self.prepared.state_flag(actor, id, flag)
    }
}
impl WormLandingServices for PhysicsServices<'_, '_, '_> {
    fn accept_position(
        &mut self,
        _: &WormLandingWords,
        point: GroundPosition,
    ) -> Result<u32, Self::Error> {
        WormMovementServices::accept_position(self.prepared, point).map(u32::from)
    }
}
impl DryMotionServices for PhysicsServices<'_, '_, '_> {
    type Contact = MovementContact;
    fn prepare_contacts(&mut self, actor: &DryMotionWords) -> Result<(), Self::Error> {
        self.excluded = self
            .prepared
            .terrain
            .terrain_contact(actor.contact.landing.position)
            .map_err(MovementPreparedError::Terrain)?;
        //450140 also excludes every other body overlapping the current position.
        self.prepared.terrain = self
            .prepared
            .terrain
            .with_baseline(actor.contact.landing.position);
        self.cached = Some((
            actor.contact.landing.position,
            actor.word_7c,
            actor.word_128,
        ));
        Ok(())
    }
    fn query_contact(
        &mut self,
        actor: &DryMotionWords,
        point: GroundPosition,
    ) -> Result<Option<MovementContact>, Self::Error> {
        let key = (
            actor.contact.landing.position,
            actor.word_7c,
            actor.word_128,
        );
        if self.cached != Some(key) {
            self.prepare_contacts(actor)?;
            self.cached = Some(key);
        }
        let terrain_enabled = actor.word_7c & (1_u32 << self.body.category) != 0 && !self.excluded;
        let registry = &self.registry;
        self.prepared
            .terrain
            .first_contact_admitting(point, self.body.category as u8, terrain_enabled, |index| {
                registry.admits(index)
            })
            .map_err(MovementPreparedError::Terrain)
    }
    fn contact_velocity(&self, contact: MovementContact) -> MotionVelocity {
        self.registry.velocity(contact, self.contact_velocity)
    }
    fn set_contact_velocity(&mut self, contact: MovementContact, value: MotionVelocity) {
        match self
            .registry
            .obstacle(contact)
            .map(|obstacle| obstacle.owner)
        {
            None => self.contact_velocity = value,
            //A slot-10 answer already wrote the contacted body.
            Some(_) if self.registry.answered => {}
            Some(owner) => {
                if self.registry.write_velocity(owner, value).is_err()
                    && let Some(contacts) = self.registry.contacts.as_mut()
                {
                    contacts.world.overflowed = true;
                }
            }
        }
    }
    fn select_contact(&mut self, contact: MovementContact) {
        self.registry.hit = Some(contact);
        self.registry.answered = false;
    }
}
impl WormMovementServices for PhysicsServices<'_, '_, '_> {
    type Error = MovementPreparedError;
    fn input_gate_9d3a(&self) -> u8 {
        WormMovementServices::input_gate_9d3a(self.prepared)
    }
    fn ground(&mut self, p: GroundPosition, d: i32, l: i32) -> Result<GroundStep, Self::Error> {
        self.prepared.ground(p, d, l)
    }
    fn accept_position(&mut self, p: GroundPosition) -> Result<bool, Self::Error> {
        WormMovementServices::accept_position(self.prepared, p)
    }
    fn enter(&mut self, w: &mut WormMovementWords, m: u32) -> Result<(), Self::Error> {
        self.prepared.enter(w, m)
    }
    fn coefficients(&mut self, a: u32) -> Result<[i32; 2], Self::Error> {
        self.prepared.coefficients(a)
    }
    fn queue_resource(&mut self, w: &mut WormMovementWords, r: u32) -> Result<(), Self::Error> {
        self.prepared.queue_resource(w, r)
    }
}
impl MovementContactServices for PhysicsServices<'_, '_, '_> {
    fn ceiling_voice(&mut self, actor: &WormMovementWords, cue: u32) -> Result<(), Self::Error> {
        self.prepared.ceiling_voice(actor, cue)
    }
}

impl MovementContactServices for MovementPreparedServices<'_, '_> {
    fn ceiling_voice(&mut self, actor: &WormMovementWords, cue: u32) -> Result<(), Self::Error> {
        self.owner
            .emit(9, [actor.body.contact.landing.entry.word_134, cue, 1])
    }
}
