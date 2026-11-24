//! Shared registry/transaction capabilities consumed by the owned58 carrier.
//! Carrier decisions, payload production and visit order remain in air_strikes.
use super::air_strikes::{StrikePayload, StrikeSettings};
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::air_strikes::{CarrierHost, CarrierState, CarrierVisit, payload_packet};
use w2_sim::cluster_weapons::{ChildConstruction, FragmentHost};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::MovementMatchServices;

struct NormalStrikeWorld<'a, 'session, C, E, F, A> {
    settings: StrikeSettings,
    services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    construct: C,
    effect: E,
    focus: F,
    activity: A,
}

impl<'session, C, E, F, A> FragmentHost for NormalStrikeWorld<'_, 'session, C, E, F, A>
where
    C: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<ChildConstruction, String>,
{
    type Error = String;
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, String>,
    ) -> Result<R, String> {
        self.services.with_random(consume)
    }
    fn construct_child(&mut self, packet: [u32; 11]) -> Result<ChildConstruction, String> {
        (self.construct)(self.services, packet)
    }
}

impl<'session, C, E, F, A> CarrierHost for NormalStrikeWorld<'_, 'session, C, E, F, A>
where
    C: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<ChildConstruction, String>,
    E: FnMut(&mut MovementMatchServices<'session, MATCH_WORMS>, [u32; 5]) -> Result<(), String>,
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        u32,
        GroundPosition,
    ) -> Result<(), String>,
    A: FnMut(&mut MovementMatchServices<'session, MATCH_WORMS>) -> Result<(), String>,
{
    type Error = String;
    fn emit_payload(
        &mut self,
        parent: [u32; 11],
        position: GroundPosition,
        horizontal_percent: i32,
    ) -> Result<(), String> {
        match self.settings.payload {
            //Consume the actual57 producer, including its packet8==0 and
            //absence of preallocation RNG, rather than a walking Sheep alias.
            StrikePayload::Sheep(profile) => {
                profile.emit_from_carrier(parent, position, horizontal_percent, self)?;
            }
            StrikePayload::Ordinary(_) | StrikePayload::Special(_) => {
                self.construct_child(payload_packet(parent, position, horizontal_percent))?;
            }
        }
        Ok(())
    }
    fn cue(
        &mut self,
        effect: u32,
        kind: u32,
        scale: u32,
        frequency: u32,
        trailing: u32,
    ) -> Result<(), String> {
        (self.effect)(self.services, [effect, kind, scale, frequency, trailing])
    }
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), String> {
        (self.focus)(self.services, kind, position)
    }
    fn activity(&mut self) -> Result<(), String> {
        (self.activity)(self.services)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn carrier_visit(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut terrain_changes::TerrainChanges,
    terrain: &mut terrain_changes::LazyStagedTerrain,
    journal: &mut request_journal::MatchRequestJournal,
    fire: &mut fire_host::FireRegistryState,
    focus: &mut [u32; 5],
    busy: &mut bool,
    slot: usize,
    active: &mut MatchProjectile,
    construct: bool,
) -> Result<bool, String> {
    let settings = configuration.weapons[active.weapon]
        .strike
        .ok_or("The registered strike carrier has no checked profile.")?;
    let mut state = active
        .strike_carrier
        .take()
        .ok_or("The registry entry is not a strike carrier.")?;
    let weapon = active.weapon;
    let packet = active.packet;
    let order = active.order;
    let shared = RefCell::new((controls, turn, graves, journal, fire));
    let mut world = NormalStrikeWorld {
        settings,
        services,
        construct: |services: &mut MovementMatchServices<'_, MATCH_WORMS>, packet| {
            if projectiles.iter().all(Option::is_some) {
                return Ok(ChildConstruction::AllocationFailed);
            }
            let mask = w2_sim::terrain::MonoMask::new(
                resources.terrain.mask().layout(),
                terrain.collision(resources),
            )
            .string_err()?;
            let mut shared = shared.borrow_mut();
            let (controls, turn, graves, journal, fire) = &mut *shared;
            let child = launch_into(
                configuration,
                resources,
                services.actors(),
                projectiles,
                sequence,
                Some(mask),
                weapon,
                packet,
                journal,
            )?;
            let blocked = projectiles[child]
                .expect("registered strike payload")
                .constructor_pending;
            homing::finish_constructors_with_context(homing::ConstructorContext {
                configuration,
                resources,
                services,
                controls,
                turn,
                projectiles,
                sequence,
                graves,
                changes,
                journal,
                fire: Some(fire),
                missing_fire_error: "The strike carrier constructor lost its fire owner.",
            })?;
            terrain.refresh_from(resources, changes)?;
            Ok(if blocked {
                ChildConstruction::ExplodedAtConstruction
            } else {
                ChildConstruction::Placed
            })
        },
        effect: |services: &mut MovementMatchServices<'_, MATCH_WORMS>, words| {
            let mut shared = shared.borrow_mut();
            let journal = &mut shared.3;
            journal.flush(services).string_err()?;
            //The registry identity remains valid after the source worm is gone.
            journal
                .retain_queued_entity_effect(
                    super::projectile_key(slot),
                    order,
                    [packet[0], packet[1]],
                    words,
                )
                .string_err()
        },
        focus: |_: &mut MovementMatchServices<'_, MATCH_WORMS>, kind, position: GroundPosition| {
            if kind != 7 {
                return Err("The strike focus group is unsupported.".to_owned());
            }
            //Cached45caa0 group7 accumulates this shared five-word region.
            if focus[0] == 0 {
                *focus = [
                    1,
                    position.x as u32,
                    position.y as u32,
                    position.x as u32,
                    position.y as u32,
                ];
            } else {
                focus[1] = (focus[1] as i32).min(position.x) as u32;
                focus[2] = (focus[2] as i32).min(position.y) as u32;
                focus[3] = (focus[3] as i32).max(position.x) as u32;
                focus[4] = (focus[4] as i32).max(position.y) as u32;
            }
            Ok(())
        },
        activity: |services: &mut MovementMatchServices<'_, MATCH_WORMS>| {
            *busy = true;
            let mut shared = shared.borrow_mut();
            let journal = &mut shared.3;
            journal.flush(services).string_err()?;
            journal
                .retain_entity_activity(super::projectile_key(slot), [12, 0, 0])
                .string_err()
        },
    };
    let visit = if construct {
        state.construct(settings.carrier, &mut world)?
    } else {
        state.advance(settings.carrier, &mut world)?
    };
    active.strike_carrier = Some(state);
    Ok(visit == CarrierVisit::Retain)
}

