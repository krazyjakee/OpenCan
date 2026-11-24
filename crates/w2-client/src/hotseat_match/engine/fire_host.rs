//! Common normal-match services borrowed by the owned fire algorithms.
//! No fire-private tick, actor/health/RNG mirror or entity pool is installed.
mod children;
use super::{
    CheckedHotseatSetup, MatchControls, MatchProjectile, PreparedMatchResources, TurnState,
    direct_contact, homing,
    request_journal::MatchRequestJournal,
    terrain_changes::{LazyStagedTerrain, TerrainChanges},
};
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    fire_hazards::{
        FireBlast, FireCandidate, FireEffect, FireHit, FireMaskTier, FireParticle, FireSparkState,
        FireWorld, FlameSeed, FlameState, MAX_FIRE_SPARKS,
    },
    ground_step::GroundPosition,
    random::GameRandomStream,
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FireRegistryState {
    pub live_flames: i32,
    pub appearance_serial: u32,
    pub live_sparks: u32,
    pub common_sprites: w2_sim::common_effects::CommonSpriteRecords,
    /// Test-only: the private original graph drivers' allocation-failure
    /// profile (native-graph.py sets 30d4 to 24 and admits only weapon
    /// bodies). 45c220 still draws but allocates no debris; 45c470 allocates
    /// no ring spark unless a flame is the current task (native-world.py
    /// admits 0xa0 then). Production never refuses these allocations.
    #[cfg(test)]
    pub presentation_allocation_failure: bool,
    #[cfg(test)]
    pub flame_burst: bool,
}

/// Borrowed common constructors; ownership remains in the normal match registry.
pub(super) struct CommonEffects<'a> {
    pub sequence: &'a mut u64,
    pub state: &'a mut FireRegistryState,
}

/// Existing caller state for terrain construction only. Damage/426 remains
/// in the caller, after this same45b1b0 terrain/effect transaction.
pub(super) struct TerrainEffectInputs<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut TerrainChanges,
    pub terrain: &'a mut LazyStagedTerrain,
    pub journal: &'a mut MatchRequestJournal,
}

impl CommonEffects<'_> {
    pub fn terrain_burst(
        &mut self,
        inputs: TerrainEffectInputs<'_, '_>,
        blast: super::MatchBlast,
        effect_word: i32,
    ) -> Result<(), String> {
        dispatch(
            inputs.services,
            inputs.resources,
            inputs.configuration,
            inputs.controls,
            inputs.turn,
            inputs.projectiles,
            self.sequence,
            inputs.graves,
            inputs.changes,
            inputs.terrain,
            inputs.journal,
            self.state,
            FireEvent::TerrainBurst { blast, effect_word },
        )
        .map(|_| ())
    }

    ///A non-fire45c3d0 caller, such as the mine dud's4526e9 smoke: the same
    ///quota-gated common spark, sharing the24 live count with fire.
    pub fn spark(
        &mut self,
        inputs: TerrainEffectInputs<'_, '_>,
        packet: FireParticle,
    ) -> Result<(), String> {
        dispatch(
            inputs.services,
            inputs.resources,
            inputs.configuration,
            inputs.controls,
            inputs.turn,
            inputs.projectiles,
            self.sequence,
            inputs.graves,
            inputs.changes,
            inputs.terrain,
            inputs.journal,
            self.state,
            FireEvent::Spark { packet },
        )
        .map(|_| ())
    }

    ///Immediate kind-1 terrain burst followed by synchronous registered-actor
    ///and projectile blast receivers.
    pub fn immediate_blast(
        &mut self,
        inputs: TerrainEffectInputs<'_, '_>,
        blast: super::MatchBlast,
        emitting: Option<u64>,
    ) -> Result<(), String> {
        let TerrainEffectInputs {
            services,
            resources,
            configuration,
            controls,
            turn,
            projectiles,
            graves,
            changes,
            terrain,
            journal,
        } = inputs;
        dispatch(
            services,
            resources,
            configuration,
            controls,
            turn,
            projectiles,
            self.sequence,
            graves,
            changes,
            terrain,
            journal,
            self.state,
            FireEvent::TerrainBurst {
                blast,
                effect_word: 1,
            },
        )?;
        super::settle_registered_blast(
            blast,
            services,
            resources,
            terrain.collision(resources),
            controls,
            turn,
            graves,
            journal,
            configuration,
            projectiles,
        )?;
        homing::receive_projectile_blast(projectiles, blast, emitting, &mut journal.blast_tiers)
    }
}

