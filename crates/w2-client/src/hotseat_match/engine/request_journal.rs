//! Bounded immutable receipts for synchronous match dispatch. Actor buffers
//! remain small no_std staging windows; this journal keeps their complete
//! emissions in the order observed by the enclosing transactional match.

use super::common_registry::{CommonRegistry, RegistrationKind, RegistryEntity, RegistryEvent};
use super::draw_tasks::TaskEvent;
use crate::StringErr;
use crate::hotseat_match::common_audio::CommonCue;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::MAX_TEAMS;
use w2_sim::worm_movement::{
    MovementHealthRequest, MovementMatchServices, MovementRequest, MovementSessionError,
};

// Eight MiB class receipt budget, independent of original allocator behavior.
// Rejection rolls back the enclosing tick, including RNG and all terrain.
mod fall_sprites;

const MAX_COMMITTED_REQUESTS: usize = 262_144;
///Per-tick retained entries of each presentation-only receipt kind: audio
///sidecars and crate/water notices. Only cue audio,
///HUD events and transforms read them; no match owner does. One tick can
///sound at most 20 voices, and original 45c000 holds 16 queued records per
///4458d0 drain. A producer past this bound still completes its authoritative
///work (task7 append, draws, guards); only the receipt is not retained.
pub(super) const MAX_PRESENTATION_RECEIPTS: usize = 8192;
//Every lifecycle event inserts or removes one live identity. The task pool
//and scene owner bound simultaneous identities, so one tick needs at most two
//events for each. The shared byte budget covers that bound plus requests.
pub(super) const MAX_TASK_EVENTS: usize =
    2 * (super::MAX_PROJECTILE_POOL + super::environment_rules::SceneTasks::CAPACITY);
const MAX_COMMITTED_BYTES: usize = 32 * 1024 * 1024;

///The439c80/3fe controller tiers reached by this tick's percentage notices.
///Each notice sets exactly one of500/504/508/50c (>99, >79, >64, >49).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct BlastTiers(pub u8);

impl BlastTiers {
    ///413e50 computes `(damage*100)/power` with wrapping IMUL and IDIV.
    pub fn record(&mut self, blast: &super::MatchBlast, damage: i32) -> Result<(), String> {
        if !blast.percentage_notice {
            return Ok(());
        }
        if blast.power == 0 {
            return Err("A percentage blast notice has no admitted power divisor.".to_owned());
        }
        let percent = damage.wrapping_mul(100).wrapping_div(blast.power);
        let tier = match percent {
            100.. => 0,
            80..=99 => 1,
            65..=79 => 2,
            50..=64 => 3,
            _ => return Ok(()),
        };
        self.0 |= 1 << tier;
        Ok(())
    }
}

pub(super) struct MatchRequestJournal {
    pub common_registry: CommonRegistry,
    pub registry_events: Vec<RegistryEvent>,
    pub task_events: Vec<TaskEvent>,
    pub requests: Vec<(usize, MovementRequest)>,
    pub health_requests: Vec<(usize, MovementHealthRequest)>,
    pub fire_effects: Vec<[u32; 5]>,
    pub common_cues: Vec<CommonCue>,
    ///Current controller534/538, seeded from the retained owner and then
    ///overwritten only by actual ordered5c/3fd writers in this transaction.
    ///Fixed metadata, neither an effect receipt nor a new event/registry clock.
    pub controller_position: Option<w2_sim::ground_step::GroundPosition>,
    ///Actual delivered controller event observation; not authoritative state.
    pub camera_quiet_reset: bool,
    /// Non-banked presentation from actual registered unowned entities.
    pub entity_effects: Vec<(usize, u64, [u32; 2], [u32; 5])>,
    ///Delivered3fe tiers and41d3c0's3f2 drowning notice, consumed by the
    ///controller with this tick's retained48c owner.
    pub blast_tiers: BlastTiers,
    pub drowning_notice: bool,
    indices: [Vec<usize>; MATCH_WORMS],
    overflow: bool,
    fall_sprites: fall_sprites::FallSpriteCursor,
    fall_error: Option<&'static str>,
    ///41a850 packets with the row count observed when each was produced.
    hit_particles: Vec<(usize, w2_sim::common_effects::CommonExplosion)>,
}