///Only physical registration lives here. The owned constructor runs AFTER
///allocation and may emit every payload synchronously before returning.
#[allow(clippy::too_many_arguments)]
pub(super) fn register_carrier(
    configuration: &CheckedHotseatSetup,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    weapon: usize,
    packet: [u32; 11],
    journal: &mut request_journal::MatchRequestJournal,
) -> Result<Option<usize>, String> {
    let settings = configuration.weapons[weapon]
        .strike
        .ok_or("No checked strike carrier profile.")?;
    let slot = projectiles.free_slot().ok_or(super::POOL_BOUND)?;
    let next = sequence
        .checked_add(1)
        .ok_or("The registry appearance sequence is exhausted.")?;
    let mut body = BallisticBody::new_with_mode(
        packet,
        configuration.weapons[weapon].ballistic,
        configuration.friction_byte,
        0,
    );
    body.enabled = false;
    journal.register_projectile(
        slot,
        *sequence,
        super::common_registry::RegistrationKind::NonPhysical,
        request_journal::MatchRequestJournal::source_actor(&packet),
    )?;
    projectiles[slot] = Some(MatchProjectile {
        body,
        weapon,
        world: None,
        packet,
        order: *sequence,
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
        strike_carrier: Some(CarrierState::new(settings.carrier, packet)),
        strike_payload: false,
        strike_sprite: None,
    });
    *sequence = next;
    Ok(Some(slot))
}

