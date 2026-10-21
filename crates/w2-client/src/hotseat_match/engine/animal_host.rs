//! Borrowed shared services for the owned animal adapter. No animal rule,
//! scheduler, random stream, health owner or physical registry lives here.

use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::animal_weapons::{AnimalMovementHost, AnimalWalkEnvironment};
use w2_sim::ground_step::{GroundStep, ground_step};
use w2_sim::hotseat_match::ContactBody;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::{GameRandomStream, GameRandomStreams};
use w2_sim::worm_movement::MovementMatchServices;

/// The existing logical registry query borrows the latest collision rows for
/// each call. A hit can mutate all three staged planes before the next query.
pub(super) struct StagedContacts<'world> {
    pub inner: MatchContacts<'world, MATCH_WORMS>,
    pub stage: &'world RefCell<homing::StagedTerrain>,
    pub resources: &'world PreparedMatchResources,
    pub world: world_objects::WorldContactView,
}
impl ProjectileContacts for StagedContacts<'_> {
    type Error = String;
    fn prepare(&mut self, body: &BallisticBody) -> Result<(), Self::Error> {
        self.inner
            .prepare(body)
            .unwrap_or_else(|never| match never {});
        self.world.prepare(body, self.resources)
    }
    fn query(
        &mut self,
        body: &BallisticBody,
        position: GroundPosition,
    ) -> Result<Option<ContactBody>, Self::Error> {
        let stage = self.stage.borrow();
        let mask = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            &stage.collision,
        )
        .expect("checked staged collision row length");
        let ordinary = self
            .inner
            .query_on(body, position, mask)
            .unwrap_or_else(|never| match never {});
        self.world.query(body, position, self.resources, ordinary)
    }
    fn set_contact_velocity(&mut self, slot: usize, velocity: MotionVelocity) {
        self.inner.set_contact_velocity(slot, velocity);
        self.world.set_velocity(slot, velocity);
    }
    ///World bodies' slot 10 (40ac20/458610/45b760) returns zero; only the
    ///actor registry can hold a contacted worm.
    fn contacted_worm(&self, hit: &ContactBody) -> Option<w2_sim::moving_contact::ContactedWorm> {
        self.inner.contacted_worm(hit)
    }
}

pub(super) struct NormalAnimalContext<'a, 'session, 'world> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'world PreparedMatchResources,
    pub configuration: &'world CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub effects: super::fire_host::CommonEffects<'a>,
    pub scene_tasks: &'a mut super::environment_rules::SceneTasks,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut terrain_changes::TerrainChanges,
    pub journal: &'a mut request_journal::MatchRequestJournal,
    pub marker: &'a mut [u32; 5],
    pub body: &'a mut BallisticBody,
    pub contacts: &'a mut StagedContacts<'world>,
    pub packet: [u32; 11],
    pub order: u64,
    pub registry_slot: usize,
    pub loop_cue: &'a mut Option<u32>,
}

impl NormalAnimalContext<'_, '_, '_> {
    fn source_slot(&self) -> Result<usize, String> {
        let [team, worm, ..] = self.packet;
        if team == 0 {
            return Ok(super::projectile_key(self.registry_slot));
        }
        if !team.checked_sub(1).is_some_and(|team| {
            self.configuration
                .roster
                .counts
                .get(team as usize)
                .is_some_and(|count| *count != 0)
        }) || !(1..=8).contains(&worm)
        {
            return Err("The animal has no admitted physical source identity.".to_owned());
        }
        Ok(((team - 1) * 8 + worm - 1) as usize)
    }
    fn queue_entity(&mut self, words: [u32; 5]) -> Result<(), String> {
        self.journal.flush(self.services).string_err()?;
        self.journal
            .retain_entity_effect(
                super::projectile_key(self.registry_slot),
                self.order,
                [self.packet[0], self.packet[1]],
                words,
            )
            .string_err()
    }
    fn queue(&mut self, words: [u32; 5]) -> Result<(), String> {
        self.journal.flush(self.services).string_err()?;
        let slot = self.source_slot()?;
        if self.packet[0] == 0 {
            self.journal
                .retain_queued_entity_effect(
                    slot,
                    self.order,
                    [self.packet[0], self.packet[1]],
                    words,
                )
                .string_err()
        } else {
            self.journal
                .retain_fire_effect(slot, self.packet[0], words)
                .string_err()
        }
    }
}