pub(super) struct NormalFireContext<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut TerrainChanges,
    pub terrain: &'a mut LazyStagedTerrain,
    pub journal: &'a mut MatchRequestJournal,
    pub state: &'a mut FireRegistryState,
    pub weapon: usize,
    pub packet: [u32; 11],
    pub current_slot: Option<usize>,
    pub failure: Option<String>,
}

impl NormalFireContext<'_, '_> {
    ///The common45cfa0 receiver chain. `percentage_notice` is its final word:
    ///only436db0 callers, such as435b40's blocked placement, supply1.
    pub(super) fn emit_blast(
        &mut self,
        current: Option<&mut FlameState>,
        raw: FireBlast,
        percentage_notice: bool,
    ) -> Result<(), String> {
        if raw.flags != 0 {
            return Err("The fire blast flags have no admitted normal receiver.".to_owned());
        }
        let blast = super::MatchBlast {
            position: raw.position,
            power: raw.power,
            impulse_percent: raw.impulse_percent,
            percentage_notice,
        };
        //The terrain receiver's audio is environment-owned, independently of
        //the flame's source actor; restore that actor after its complete burst.
        let source = (self.weapon, self.packet, self.current_slot);
        #[cfg(test)]
        {
            self.state.flame_burst = current.is_some();
        }
        self.weapon = usize::MAX;
        self.packet = [0; 11];
        self.current_slot = None;
        let burst = w2_sim::common_effects::emit_terrain_burst(
            raw.effect_word as i32,
            raw.power,
            raw.position,
            self,
            |world| {
                world.changes.push(blast);
                world.terrain.materialize_mut(world.resources).apply(
                    world.resources,
                    raw.position,
                    raw.power,
                )
            },
            |world, debris| world.insert_debris(debris),
        )
        .map_err(|error| format!("Fire terrain effects are unavailable: {error}"));
        (self.weapon, self.packet, self.current_slot) = source;
        #[cfg(test)]
        {
            self.state.flame_burst = false;
        }
        if let Some(packet) = burst?.explosion {
            //404ad0 ignores a full64-record append; it owns the same retained task.
            self.journal
                .append_common_sprite(self.services, &mut self.state.common_sprites, packet)
                .string_err()?;
        }

        super::settle_registered_blast(
            blast,
            self.services,
            self.resources,
            self.terrain.collision(self.resources),
            self.controls,
            self.turn,
            self.graves,
            self.journal,
            self.configuration,
            self.projectiles,
        )?;
        let emitting = self
            .current_slot
            .and_then(|slot| self.projectiles[slot].map(|entry| entry.order));
        homing::receive_projectile_blast(
            self.projectiles,
            blast,
            emitting,
            &mut self.journal.blast_tiers,
        )?;
        if let Some(current) = current {
            current
                .receive_blast(raw.power, raw.position)
                .map_err(|error| format!("Current-flame blast is unavailable: {error:?}"))?;
        }
        Ok(())
    }
    fn insert_spark(&mut self, packet: FireParticle, quota_guarded: bool) {
        if quota_guarded && self.state.live_sparks as usize >= MAX_FIRE_SPARKS {
            return;
        }
        let Some(slot) = self.projectiles.free_slot() else {
            self.record_failure(Err(super::POOL_BOUND.to_owned()));
            return;
        };
        let Some(next) = self.sequence.checked_add(1) else {
            self.record_failure(Err("The live spark order is exhausted.".to_owned()));
            return;
        };
        let mut entry = self.inactive_entry(*self.sequence);
        entry.fire_spark = Some(FireSparkState::construct(packet));
        if let Err(error) = self.journal.register_entity_at(
            super::common_registry::RegistryEntity::Projectile {
                slot: slot as u16,
                order: entry.order,
            },
            super::common_registry::RegistrationKind::NonPhysical,
            MatchRequestJournal::source_actor(&self.packet),
            Some([5, 0]),
        ) {
            self.record_failure(Err(error));
            return;
        }
        self.projectiles[slot] = Some(entry);
        *self.sequence = next;
        self.state.live_sparks += 1;
    }