///Lend the same sweep to the actual payload owner's contact adapter. The
///shared receiver commits terrain/health/RNG before the next query in that sweep.
#[allow(clippy::too_many_arguments)]
pub(super) fn contact<'world>(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &'world PreparedMatchResources,
    configuration: &'world CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    projectiles: &mut ProjectilePool,
    mut effects: fire_host::CommonEffects<'_>,
    scene_tasks: &mut environment_rules::SceneTasks,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut terrain_changes::TerrainChanges,
    journal: &mut request_journal::MatchRequestJournal,
    marker: &mut [u32; 5],
    body: &mut BallisticBody,
    contacts: &mut animal_host::StagedContacts<'world>,
    packet: [u32; 11],
    order: u64,
    slot: usize,
    weapon: usize,
    hit: w2_sim::hotseat_match::ContactBody,
    edge: u32,
) -> Result<bool, String> {
    let payload = configuration.weapons[weapon]
        .strike
        .ok_or("No checked strike contact profile.")?
        .payload;
    let mut loop_cue = None;
    if let air_strikes::StrikePayload::Sheep(profile) = payload {
        let continued = services.with_random(|random| {
            Ok::<_, String>(body.respond_to_contact(hit, edge, random, contacts))
        })?;
        if !continued {
            return Ok(false);
        }
        profile.after_base_contact(
            edge,
            &mut animal_host::NormalAnimalContext {
                configuration,
                services,
                resources,
                controls,
                turn,
                projectiles,
                effects,
                scene_tasks,
                graves,
                changes,
                journal,
                marker,
                body,
                contacts,
                packet,
                order,
                registry_slot: slot,
                loop_cue: &mut loop_cue,
            },
        )?;
        return Ok(true);
    }
    let mut emit = |services: &mut MovementMatchServices<'_, MATCH_WORMS>,
                    contacts: &mut animal_host::StagedContacts<'_>,
                    cue: Option<[u32; 4]>,
                    blast: Option<MatchBlast>| {
        if let Some(cue) = cue {
            journal.flush(services).string_err()?;
            journal
                .retain_entity_effect(
                    super::projectile_key(slot),
                    order,
                    [packet[0], packet[1]],
                    [cue[0], 0, cue[1], cue[2], cue[3]],
                )
                .string_err()?;
        }
        if let Some(blast) = blast {
            effects.terrain_burst(
                fire_host::TerrainEffectInputs {
                    services,
                    resources,
                    configuration,
                    controls,
                    turn,
                    projectiles,
                    graves,
                    changes,
                    terrain: &mut contacts.stage.borrow_mut(),
                    journal,
                },
                blast,
                1,
            )?;
            let rows = contacts.stage.borrow().collision(resources).to_vec();
            settle_registered_blast(
                blast,
                services,
                resources,
                &rows,
                controls,
                turn,
                graves,
                journal,
                configuration,
                projectiles,
            )?;
            homing::receive_projectile_blast(
                projectiles,
                blast,
                Some(order),
                &mut journal.blast_tiers,
            )?;
        }
        Ok::<_, String>(())
    };
    match payload {
        air_strikes::StrikePayload::Ordinary(profile) => air_strikes::NormalStrikeContact {
            body,
            contacts,
            services,
            emit: |services: &mut MovementMatchServices<'_, MATCH_WORMS>,
                   contacts: &mut animal_host::StagedContacts<'_>,
                   event: air_strikes::StrikeContactEvent| match event {
                air_strikes::StrikeContactEvent::Cue(words) => {
                    emit(services, contacts, Some(words), None)
                }
                air_strikes::StrikeContactEvent::Blast {
                    position,
                    impulse_percent,
                    power,
                } => emit(
                    services,
                    contacts,
                    None,
                    Some(MatchBlast {
                        position,
                        impulse_percent,
                        percentage_notice: false,
                        power,
                    }),
                ),
            },
        }
        .contact(profile, hit, edge),
        air_strikes::StrikePayload::Special(profile) => special_weapons::NormalDonkeyContact {
            body,
            contacts,
            services,
            emit: |services: &mut MovementMatchServices<'_, MATCH_WORMS>,
                   contacts: &mut animal_host::StagedContacts<'_>,
                   event: special_weapons::DonkeyContactEvent| match event {
                special_weapons::DonkeyContactEvent::Cue(words) => {
                    emit(services, contacts, Some(words), None)
                }
                special_weapons::DonkeyContactEvent::Blast(blast) => emit(
                    services,
                    contacts,
                    None,
                    Some(MatchBlast {
                        position: blast.position,
                        impulse_percent: blast.impulse_percent,
                        percentage_notice: false,
                        power: blast.power,
                    }),
                ),
            },
        }
        .contact(profile, hit, edge),
        air_strikes::StrikePayload::Sheep(_) => unreachable!("owned Sheep adapter returned above"),
    }
}