impl AnimalMovementHost for NormalAnimalContext<'_, '_, '_> {
    type Error = String;
    fn position(&self) -> GroundPosition {
        self.body.position
    }
    fn ground_step(&mut self, delta_x: i32, limit: i32) -> Result<GroundStep, String> {
        self.contacts
            .prepare(self.body)
            .expect("infallible checked registry contacts");
        ground_step(self.body.position, delta_x, limit, |x, y| {
            self.contacts
                .query(self.body, GroundPosition { x, y })
                .expect("infallible checked registry contacts")
                .is_some()
        })
        .string_err()
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, String> {
        self.contacts
            .prepare(self.body)
            .expect("infallible checked registry contacts");
        let clear = self
            .contacts
            .query(self.body, position)
            .expect("infallible checked registry contacts")
            .is_none();
        if clear {
            self.body.position = position;
            self.body.sleeping = 0;
        }
        Ok(clear)
    }
    fn collision_mask(&self) -> u32 {
        self.body.collision_mask
    }
    fn set_collision_mask(&mut self, mask: u32) {
        self.body.collision_mask = mask;
    }
    fn add_velocity(&mut self, velocity: MotionVelocity) -> Result<(), String> {
        self.body.add_impulse(velocity, 0);
        Ok(())
    }
    fn request_detonation(&mut self) -> Result<(), String> {
        self.body.detonation_requested = true;
        Ok(())
    }
    fn next_random(&mut self, stream: GameRandomStream) -> Result<u32, String> {
        self.services
            .with_random(|random| Ok(random.next_u32(stream)))
    }
    fn walking_cue(&mut self, cue: u32) -> Result<(), String> {
        //46ba10 ->413c00: stop prior128 handle, then45bf60(cue,0,
        //10000,10000,0). The immutable commit replaces that source channel.
        self.queue_entity([cue, 0, 0x10000, 0x10000, 0])
    }
}

/// The same current registry entry, physical holders, services RNG and journal.
/// These primitives do not dispatch another tick or defer these operations.
impl NormalAnimalContext<'_, '_, '_> {
    pub(super) fn body(&self) -> &BallisticBody {
        self.body
    }
    pub(super) fn body_mut(&mut self) -> &mut BallisticBody {
        self.body
    }
    pub(super) fn environment(&self) -> AnimalWalkEnvironment {
        AnimalWalkEnvironment {
            guard_e8: self.body.guard_ec != 0,
            wet: self.body.wet_word != 0,
            active: self.body.velocity.x != 0
                || self.body.velocity.y != 0
                || self.body.active_force != 0
                || self.body.wet_word != 0,
            waterline: self.services.environment().waterline,
            tick: self.services.accepted_counter(),
        }
    }
    pub(super) fn with_random<T>(
        &mut self,
        action: impl FnOnce(&mut GameRandomStreams) -> Result<T, String>,
    ) -> Result<T, String> {
        self.services.with_random(action)
    }
    /// Virtual6c/40a6a0 writes held90. The common physics pass skips a held
    /// animal before wake/contact/water/forces, preserving angular fields.
    pub(super) fn set_held(&mut self, held: bool) {
        self.body.held_word = u32::from(held);
    }
    ///411fb0 category1/key0/parameter50, one-word original packet owner.
    pub(super) fn owner_input_request(&mut self, tag: u32, owner: u32) -> Result<(), String> {
        if !matches!(tag, 0x42a | 0x42b) {
            return Err("Unsupported animal owner-input notification.".to_owned());
        }
        self.journal.flush(self.services).string_err()?;
        //Input routing reads this SAME entry's owned phase. This immutable
        //notification preserves original dispatch order without another lease.
        self.journal
            .retain_detached(
                self.source_slot()?,
                MovementRequest {
                    tag: 16,
                    words: [self.packet[0], tag, owner],
                },
            )
            .string_err()
    }
    ///45c000, explicit cue/kind and10000/10000/0. The positional virtual48
    /// walking cue is distinct:413c00 replaces handle128 and starts kind0.
    pub(super) fn sound(&mut self, cue: u32, kind: u32) -> Result<(), String> {
        self.queue([cue, kind, 0x10000, 0x10000, 0])
    }
    /// Current3b4 loop identity remains presentation-owned. Start corresponds
    /// to45bf60(cue,4,10000,10000,0); stop is a no-op when none is retained.
    pub(super) fn start_loop(&mut self, cue: u32) -> Result<(), String> {
        self.queue_entity([cue, 4, 0x10000, 0x10000, 0])?;
        *self.loop_cue = Some(cue);
        Ok(())
    }
    pub(super) fn stop_loop(&mut self) -> Result<(), String> {
        *self.loop_cue = None;
        Ok(())
    }
    pub(super) fn particle(&mut self, words: [i32; 12]) -> Result<(), String> {
        self.source_slot()?;
        //4377f0 supplies the complete already-sampled45c920 packet. Retain
        //it in the same task7 owner after validating BOTH caller boundaries.
        self.journal
            .append_common_sprite(
                self.services,
                &mut self.effects.state.common_sprites,
                w2_sim::common_effects::CommonExplosion {
                    words: words.map(|word| word as u32),
                },
            )
            .string_err()?;
        Ok(())
    }
    ///Exact45cc70 shared3130 producer: replace the five retained words with
    ///[1,x,y,x,y]. No RNG, call or merge with the previous extent occurs.
    ///The common transaction owns this shared output, not per-body storage.
    pub(super) fn phase_marker(&mut self, words: [u32; 5]) -> Result<(), String> {
        //Complete45cc70 clears shared3130 before replacing all five words.
        //This is the same staged shared output, never a per-body extent cache.
        *self.marker = words;
        Ok(())
    }
}