impl MatchRequestJournal {
    pub fn new() -> Self {
        Self {
            common_registry: CommonRegistry::new(),
            registry_events: Vec::new(),
            task_events: Vec::new(),
            requests: Vec::new(),
            health_requests: Vec::new(),
            fire_effects: Vec::new(),
            common_cues: Vec::new(),
            controller_position: None,
            camera_quiet_reset: false,
            entity_effects: Vec::new(),
            blast_tiers: BlastTiers::default(),
            drowning_notice: false,
            indices: core::array::from_fn(|_| Vec::new()),
            overflow: false,
            fall_sprites: fall_sprites::FallSpriteCursor::default(),
            fall_error: None,
            hit_particles: Vec::new(),
        }
    }

    pub fn with_registry(registry: &CommonRegistry) -> Self {
        let mut journal = Self::new();
        journal.common_registry = registry.clone();
        journal
    }

    fn reserve_registry_event(&self) -> Result<(), String> {
        self.reserve_task_event(true)
    }

    fn reserve_task_event(&self, registry: bool) -> Result<(), String> {
        if self.overflow
            || self.task_events.len() == MAX_TASK_EVENTS
            || self.requests.len() * core::mem::size_of::<(usize, MovementRequest)>()
                + self.health_requests.len()
                    * core::mem::size_of::<(usize, MovementHealthRequest)>()
                + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                + self.entity_effects.len()
                    * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                + (self.registry_events.len() + usize::from(registry))
                    * core::mem::size_of::<RegistryEvent>()
                + (self.task_events.len() + 1) * core::mem::size_of::<TaskEvent>()
                + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                > MAX_COMMITTED_BYTES
        {
            return Err("The match task event budget is exhausted.".to_owned());
        }
        Ok(())
    }

    pub fn scene_insert(&mut self, slot: u16, order: u64) -> Result<(), String> {
        self.reserve_task_event(false)?;
        self.task_events
            .push(TaskEvent::SceneInsert { slot, order });
        Ok(())
    }

    pub fn scene_remove(&mut self, slot: u16, order: u64) -> Result<(), String> {
        self.reserve_task_event(false)?;
        self.task_events
            .push(TaskEvent::SceneRemove { slot, order });
        Ok(())
    }

    ///Packet identity is provenance only; it does not select a task parent.
    pub fn source_actor(packet: &[u32; 11]) -> Option<usize> {
        let [team, worm, ..] = *packet;
        ((1..=MAX_TEAMS as u32).contains(&team) && (1..=8).contains(&worm))
            .then(|| ((team - 1) * 8 + worm - 1) as usize)
    }

    pub fn register_projectile(
        &mut self,
        slot: usize,
        order: u64,
        kind: RegistrationKind,
        source_actor: Option<usize>,
    ) -> Result<(), String> {
        if slot >= super::MAX_PROJECTILE_POOL
            || source_actor.is_some_and(|slot| slot >= MATCH_WORMS)
        {
            return Err("The constructed task identity is outside its normal registry.".to_owned());
        }
        self.register_entity_at(
            RegistryEntity::Projectile {
                slot: slot as u16,
                order,
            },
            kind,
            source_actor,
            Some([6, 0]),
        )
    }

    pub fn register_entity_at(
        &mut self,
        entity: RegistryEntity,
        kind: RegistrationKind,
        source_actor: Option<usize>,
        parent_address: Option<[u32; 2]>,
    ) -> Result<(), String> {
        if source_actor.is_some_and(|slot| slot >= MATCH_WORMS) {
            return Err("The constructed task source is outside its normal registry.".to_owned());
        }
        self.reserve_registry_event()?;
        match kind {
            RegistrationKind::PhysicalAppend => {
                self.common_registry.append(entity)?;
            }
            RegistrationKind::PhysicalFront => {
                self.common_registry.insert(entity)?;
            }
            RegistrationKind::NonPhysical => {}
        }
        let event = RegistryEvent::Insert {
            entity,
            kind,
            source_actor,
            parent_address,
        };
        self.registry_events.push(event);
        self.task_events.push(TaskEvent::Registry(event));
        Ok(())
    }

    pub fn remove_entity(&mut self, entity: RegistryEntity) -> Result<(), String> {
        self.reserve_registry_event()?;
        //Nonphysical tasks have a tree identity without a physical ID. The
        //typed lifecycle event still reaches that SAME retained task owner.
        if self.common_registry.id(entity).is_some() {
            self.common_registry.remove(entity)?;
        }
        let event = RegistryEvent::Remove { entity };
        self.registry_events.push(event);
        self.task_events.push(TaskEvent::Registry(event));
        Ok(())
    }

    pub fn remove_projectile(&mut self, slot: usize, order: u64) -> Result<(), String> {
        if slot >= super::MAX_PROJECTILE_POOL {
            return Err("The removed task slot is outside its registry.".to_owned());
        }
        self.remove_entity(RegistryEntity::Projectile {
            slot: slot as u16,
            order,
        })
    }