    fn insert_debris(
        &mut self,
        debris: w2_sim::common_effects::CommonDebris,
    ) -> Result<bool, String> {
        #[cfg(test)]
        if self.state.presentation_allocation_failure {
            return Ok(false);
        }
        //The actual30d4 count is derived from THIS retained registry only.
        if self
            .projectiles
            .iter()
            .flatten()
            .filter(|entry| entry.common_debris.is_some())
            .count()
            >= w2_sim::common_effects::MAX_COMMON_DEBRIS
        {
            return Ok(false);
        }
        let slot = self.projectiles.free_slot().ok_or(super::POOL_BOUND)?;
        let next = self
            .sequence
            .checked_add(1)
            .ok_or("The debris order is exhausted.")?;
        let mut entry = self.inactive_entry(*self.sequence);
        //Terrain debris has no weapon/physical actor, even when a human caused the blast.
        entry.weapon = usize::MAX;
        entry.packet = [0; 11];
        entry.body = super::world_objects::query_body(debris.position);
        entry.body.enabled = false;
        entry.common_debris = Some(debris);
        self.journal.register_entity_at(
            super::common_registry::RegistryEntity::Projectile {
                slot: slot as u16,
                order: entry.order,
            },
            super::common_registry::RegistrationKind::NonPhysical,
            None,
            Some(w2_sim::common_effects::COMMON_DEBRIS_PARENT),
        )?;
        self.projectiles[slot] = Some(entry);
        *self.sequence = next;
        Ok(true)
    }
    fn owner_slot(&self) -> Result<usize, String> {
        let [team, worm, ..] = self.packet;
        if !team.checked_sub(1).is_some_and(|team| {
            self.configuration
                .roster
                .counts
                .get(team as usize)
                .is_some_and(|count| *count != 0)
        }) || !(1..=8).contains(&worm)
        {
            return Err("The committed fire source has no admitted actor identity.".to_owned());
        }
        Ok(((team - 1) * 8 + worm - 1) as usize)
    }
    pub fn finish(&mut self) -> Result<(), String> {
        if let Some(error) = self.failure.take() {
            return Err(error);
        }
        self.journal.flush(self.services).string_err()
    }
    fn record_failure(&mut self, result: Result<(), String>) {
        if let Err(error) = result
            && self.failure.is_none()
        {
            self.failure = Some(error);
        }
    }
    fn inactive_entry(&self, order: u64) -> MatchProjectile {
        let mut body = w2_sim::hotseat_match::BallisticBody::new_with_mode(
            self.packet,
            self.configuration
                .weapons
                .get(self.weapon)
                .map(|weapon| weapon.ballistic)
                .unwrap_or_else(|| {
                    super::world_objects::query_body(GroundPosition { x: 0, y: 0 }).profile
                }),
            self.configuration.friction_byte,
            0,
        );
        body.enabled = false;
        MatchProjectile {
            body,
            weapon: self.weapon,
            world: None,
            packet: self.packet,
            order,
            homing: None,
            constructor_pending: false,
            team_task_notification: false,
            blast_damage: 0,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
            dragon_ball: None,
            flame: None,
            fire_spark: None,
            common_debris: None,
            animal: None,
            mine: None,
            mine_word_9c: 0,
            physical_rank: 0,
            animal_loop: None,
            strike_carrier: None,
            strike_payload: false,
            strike_sprite: None,
        }
    }
    /// Narrow future oil-world consuming seam; current reentry is delivered to
    /// the borrowed live flame before any later constructor/RNG operation.
    pub(super) fn ignite_oil(
        &mut self,
        current: Option<&mut FlameState>,
        position: GroundPosition,
    ) -> Result<(), String> {
        w2_sim::fire_hazards::emit_oil_ignition(position, current, self)?;
        self.finish()
    }
}