/// The common physics owner supplies the existing414600 response in-place.
/// Its accepted physical contact/registry rules remain shared, not recreated.
impl NormalAnimalContext<'_, '_, '_> {
    pub(super) fn base_contact(&mut self, contact: ContactBody, edge: u32) -> Result<(), String> {
        self.body.base_contact(contact, edge, self.contacts);
        Ok(())
    }
    ///45cfa0(type1, x,y, impulse,power, final0): immediate shared receivers,
    /// checked crater before the next physics/contact. Final0 suppresses the
    /// base413e50 percentage3fe notification; terrain effect remains type1.
    pub(super) fn immediate_contact_blast(
        &mut self,
        position: GroundPosition,
        power: i32,
        impulse_percent: i32,
    ) -> Result<(), String> {
        let blast = MatchBlast {
            position,
            power,
            impulse_percent,
            percentage_notice: false,
        };
        self.effects.terrain_burst(
            super::fire_host::TerrainEffectInputs {
                services: self.services,
                resources: self.resources,
                configuration: self.configuration,
                controls: self.controls,
                turn: self.turn,
                projectiles: self.projectiles,
                graves: self.graves,
                changes: self.changes,
                terrain: &mut self.contacts.stage.borrow_mut(),
                journal: self.journal,
            },
            blast,
            1,
        )?;
        let rows = self.contacts.stage.borrow().collision.clone();
        settle_registered_blast(
            blast,
            self.services,
            self.resources,
            &rows,
            self.controls,
            self.turn,
            self.graves,
            self.journal,
            self.configuration,
            self.projectiles,
        )?;
        homing::receive_projectile_blast(
            self.projectiles,
            blast,
            Some(self.order),
            &mut self.journal.blast_tiers,
        )
    }
}