    pub fn promote_entity(&mut self, entity: RegistryEntity) -> Result<(), String> {
        self.reserve_registry_event()?;
        self.common_registry.promote(entity)?;
        let event = RegistryEvent::Promote { entity };
        self.registry_events.push(event);
        self.task_events.push(TaskEvent::Registry(event));
        Ok(())
    }

    /// The prepared owner supplies only newly observed slices. Local index
    /// mappings let later health notifications name the exact global receipt.
    pub fn observe(&mut self, slot: usize, emitted: &[Option<MovementRequest>]) {
        for request in emitted.iter().flatten() {
            if self.requests.len() == MAX_COMMITTED_REQUESTS
                || (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
                    + self.health_requests.len()
                        * core::mem::size_of::<(usize, MovementHealthRequest)>()
                    + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                    + self.entity_effects.len()
                        * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                    + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                    + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                    + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                    > MAX_COMMITTED_BYTES
            {
                self.overflow = true;
                return;
            }
            self.indices[slot].push(self.requests.len());
            self.requests.push((slot, *request));
        }
    }

    ///Preserve the original movement rows, then deliver their complete fall
    ///packets before a later synchronous common-sprite constructor can append.
    pub fn observe_with_fall_sprites(
        &mut self,
        slot: usize,
        emitted: &[Option<MovementRequest>],
        sprites: &mut w2_sim::common_effects::CommonSpriteRecords,
    ) {
        self.observe(slot, emitted);
        if let Err(error) = self.drain_fall_sprites(sprites, false) {
            self.fall_error = Some(match error {
                MovementSessionError::Bounds(reason) => reason,
                _ => "match fall sprite request pair",
            });
        }
    }

    pub fn drain_fall_sprites(
        &mut self,
        sprites: &mut w2_sim::common_effects::CommonSpriteRecords,
        complete: bool,
    ) -> Result<usize, MovementSessionError> {
        if let Some(reason) = self.fall_error {
            return Err(MovementSessionError::Bounds(reason));
        }
        if self.overflow {
            return Err(MovementSessionError::Bounds(
                "match committed request budget",
            ));
        }
        self.fall_sprites
            .drain(&self.requests, &self.hit_particles, sprites, complete)
    }

    ///41a850 appends its worm-hit packets to task7 synchronously, after every
    ///row the caller has flushed. Rows a later flush brings in follow them;
    ///none of those is a fall pair, as 41a850 runs between whole actor
    ///visits. Past this bound the 64-record pool has long refused them.
    pub fn retain_hit_particle(&mut self, packet: w2_sim::common_effects::CommonExplosion) {
        if self.hit_particles.len() < MAX_PRESENTATION_RECEIPTS {
            self.hit_particles.push((self.requests.len(), packet));
        }
    }

    ///All earlier actual actor emissions must reach task7 before this packet.
    ///The same original64-record refusal remains local to CommonSpriteRecords.
    pub fn append_common_sprite(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        sprites: &mut w2_sim::common_effects::CommonSpriteRecords,
        packet: w2_sim::common_effects::CommonExplosion,
    ) -> Result<bool, MovementSessionError> {
        self.flush(services)?;
        self.drain_fall_sprites(sprites, true)?;
        Ok(sprites.append(packet))
    }

    /// A retained child task can emit a final sound after its source worm
    /// leaves a physical hole. Keep the admitted physical identity and exact
    /// emission order without inventing another actor/request buffer.
    pub fn retain_detached(
        &mut self,
        slot: usize,
        request: MovementRequest,
    ) -> Result<(), MovementSessionError> {
        if slot >= MATCH_WORMS
            || self.overflow
            || self.requests.len() == MAX_COMMITTED_REQUESTS
            || (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
                + self.health_requests.len()
                    * core::mem::size_of::<(usize, MovementHealthRequest)>()
                + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                + self.entity_effects.len()
                    * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                > MAX_COMMITTED_BYTES
        {
            return Err(MovementSessionError::Bounds(
                "match detached request budget",
            ));
        }
        self.requests.push((slot, request));
        Ok(())
    }

    ///The actual40a receiver uses its supplied team and the current534/538
    ///before any later actor visit can move the speaker or rewrite the origin.
    pub fn retain_surrender_reply(
        &mut self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        team: u32,
        counts: &[u8],
    ) -> Result<(), String> {
        let origin = self
            .controller_position
            .ok_or("The surrender reply has no retained controller position.")?;
        let cue = super::common_audio::surrender_cue(
            team,
            origin,
            &self.common_registry,
            services.actors(),
        )?;
        self.retain_common_cue(cue, counts).string_err()
    }

    ///Skip409 and439400 reply through45d0d0 with the same retained534/538.
    pub fn retain_controller_reply(
        &mut self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        team: u32,
        bank: u32,
        counts: &[u8],
    ) -> Result<(), String> {
        let origin = self
            .controller_position
            .ok_or("The controller reply has no retained controller position.")?;
        let cue = super::common_audio::controller_reply_cue(
            team,
            origin,
            &self.common_registry,
            services.actors(),
            bank,
        )?;
        self.retain_common_cue(cue, counts).string_err()
    }

    ///Common45cce0 activity from an admitted ordered registry entity. It
    ///does not enter the actor indices/health mapping or borrow a worm slot.
    pub fn retain_entity_activity(
        &mut self,
        entity: usize,
        words: [u32; 3],
    ) -> Result<(), MovementSessionError> {
        if !super::is_projectile_key(entity) {
            return Err(MovementSessionError::Bounds(
                "match activity entity identity",
            ));
        }
        if self.overflow
            || self.requests.len() == MAX_COMMITTED_REQUESTS
            || (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
                + self.health_requests.len()
                    * core::mem::size_of::<(usize, MovementHealthRequest)>()
                + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                + self.entity_effects.len()
                    * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                > MAX_COMMITTED_BYTES
        {
            return Err(MovementSessionError::Bounds("match entity activity budget"));
        }
        self.requests
            .push((entity, MovementRequest { tag: 18, words }));
        Ok(())
    }

    /// Preserve all five queue words beside an ordered immutable request marker.
    /// The marker participates in the same journal order as actor voices/hits.
    pub fn retain_fire_effect(
        &mut self,
        slot: usize,
        team: u32,
        words: [u32; 5],
    ) -> Result<(), MovementSessionError> {
        self.retain_raw_fire_effect(slot, team, words, 13)
    }

    ///41d050 calls45bf60 and replaces the actual actor314 handle.
    pub fn retain_direct_fire_effect(
        &mut self,
        slot: usize,
        team: u32,
        words: [u32; 5],
    ) -> Result<(), MovementSessionError> {
        self.retain_raw_fire_effect(slot, team, words, 22)
    }

    fn retain_raw_fire_effect(
        &mut self,
        slot: usize,
        team: u32,
        words: [u32; 5],
        tag: u32,
    ) -> Result<(), MovementSessionError> {
        if slot >= MATCH_WORMS {
            return Err(MovementSessionError::Bounds("match fire effect budget"));
        }
        if self.fire_effects.len() >= MAX_PRESENTATION_RECEIPTS {
            return Ok(());
        }
        if (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
            + self.health_requests.len() * core::mem::size_of::<(usize, MovementHealthRequest)>()
            + (self.fire_effects.len() + 1) * core::mem::size_of::<[u32; 5]>()
            + self.entity_effects.len() * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
            + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
            + self.task_events.len() * core::mem::size_of::<TaskEvent>()
            + self.common_cues.len() * core::mem::size_of::<CommonCue>()
            > MAX_COMMITTED_BYTES
        {
            return Err(MovementSessionError::Bounds("match fire effect budget"));
        }
        let index = self.fire_effects.len() as u32;
        self.retain_detached(
            slot,
            MovementRequest {
                tag,
                words: [team, words[0], index],
            },
        )?;
        self.fire_effects.push(words);
        Ok(())
    }

    /// An unowned constructor has no roster/speech identity. Preserve its
    /// actual registry slot+appearance serial and all queue words, without
    /// borrowing/fabricating a worm identity or advancing presentation/RNG.
    pub fn retain_entity_effect(
        &mut self,
        entity: usize,
        order: u64,
        owner: [u32; 2],
        words: [u32; 5],
    ) -> Result<(), MovementSessionError> {
        self.retain_raw_entity_effect(entity, order, owner, words, 17)
    }

    ///45c000 queue with the SAME retained appearance and bounded sidecar.
    pub fn retain_queued_entity_effect(
        &mut self,
        entity: usize,
        order: u64,
        owner: [u32; 2],
        words: [u32; 5],
    ) -> Result<(), MovementSessionError> {
        self.retain_raw_entity_effect(entity, order, owner, words, 21)
    }

    fn retain_raw_entity_effect(
        &mut self,
        entity: usize,
        order: u64,
        owner: [u32; 2],
        words: [u32; 5],
        tag: u32,
    ) -> Result<(), MovementSessionError> {
        if !super::is_audio_entity_key(entity) {
            return Err(MovementSessionError::Bounds(
                "match unowned entity effect budget",
            ));
        }
        if self.entity_effects.len() >= MAX_PRESENTATION_RECEIPTS {
            return Ok(());
        }
        if self.overflow
            || self.requests.len() == MAX_COMMITTED_REQUESTS
            || (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
                + self.health_requests.len()
                    * core::mem::size_of::<(usize, MovementHealthRequest)>()
                + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                + (self.entity_effects.len() + 1)
                    * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                > MAX_COMMITTED_BYTES
        {
            return Err(MovementSessionError::Bounds(
                "match unowned entity effect budget",
            ));
        }
        let index = self.entity_effects.len() as u32;
        self.requests.push((
            entity,
            MovementRequest {
                tag,
                words: [index, order as u32, (order >> 32) as u32],
            },
        ));
        self.entity_effects.push((entity, order, owner, words));
        Ok(())
    }

    ///A source-qualified45c000/45bf60 call at this exact FIFO boundary.
    ///usize::MAX identifies the typed sidecar marker, never a physical actor.
    pub fn retain_common_cue(
        &mut self,
        cue: CommonCue,
        registered_counts: &[u8],
    ) -> Result<(), MovementSessionError> {
        cue.validate(registered_counts)
            .map_err(MovementSessionError::Bounds)?;
        if self.common_cues.len() >= MAX_PRESENTATION_RECEIPTS {
            return Ok(());
        }
        if self.overflow
            || self.requests.len() >= MAX_COMMITTED_REQUESTS
            || (self.requests.len() + 1) * core::mem::size_of::<(usize, MovementRequest)>()
                + self.health_requests.len()
                    * core::mem::size_of::<(usize, MovementHealthRequest)>()
                + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                + self.entity_effects.len()
                    * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                + (self.common_cues.len() + 1) * core::mem::size_of::<CommonCue>()
                > MAX_COMMITTED_BYTES
        {
            return Err(MovementSessionError::Bounds(
                "match common cue receipt budget",
            ));
        }
        let index = self.common_cues.len() as u32;
        self.requests.push((
            usize::MAX,
            MovementRequest {
                tag: 19,
                words: [index, 0, 0],
            },
        ));
        self.common_cues.push(cue);
        Ok(())
    }

    /// Drain before/after synchronous receivers, not after their next RNG
    /// consumer. Nothing is dropped, replayed or moved to a later hit queue.
    pub fn flush(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    ) -> Result<(), MovementSessionError> {
        if let Some(reason) = self.fall_error {
            return Err(MovementSessionError::Bounds(reason));
        }
        if self.overflow {
            return Err(MovementSessionError::Bounds(
                "match committed request budget",
            ));
        }
        for slot in 0..MATCH_WORMS {
            if services.actors()[slot].is_none() {
                continue;
            }
            services.drain_match_requests(slot, |requests, health| {
                let first = self.indices[slot].len();
                if first > requests.len() {
                    return Err(MovementSessionError::Bounds("match request receipt cursor"));
                }
                self.observe(slot, &requests[first..]);
                if self.overflow {
                    return Err(MovementSessionError::Bounds(
                        "match committed request budget",
                    ));
                }
                for request in health.iter().flatten() {
                    if self.health_requests.len() == MAX_COMMITTED_REQUESTS
                        || self.requests.len() * core::mem::size_of::<(usize, MovementRequest)>()
                            + (self.health_requests.len() + 1)
                                * core::mem::size_of::<(usize, MovementHealthRequest)>()
                            + self.fire_effects.len() * core::mem::size_of::<[u32; 5]>()
                            + self.entity_effects.len()
                                * core::mem::size_of::<(usize, u64, [u32; 2], [u32; 5])>()
                            + self.registry_events.len() * core::mem::size_of::<RegistryEvent>()
                            + self.task_events.len() * core::mem::size_of::<TaskEvent>()
                            + self.common_cues.len() * core::mem::size_of::<CommonCue>()
                            > MAX_COMMITTED_BYTES
                    {
                        return Err(MovementSessionError::Bounds("match health receipt budget"));
                    }
                    let index = *self.indices[slot]
                        .get(request.request_index as usize)
                        .ok_or(MovementSessionError::Bounds("match health receipt index"))?;
                    self.health_requests.push((
                        slot,
                        MovementHealthRequest {
                            request_index: index as u32,
                            notification: request.notification,
                        },
                    ));
                }
                Ok(())
            })?;
            self.indices[slot].clear();
        }
        Ok(())
    }
}