impl FireWorld for NormalFireContext<'_, '_> {
    type Error = String;
    fn random(&mut self, stream: GameRandomStream) -> u32 {
        self.services
            .with_random(|random| Ok::<_, String>(random.next_u32(stream)))
            .expect("the borrowed RNG operation is infallible")
    }
    fn gravity(&self) -> i32 {
        self.services.environment().force_y
    }
    fn wind(&self) -> i32 {
        self.services.environment().force_x
    }
    fn ground_solid(&mut self, x: i32, y: i32) -> Result<bool, String> {
        super::terrain_changes::sample_417590(
            self.resources,
            self.terrain.collision(self.resources),
            [x, y],
        )
    }
    fn retirement_solid(&mut self, x: i32, y: i32) -> Result<bool, String> {
        super::terrain_changes::sample_4175b0(
            self.resources,
            self.terrain.collision(self.resources),
            [x, y],
        )
    }
    fn retirement_line(&self) -> i32 {
        self.services.environment().waterline
    }
    fn frame_counter(&self) -> i32 {
        self.services.accepted_counter() as i32
    }
    fn live_flames(&self) -> i32 {
        self.state.live_flames
    }
    fn candidate_count(&self) -> usize {
        self.projectiles.key_count()
    }
    fn candidate(&self, index: usize) -> Option<FireCandidate> {
        let key = super::entity_key(index);
        if let super::EntityKey::Actor(actor) = key {
            let actor = self.services.actors()[actor].as_ref()?;
            let landing = actor.words().body.contact.landing;
            //The original first-match iterator does not prefilter immunity.
            return Some(FireCandidate {
                key: index,
                category: landing.entry.word_78,
                position: landing.position,
            });
        }
        if let super::EntityKey::Projectile(slot) = key {
            let entry = self.projectiles.get(slot)?.as_ref()?;
            //425870 never joins the physical registry queried by this receiver.
            //Its inactive compatibility body is not a category20 collision body.
            if entry.common_debris.is_some() {
                return None;
            }
            let (category, position) = if let Some(flame) = entry.flame {
                (w2_sim::fire_hazards::FLAME_CATEGORY, flame.position)
            } else if let Some(spark) = entry.fire_spark {
                (w2_sim::fire_hazards::FIRE_SPARK_CATEGORY, spark.position)
            } else if let Some(task) = entry.dragon_ball {
                (20, GroundPosition::new(task.position[0], task.position[1]))
            } else if let Some(world) = entry.world {
                (u32::from(world.category()), entry.body.position)
            } else if entry.mine.is_some() {
                (13, entry.body.position)
            } else {
                (20, entry.body.position)
            };
            return Some(FireCandidate {
                key: index,
                category,
                position,
            });
        }
        let super::EntityKey::Grave(grave) = key else {
            return None;
        };
        let grave = self.graves.get(grave)?.as_ref()?;
        Some(FireCandidate {
            key: index,
            category: 15,
            position: grave.body.position,
        })
    }
    fn contact(
        &mut self,
        _current: &mut FlameState,
        key: usize,
        hit: FireHit,
    ) -> Result<(), String> {
        //The admitted normal registry has actor9/10 receivers. Oil23 remains
        //a real #63 owner; its future receiver calls ignite_oil with `current`.
        if key >= MATCH_WORMS {
            let super::EntityKey::Projectile(slot) = super::entity_key(key) else {
                return Err("The contacted physical world entry is unavailable.".to_owned());
            };
            let entry = self
                .projectiles
                .get_mut(slot)
                .and_then(Option::as_mut)
                .ok_or("The contacted physical world entry is unavailable.")?;
            return super::world_objects::receive_oil_contact(
                entry,
                direct_contact::DirectHit {
                    kind: FireHit::KIND,
                    position: hit.position,
                    impulse: hit.impulse,
                    damage: hit.damage,
                },
            );
        }
        self.journal.flush(self.services).string_err()?;
        direct_contact::receive_with_registry(
            key,
            direct_contact::DirectHit {
                kind: FireHit::KIND,
                position: hit.position,
                impulse: hit.impulse,
                damage: hit.damage,
            },
            self.services,
            self.resources,
            self.terrain.collision(self.resources),
            self.controls,
            self.turn,
            Some(super::terrain_tools::ExitRegistry {
                configuration: self.configuration,
                projectiles: self.projectiles,
                graves: self.graves,
            }),
            self.journal,
        )?;
        self.journal.flush(self.services).string_err()
    }
    fn construct(&mut self, seed: FlameSeed) -> Result<bool, String> {
        let slot = self.projectiles.free_slot().ok_or(super::POOL_BOUND)?;
        let next = self
            .sequence
            .checked_add(1)
            .ok_or("The live entity order is exhausted.")?;
        let appearance = self.state.appearance_serial;
        let flame = self.services.with_random(|random| {
            FlameState::construct(seed, appearance, random)
                .map_err(|error| format!("Flame constructor is unavailable: {error:?}"))
        })?;
        let mut entry = self.inactive_entry(*self.sequence);
        entry.flame = Some(flame);
        self.journal.register_projectile(
            slot,
            entry.order,
            super::common_registry::RegistrationKind::NonPhysical,
            MatchRequestJournal::source_actor(&self.packet),
        )?;
        self.projectiles[slot] = Some(entry);
        *self.sequence = next;
        self.state.appearance_serial = self.state.appearance_serial.wrapping_add(1);
        self.state.live_flames = self.state.live_flames.wrapping_add(1);
        Ok(true)
    }
    fn blast(&mut self, current: Option<&mut FlameState>, raw: FireBlast) -> Result<(), String> {
        self.emit_blast(current, raw, false)
    }
    fn stamp(&mut self, tier: FireMaskTier, x: i32, y: i32) -> Result<(), String> {
        self.changes.fire_stamp(tier, [x, y])?;
        self.terrain.materialize_mut(self.resources).stamp(
            self.resources,
            super::terrain_changes::TerrainMask::Fire(tier),
            [x, y],
        )
    }
    fn activity(&mut self) {
        //Live flames already participate in the common mandatory resolution
        //predicate. Cosmetic sparks do not; no second activity clock is added.
    }
    fn particle(&mut self, packet: FireParticle) {
        self.insert_spark(packet, true);
    }
    fn ring_particle(&mut self, packet: FireParticle) {
        //45c470 calls410ca0 directly; only45c3d0 applies the24 guard.
        #[cfg(test)]
        if self.state.presentation_allocation_failure && !self.state.flame_burst {
            return;
        }
        self.insert_spark(packet, false);
    }
    fn effect(&mut self, effect: FireEffect) {
        let result =
            (|| {
                self.journal.flush(self.services).string_err()?;
                if self.packet[0] == 0 && self.current_slot.is_none() {
                    self.journal.retain_common_cue(
                    crate::hotseat_match::common_audio::CommonCue {
                        source: crate::hotseat_match::common_audio::CommonCueSource::Environment,
                        banked: false,
                        delivery: crate::hotseat_match::common_audio::CommonCueDelivery::Queued,
                        words: effect.words,
                    },
                    &self.configuration.roster.counts[..self.configuration.teams.len()],
                ).string_err()
                } else if self.packet[0] == 0 {
                    let slot = self
                        .current_slot
                        .ok_or("The world fire source has no physical registry slot.")?;
                    let entry = self.projectiles[slot]
                        .ok_or("The world fire source has left its active visit.")?;
                    self.journal
                        .retain_queued_entity_effect(
                            super::projectile_key(slot),
                            entry.order,
                            [0, 0],
                            effect.words,
                        )
                        .string_err()
                } else {
                    let slot = self.owner_slot()?;
                    self.journal
                        .retain_fire_effect(slot, self.packet[0], effect.words)
                        .string_err()
                }
            })();
        self.record_failure(result);
    }
    fn position_notice(&mut self, _: u32, _: GroundPosition) {}
}