///One mode4 event inside the existing ordered3ea visitor. All body-family
///methods below are owned57 code; shared boundary/owner/registry reads stay here.
pub(super) fn visit(
    ctx: &mut NormalAnimalContext<'_, '_, '_>,
    settings: animals::AnimalSettings,
    mut state: w2_sim::animal_weapons::AnimalState,
    remote: &mut w2_sim::cluster_weapons::RemoteSelector,
    trail: &mut w2_sim::cluster_weapons::ClusterTrailState,
    removal_y: i32,
    mut collect: impl FnMut(&mut NormalAnimalContext<'_, '_, '_>) -> Result<i32, String>,
) -> Result<w2_sim::animal_weapons::AnimalState, String> {
    let mut family = animals::NormalAnimalBody {
        settings: &settings,
        state: &mut state,
        packet_owner: ctx.packet[0],
    };
    family.advance_prelude(ctx)?;
    family.advance_fuse(ctx)?;
    // Fuse terminal preempts walking; the later missing-owner branch retains motion.
    if ctx.body.detonation_requested {
        return Ok(state);
    }
    if (ctx.body.position.x >> 16).wrapping_sub(960).wrapping_abs() / 25 > 499 {
        ctx.body.detonation_requested = true;
    }
    family.before_deletion_check(ctx)?;
    if ctx.body.position.y >> 16 >= removal_y {
        ctx.body.removed = true;
        return Ok(state);
    }
    //437cc0 mode4 calls the inherited virtual4c before motion/owner suffix.
    //The world producer borrows this SAME services/registry/stock transaction.
    if ctx.packet[0] != 0 && collect(ctx)? < 0 {
        ctx.body.detonation_requested = true;
    }
    //415a50 actual keyed owner query; allocation holes are retained. Losing
    //the source marks detonation but STILL executes motion before the blast.
    let owner = ctx.packet[0];
    let worm = ctx.packet[1];
    if owner != 0 {
        let found = ctx.services.actors().iter().flatten().find(|actor| {
            let entry = actor.words().body.contact.landing.entry;
            entry.word_134 == owner && entry.word_138 == worm
        });
        if found.is_none_or(|actor| actor.health().is_some_and(|health| health.current < 0)) {
            ctx.body.detonation_requested = true;
        }
    }
    //437cc0 retains this event-local coordinate for the later trail guard.
    let trail_position = ctx.body.position;
    family.advance_motion(ctx)?;
    if !ctx.body.detonation_requested {
        if owner != 0
            && *remote != w2_sim::cluster_weapons::RemoteSelector::None
            && !ctx
                .services
                .actors()
                .iter()
                .flatten()
                .any(|actor| actor.words().body.contact.landing.entry.word_134 == owner)
        {
            ctx.body.detonation_requested = true;
        }
        if !ctx.body.detonation_requested {
            let dry = ctx.body.wet_word == 0
                && ctx.body.guard_ec == 0
                && (trail_position.y >> 16) < ctx.services.environment().waterline;
            //Both receivers are retained owners and consume no random word.
            //Keep the pre-motion event coordinate, including its dry guard.
            //The random-only trail loop below emits no actor fall callbacks.
            //Deliver earlier actor pairs before borrowing its shared task7 pool.
            ctx.journal.flush(ctx.services).string_err()?;
            ctx.journal
                .drain_fall_sprites(&mut ctx.effects.state.common_sprites, true)
                .string_err()?;
            let sprites = &mut ctx.effects.state.common_sprites;
            let scene_tasks = &mut ctx.scene_tasks;
            let journal = &mut ctx.journal;
            let waterline = ctx.services.environment().waterline;
            ctx.services.with_random(|random| {
                trail.advance_with(settings.trail, dry, random, |emission| {
                    if let Some(packet) = emission.bubble_words(trail_position) {
                        scene_tasks.emit_recorded(packet, waterline, journal)?;
                    } else {
                        let words = emission.sprite_words(trail_position,
                            settings.extra_sprite, settings.trail_lifetime_percent)
                            .ok_or("The animal trail lifetime has no admitted nonnegative bounded packet.")?;
                        sprites.append(w2_sim::common_effects::CommonExplosion {words});
                    }
                    Ok::<_, String>(())
                })
            })?;
            if ctx.body.wet_word != 0 {
                *remote = w2_sim::cluster_weapons::RemoteSelector::None;
                ctx.body.collision_mask = 0x400000;
                ctx.stop_loop()?;
            }
        }
    }
    Ok(state)
}

///FIFO human40b/40c/40d routes to the same live ordered animal entries.
///It runs before a possible new actor Fire; only a consumed intent blocks it.
pub(super) fn route_input(
    ctx: &mut NormalAnimalContext<'_, '_, '_>,
    command: MatchAction,
    state: &mut w2_sim::animal_weapons::AnimalState,
    remote: &mut w2_sim::cluster_weapons::RemoteSelector,
    event_owner: u32,
    settings: animals::AnimalSettings,
) -> Result<bool, String> {
    let mut family = animals::NormalAnimalBody {
        settings: &settings,
        state,
        packet_owner: ctx.packet[0],
    };
    match command {
        MatchAction::BeginCharge => Ok(family.remote(event_owner, remote, ctx)?
            != w2_sim::animal_weapons::AnimalRemoteIntent::Ignored),
        //The ordinary held horizontal inputs emit40c/40d; the fresh facing
        //edge403/404 must not add a second steering delta on the press tick.
        MatchAction::Movement(tag) => {
            let flight = family.state.phase == w2_sim::animal_weapons::AnimalPhase::Flight
                && family.packet_owner == event_owner;
            if tag == 0x3ff {
                family.steer(event_owner, w2_sim::animal_weapons::Steering::Subtract);
            }
            if tag == 0x400 {
                family.steer(event_owner, w2_sim::animal_weapons::Steering::Add);
            }
            Ok(flight)
        }
        MatchAction::Aim { up, down } => {
            let flight = family.state.phase == w2_sim::animal_weapons::AnimalPhase::Flight
                && family.packet_owner == event_owner;
            //The accessible directional buttons submit the same accepted
            //40c/40d intent as horizontal keyboard/controller steering.
            if up {
                family.steer(event_owner, w2_sim::animal_weapons::Steering::Subtract);
            }
            if down {
                family.steer(event_owner, w2_sim::animal_weapons::Steering::Add);
            }
            Ok(flight)
        }
        _ => Ok(false),
    }
}