///Transient borrowed common receiver for the owned class3 actor adapter.
///Admission is a read-only view captured from the actual active actor.
pub(super) struct NormalStrikeActorContext<'a> {
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut terrain_changes::TerrainChanges,
    pub journal: &'a mut request_journal::MatchRequestJournal,
    pub fire: &'a mut fire_host::FireRegistryState,
    pub launches: &'a mut Vec<(usize, [u32; 11])>,
    pub focus: &'a mut [u32; 5],
    pub busy: &'a mut bool,
    pub roster_guard: u32,
}
/// Neutral capabilities over actual controls/provider/journal storage. ROOT
/// implements these primitive operations in its common borrowed context; the
/// class3 child owns every branch and never installs another action loop.
impl NormalStrikeActorContext<'_> {
    pub(super) fn admission(&self, slot: usize) -> air_strikes::StrikeAdmission {
        let index = self.controls.selected_weapons[slot];
        air_strikes::StrikeAdmission {
            selected: self.configuration.weapons[index].id.value(),
            action_260: u32::from(
                self.controls.shooting[slot].phase == w2_sim::hotseat_match::ShotPhase::Aiming,
            ),
            roster_guard: self.roster_guard,
            stock_available: self.turn.active.map(physical_slot) == Some(slot)
                && self.turn.phase == w2_sim::hotseat_match::TurnPhase::Active
                && self.controls.ammunition[index][slot / 8] != 0,
            target_admitted: self.controls.targets[slot].is_some()
                && self.controls.strike_direction[slot] != 0,
            raw_lnd_scalar: self.resources.terrain.opaque_scalar(),
        }
    }
    pub(super) fn begin_common_action(
        &mut self,
        _: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        let cells = &mut self.controls.animal_actor[slot];
        cells.selected_168 = self.configuration.weapons[self.controls.selected_weapons[slot]]
            .id
            .value();
        cells.ordinal_264 = 1;
        cells.total_268 = 1;
        self.controls.shooting[slot].charge = 0;
        Ok(())
    }
    pub(super) fn phase(&self, slot: usize) -> w2_sim::hotseat_match::ShotPhase {
        self.controls.shooting[slot].phase
    }
    pub(super) fn counter(&self, slot: usize) -> i32 {
        self.controls.shooting[slot].remaining()
    }
    ///Actual actor220, distinct from the provider's elapsed animation phase.
    pub(super) fn aim_phase(&self, slot: usize) -> u32 {
        self.controls.shooting[slot].aim as u32
    }
    pub(super) fn set_phase(
        &mut self,
        slot: usize,
        phase: w2_sim::hotseat_match::ShotPhase,
        counter: i32,
    ) {
        self.controls.shooting[slot].set_action_phase(phase, counter);
    }
    pub(super) fn launch_input(
        &self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> w2_sim::air_strikes::StrikeLaunchInput {
        let actor = services.actor(slot).expect("current strike actor");
        let words = actor.words();
        w2_sim::air_strikes::StrikeLaunchInput {
            position: words.body.contact.landing.position,
            direction: self.controls.strike_direction[slot],
            target: self.controls.targets[slot]
                .expect("admitted strike target")
                .point(),
            identity: [
                words.body.contact.landing.entry.word_134,
                words.body.contact.landing.entry.word_138,
            ],
            fuse_choice: i32::from(self.controls.shooting[slot].fuse),
            bounce_choice: i32::from(self.controls.shooting[slot].high_bounce),
        }
    }
    /// Enter the common actor mode without another family principal.
    pub(super) fn enter_mode(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        mode: u32,
    ) -> Result<(), String> {
        super::actor_access::enter_actor_pose(
            services,
            self.resources,
            self.controls,
            self.journal,
            slot,
            mode,
            false,
            &[],
        )
    }
    ///420580 resets the existing current phase when its resource matches,
    ///otherwise clears and replaces it with the requested checked pose.
    pub(super) fn reset_or_replace_provider(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        resource: u32,
        phase: u32,
    ) -> Result<(), String> {
        if services
            .actor(slot)
            .string_err()?
            .words()
            .provider
            .current
            .resource_8
            == resource
        {
            services.set_match_phase(slot, phase).string_err()
        } else {
            let pose = self.resources.pose(resource, phase)?;
            services
                .set_match_provider(slot, true, &[pose])
                .string_err()
        }
    }
    ///The original provider virtual1c append, with that resource's own phase.
    pub(super) fn append_provider(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        resource: u32,
    ) -> Result<(), String> {
        let pose = self.resources.pose(resource, 0)?;
        services
            .set_match_provider(slot, false, &[pose])
            .string_err()
    }
    pub(super) fn bank_sound(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        cue: u32,
        kind: u32,
    ) -> Result<(), String> {
        services
            //420580 resolves BOTH alternatives through45bec0, then queues
            //45c000 at priority5/3. They are bank speech, not global effects
            //or actor-owned direct handles. Keep its already-consumed draw.
            .emit_match_queued_cue(slot, cue, kind, true)
            .string_err()?;
        self.journal.flush(services).string_err()
    }
    ///425060 -> actual registered class14 constructor; it runs its immediate
    ///zero-sprite emissions before returning, not on a deferred child list.
    pub(super) fn construct_carrier(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        _settings: air_strikes::StrikeSettings,
        packet: [u32; 11],
    ) -> Result<(), String> {
        let weapon = self.controls.selected_weapons[slot];
        self.controls.ammo_pending[slot] = true;
        self.journal.flush(services).string_err()?;
        self.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [
                        packet[0],
                        packet[1],
                        self.configuration.weapons[weapon].id.value(),
                    ],
                },
            )
            .string_err()?;
        let sequence = self.controls.animal_actor[slot];
        let mode = super::actor_access::actor_mode(services, slot)?;
        let uses = if matches!(mode, 0x79 | 0x7a) {
            self.controls.mobility[slot].uses_258
        } else {
            sequence.uses_258 as i32
        };
        let mut terrain =
            terrain_changes::LazyStagedTerrain::from_changes(self.resources, self.changes)?;
        inventory_actions::record_team_firing_sequence(
            services,
            self.turn,
            self.resources,
            Some(terrain.collision(self.resources)),
            slot,
            [uses, sequence.limit_25c],
            self.configuration.weapons[weapon].counts_attack(),
        )?;
        self.turn.record_weapon_retirement(
            self.configuration.weapons[weapon].fire_retreat_ms,
            self.turn.active.map(physical_slot) == Some(slot),
        );
        self.launches.push((weapon, packet));
        let Some(index) = register_carrier(
            self.configuration,
            self.projectiles,
            self.sequence,
            weapon,
            packet,
            self.journal,
        )?
        else {
            return Ok(());
        };
        let mut active = self.projectiles[index].expect("registered strike carrier");
        let keep = carrier_visit(
            services,
            self.resources,
            self.configuration,
            self.controls,
            self.turn,
            self.projectiles,
            self.sequence,
            self.graves,
            self.changes,
            &mut terrain,
            self.journal,
            self.fire,
            self.focus,
            self.busy,
            index,
            &mut active,
            true,
        )?;
        if !keep {
            self.journal.remove_projectile(index, active.order)?;
        }
        self.projectiles[index] = keep.then_some(active);
        Ok(())
    }
    ///Existing419480/425 acknowledgment, one ammo debit and turn retirement.
    pub(super) fn finish_action(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        super::actor_access::finish_actor_action(services, self.controls, self.journal, slot, false)
    }
}