pub(super) enum FireEvent<'a> {
    Sprite {
        packet: w2_sim::common_effects::CommonExplosion,
    },
    SceneBubble {
        packet: [i32; 5],
    },
    Death {
        position: GroundPosition,
        name: &'a [u8],
    },
    BaseChildren {
        tasks: &'a super::draw_tasks::DrawTasks,
        scene: &'a mut super::environment_rules::SceneTasks,
    },
    TerrainBurst {
        blast: super::MatchBlast,
        effect_word: i32,
    },
    Spark {
        packet: FireParticle,
    },
    Emit {
        weapon: usize,
        packet: [u32; 11],
        profile: w2_sim::fire_hazards::PetrolFire,
        position: GroundPosition,
    },
    Visit {
        slot: usize,
        weapon: usize,
        packet: [u32; 11],
        flame: &'a mut FlameState,
    },
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dispatch(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut TerrainChanges,
    terrain: &mut LazyStagedTerrain,
    journal: &mut MatchRequestJournal,
    state: &mut FireRegistryState,
    event: FireEvent<'_>,
) -> Result<bool, String> {
    let flame_visit = matches!(&event, FireEvent::Visit { .. });
    let (weapon, packet, current_slot) = match &event {
        FireEvent::Death { .. } | FireEvent::BaseChildren { .. } => (usize::MAX, [0; 11], None),
        FireEvent::TerrainBurst { .. }
        | FireEvent::Spark { .. }
        | FireEvent::Sprite { .. }
        | FireEvent::SceneBubble { .. } => (usize::MAX, [0; 11], None),
        FireEvent::Emit { weapon, packet, .. } => (*weapon, *packet, None),
        FireEvent::Visit {
            slot,
            weapon,
            packet,
            ..
        } => (*weapon, *packet, Some(*slot)),
    };
    let mut world = NormalFireContext {
        services,
        resources,
        configuration,
        controls,
        turn,
        projectiles,
        sequence,
        graves,
        changes,
        terrain,
        journal,
        state,
        weapon,
        packet,
        current_slot,
        failure: None,
    };
    let retired = match event {
        FireEvent::Sprite { packet } => {
            world
                .journal
                .append_common_sprite(world.services, &mut world.state.common_sprites, packet)
                .string_err()?;
            false
        }
        FireEvent::SceneBubble { .. } => {
            return Err("A scene bubble must reach the existing scene task owner.".to_owned());
        }
        FireEvent::Death { position, name } => {
            //41c5d0: synchronous30power terrain/radial blast, THEN label
            //rings/grave-visible effects, THEN the following obituary draw.
            FireWorld::blast(
                &mut world,
                None,
                FireBlast {
                    position: GroundPosition::new(position.x, position.y.wrapping_add(0xa0000)),
                    effect_word: 1,
                    impulse_percent: 100,
                    power: 30,
                    flags: 0,
                },
            )?;
            w2_sim::common_effects::emit_death_labels(
                name,
                position,
                &mut world,
                |world, packet| {
                    world
                        .journal
                        .append_common_sprite(
                            world.services,
                            &mut world.state.common_sprites,
                            packet,
                        )
                        .string_err()?;
                    Ok(())
                },
            )
            .string_err()?;
            world.services.with_random(|random| {
                random.next_u32(GameRandomStream::State1138);
                Ok::<_, String>(())
            })?;
            false
        }
        FireEvent::BaseChildren { tasks, scene } => {
            world.advance_children(tasks, scene)?;
            false
        }
        FireEvent::TerrainBurst { blast, effect_word } => {
            let burst = w2_sim::common_effects::emit_terrain_burst(
                effect_word,
                blast.power,
                blast.position,
                &mut world,
                |world| {
                    world.changes.push(blast);
                    world.terrain.materialize_mut(world.resources).apply(
                        world.resources,
                        blast.position,
                        blast.power,
                    )
                },
                |world, debris| world.insert_debris(debris),
            )
            .map_err(|error| format!("Common terrain effects failed: {error:?}"))?;
            if let Some(packet) = burst.explosion {
                world
                    .journal
                    .append_common_sprite(world.services, &mut world.state.common_sprites, packet)
                    .string_err()?;
            }
            false
        }
        FireEvent::Spark { packet } => {
            FireWorld::particle(&mut world, packet);
            false
        }
        FireEvent::Emit {
            profile, position, ..
        } => {
            w2_sim::fire_hazards::emit_petrol(profile, position, &mut world)?;
            false
        }
        FireEvent::Visit { flame, .. } => flame.advance(&mut world)?,
    };
    world.finish()?;
    if retired && flame_visit {
        world.state.live_flames = world
            .state
            .live_flames
            .checked_sub(1)
            .ok_or("The live flame count is inconsistent.")?;
    }
    Ok(!retired)
}
