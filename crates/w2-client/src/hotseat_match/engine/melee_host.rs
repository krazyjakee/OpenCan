//! ROOT-owned borrowed boundary for the actual melee adapter. The child owns
//! weapon/actor/task behavior; this host retains shared registry, terrain,
//! immediate426/3fd, request retention, RNG and transaction publication.

use super::{
    CheckedHotseatSetup, MatchControls, MatchProjectile, PreparedMatchResources, TurnState,
    direct_contact, homing, request_journal::MatchRequestJournal, terrain_changes::TerrainChanges,
};
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ground_step::GroundPosition,
    melee::{ContactCandidate, ContactHit, DragonBallTask},
    motion_step::MotionVelocity,
    worm_movement::{MovementMatchServices, MovementRequest},
};

pub(super) struct NormalMeleeContext<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub effects: super::fire_host::CommonEffects<'a>,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut TerrainChanges,
    pub journal: &'a mut MatchRequestJournal,
    pub kamikaze_started: &'a mut bool,
    /// The caller's current ordered task/source owner, not a second registry.
    pub task_source: Option<(u32, usize)>,
}

impl NormalMeleeContext<'_, '_> {
    pub fn record_retirement(&mut self, slot: usize, descriptor_ms: i32) -> Result<(), String> {
        let eligible = self.turn.active.map(super::super::controls::physical_slot) == Some(slot)
            && self
                .services
                .actor(slot)
                .string_err()?
                .health()
                .is_some_and(|health| health.current > 0);
        self.turn.record_weapon_retirement(descriptor_ms, eligible);
        Ok(())
    }

    ///Common4194f0 entry only. The owned adapter supplies selected provider
    ///metadata/launch behavior after this, using provider-only writes in-mode.
    pub fn enter_mode(&mut self, slot: usize, mode: u32) -> Result<(), String> {
        self.journal.flush(self.services).string_err()?;
        if mode == 0x83 {
            let health = self
                .services
                .actor(slot)
                .string_err()?
                .health()
                .ok_or("The drowning actor has no roster health.")?
                .current;
            if health != 0 {
                self.services.damage(slot, health, 1).string_err()?;
            }
            self.before_mode_entry(slot)?;
            //The same selected-Water provider is required and checked before
            //normal Start; melee drowning enters it after health/before-entry.
            let pose = self.resources.common_drowning_pose()?;
            self.services
                .enter_match_pose(slot, mode, true, &[pose])
                .string_err()?;
        } else {
            self.before_mode_entry(slot)?;
            let selected = self.controls.selected_weapons[slot];
            if mode == 0x65 && self.configuration.weapons[selected].terrain_tool.is_some() {
                let current = self
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .provider
                    .current
                    .resource_8;
                let resource = match current {
                    0x90 | 0x93 => Some(0x94),
                    0x5e => Some(0x61),
                    _ => None,
                };
                let pose = resource
                    .map(|resource| self.resources.pose(resource, 0))
                    .transpose()?;
                let terrain = self.changes.staged(self.resources)?;
                let mask = w2_sim::terrain::MonoMask::new(
                    self.resources.terrain.mask().layout(),
                    &terrain.collision,
                )
                .string_err()?;
                self.services
                    .enter_dig_idle(
                        slot,
                        w2_sim::worm_movement::MovementTerrain::new(
                            mask,
                            self.resources.worm.mask(),
                            self.resources.worm.offset.0,
                            self.resources.worm.offset.1,
                        ),
                        pose,
                    )
                    .string_err()?;
            } else if mode == 0x65 {
                //An ordinary65 entry also runs41fd10's table row, so Prod's
                //retained123 thrust clears to its126 follow-through.
                let actor = self.services.actor(slot).string_err()?;
                let (clear, poses) =
                    super::idle_pose::entry(actor, &self.controls.surrendered, self.resources)
                        .string_err()?;
                self.services
                    .enter_match_pose(slot, mode, clear, &poses)
                    .string_err()?;
            } else {
                self.services
                    .enter_match_pose(slot, mode, false, &[])
                    .string_err()?;
            }
        }
        self.journal.flush(self.services).string_err()
    }
    fn before_mode_entry(&mut self, slot: usize) -> Result<(), String> {
        let terrain = self.changes.staged(self.resources)?;
        super::terrain_tools::before_entry(
            self.services,
            self.controls,
            self.resources,
            &terrain.collision,
            Some(super::terrain_tools::ExitRegistry {
                configuration: self.configuration,
                projectiles: self.projectiles,
                graves: self.graves,
            }),
            slot,
        )
    }
    pub fn overlaps(&self, kind: super::melee::MeleeMask, pixel: [i32; 2]) -> Result<bool, String> {
        let terrain = self.changes.staged(self.resources)?;
        let destination = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            &terrain.collision,
        )
        .string_err()?;
        let footprint = self.resources.melee_mask(kind)?;
        let source = footprint.mask();
        for y in 0..i32::from(source.layout().height()) {
            for x in 0..i32::from(source.layout().width()) {
                if source.get(x, y) != 0
                    && destination.get(
                        pixel[0].wrapping_add(footprint.offset.0).wrapping_add(x),
                        pixel[1].wrapping_add(footprint.offset.1).wrapping_add(y),
                    ) != 0
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    pub fn solid(&self, pixel: [i32; 2]) -> Result<bool, String> {
        let terrain = self.changes.staged(self.resources)?;
        super::terrain_changes::sample_417590(self.resources, &terrain, pixel)
    }
    ///Complete4175b0 returns zero without sampling any plane or waterline.
    ///The legacy leaf name is retained to match the common host API. Actual
    ///Kamikaze drowning uses its separate Y/waterline comparison below.
    pub fn water(&self, pixel: [i32; 2]) -> Result<bool, String> {
        let terrain = self.changes.staged(self.resources)?;
        super::terrain_changes::sample_4175b0(self.resources, &terrain, pixel)
    }
    ///45c000 cue17, kind5, scale2/1, final word0.
    pub fn dragon_water_sound(&mut self, source: u32) -> Result<(), String> {
        //The committed tag12 consumer resolves cue17/kind5 to2/1, final0.
        self.sound(source, 0x17, 5)
    }
    pub fn eliminate(&mut self, slot: usize) -> Result<(), String> {
        self.journal.flush(self.services).string_err()?;
        let current = self
            .services
            .actor(slot)
            .string_err()?
            .health()
            .ok_or("The terminal actor has no admitted roster health.")?
            .current;
        if current != 0 {
            self.services.damage(slot, current, 1).string_err()?;
        }
        //Reuse the accepted418bc0 obituary draw only.41c5d0 label particles
        //and the ordinary death/grave explosion do not occur on this path.
        self.services.with_random(|random| {
            Ok::<_, String>(random.next_u32(w2_sim::random::GameRandomStream::State1138))
        })?;
        self.enter_mode(slot, 0x84)?;
        self.journal.flush(self.services).string_err()?;
        self.journal
            .remove_entity(super::common_registry::RegistryEntity::Actor { slot: slot as u8 })?;
        self.services.remove_actor(slot).string_err()?;
        self.controls.finish_ammunition(slot);
        self.controls.melee[slot].interrupt();
        self.controls.firearms[slot].interrupt();
        self.controls.terrain_tools[slot].interrupt();
        self.controls.firearm_loop[slot] = false;
        if self.turn.active.map(super::super::controls::physical_slot) == Some(slot) {
            self.turn.skip();
        }
        Ok(())
    }

    pub fn environment(&self) -> super::melee::MeleeEnvironment {
        super::melee::MeleeEnvironment {
            //428650 sets shared1140 for typed word1; 4403e0 clears it.
            special_1140: self.controls.cheat_shared
                & super::cheats::bit(w2_sim::cheat_codes::CheatCode::One)
                != 0,
            ..super::melee::MeleeEnvironment::normal(
                self.configuration.force_borders,
                self.resources.terrain.opaque_scalar(),
                self.services.environment().waterline,
            )
        }
    }
    pub fn owner_slot(&self, source: u32) -> Result<usize, String> {
        if source < MATCH_WORMS as u32 {
            return Ok(source as usize);
        }
        self.task_source
            .filter(|(task, _)| *task == source)
            .map(|(_, slot)| slot)
            .ok_or_else(|| "The melee task has no admitted source identity.".to_owned())
    }
    pub fn candidate_count(&self) -> usize {
        self.projectiles.key_count()
    }
    pub fn candidate(&self, index: usize) -> Option<ContactCandidate> {
        let key = super::entity_key(index);
        if let super::EntityKey::Actor(index) = key {
            let actor = self.services.actors()[index].as_ref()?;
            let words = actor.words();
            //The actual registry iterator retains this allocated actor even
            //when64 disables physical stepping.4218c0 has no enabled84 gate;
            //the direct flag owns f0 filtering and426 owns6d immunity/latch.
            return Some(ContactCandidate {
                entity: index as u32,
                category: words.body.contact.landing.entry.word_78 as u8,
                position: [
                    words.body.contact.landing.position.x,
                    words.body.contact.landing.position.y,
                ],
                filtered: !super::super::controls::ready(actor),
            });
        }
        if let super::EntityKey::Projectile(slot) = key {
            let entry = self.projectiles.get(slot)?.as_ref()?;
            return (entry.dragon_ball.is_none()
                && entry.flame.is_none()
                && entry.body.enabled
                && !entry.body.removed)
                .then_some(ContactCandidate {
                    entity: index as u32,
                    category: entry
                        .world
                        .map(|world| world.category())
                        .unwrap_or(if entry.mine.is_some() { 13 } else { 20 }),
                    position: [entry.body.position.x, entry.body.position.y],
                    filtered: entry.body.velocity.x != 0
                        || entry.body.velocity.y != 0
                        || entry.body.active_force != 0
                        || entry.body.wet_word != 0,
                });
        }
        let super::EntityKey::Grave(grave) = key else {
            return None;
        };
        let grave = self.graves.get(grave)?.as_ref()?;
        (!grave.body.removed && grave.body.enabled).then_some(ContactCandidate {
            entity: index as u32,
            category: 15,
            position: [grave.body.position.x, grave.body.position.y],
            filtered: grave.active(),
        })
    }
    pub fn hit(&mut self, target: u32, hit: ContactHit) -> Result<(), String> {
        if target >= MATCH_WORMS as u32 {
            let super::EntityKey::Projectile(slot) = super::entity_key(target as usize) else {
                return Err("The contacted physical entity is unavailable.".to_owned());
            };
            let entry = self
                .projectiles
                .get_mut(slot)
                .and_then(Option::as_mut)
                .ok_or("The contacted physical entity is unavailable.")?;
            return super::placed_host::receive_contact(
                entry,
                direct_contact::DirectHit {
                    kind: hit.kind,
                    position: GroundPosition::new(hit.origin[0], hit.origin[1]),
                    impulse: MotionVelocity::new(hit.impulse[0], hit.impulse[1]),
                    damage: hit.damage,
                },
            );
        }
        let terrain = self.changes.staged(self.resources)?;
        self.journal.flush(self.services).string_err()?;
        direct_contact::receive_with_registry(
            target as usize,
            direct_contact::DirectHit {
                kind: hit.kind,
                position: GroundPosition::new(hit.origin[0], hit.origin[1]),
                impulse: MotionVelocity::new(hit.impulse[0], hit.impulse[1]),
                damage: hit.damage,
            },
            self.services,
            self.resources,
            &terrain.collision,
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
    pub fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), String> {
        let slot = self.owner_slot(source)?;
        self.journal.flush(self.services).string_err()?;
        if self.services.actors()[slot].is_some() {
            self.services
                .emit_match_effect_kind(slot, cue, kind)
                .string_err()?;
            self.journal.flush(self.services).string_err()
        } else {
            if !matches!(kind, 3 | 5) {
                return Err("The melee effect kind is unsupported.".to_owned());
            }
            self.journal
                .retain_detached(
                    slot,
                    MovementRequest {
                        tag: 12,
                        words: [
                            u32::from(self.configuration.teams[slot / 8].raw_team),
                            cue,
                            kind,
                        ],
                    },
                )
                .string_err()
        }
    }
    pub fn effect(&mut self, source: u32, words: [i32; 12]) -> Result<(), String> {
        self.owner_slot(source)?;
        //45c920 copies this generic twelve-word42e request immediately. The
        //same task7/0 pool owns its later3ed update/draw and64-record refusal.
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
    ///Actual4171e0 primary401b17 then holder ring402044. Collision is cleared;
    ///indexed soil/clear/preserve precedes grass on surviving collision.
    ///Material remains unchanged. The host owns all three staged planes.
    pub fn erase(&mut self, mask: super::melee::MeleeMask, pixel: [i32; 2]) -> Result<(), String> {
        self.changes.stamp(mask, pixel)
    }
    /// Kind1 blast, variation0, impulse100. Includes the synchronous shared
    /// crater/RNG/3fd registry route before returning to self-elimination.
    pub fn blast(&mut self, position: [i32; 2], power: i32) -> Result<(), String> {
        let blast = super::MatchBlast {
            position: GroundPosition::new(position[0], position[1]),
            power,
            impulse_percent: 100,
            percentage_notice: false,
        };
        let mut terrain = self.changes.stage(self.resources)?;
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
                terrain: &mut terrain,
                journal: self.journal,
            },
            blast,
            1,
        )?;
        super::settle_registered_blast(
            blast,
            self.services,
            self.resources,
            &terrain.collision,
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
            None,
            &mut self.journal.blast_tiers,
        )
    }
    pub fn spawn_dragon_ball(
        &mut self,
        weapon: usize,
        task: DragonBallTask,
    ) -> Result<u32, String> {
        let slot = self.projectiles.free_slot().ok_or(super::POOL_BOUND)?;
        let next = self
            .effects
            .sequence
            .checked_add(1)
            .ok_or("The child sequence is exhausted.")?;
        let packet = task.packet.map(|word| word as u32);
        let mut body = w2_sim::hotseat_match::BallisticBody::new_with_mode(
            packet,
            self.configuration.weapons[weapon].ballistic,
            self.configuration.friction_byte,
            0,
        );
        body.enabled = false;
        self.journal.register_projectile(
            slot,
            *self.effects.sequence,
            super::common_registry::RegistrationKind::NonPhysical,
            MatchRequestJournal::source_actor(&packet),
        )?;
        self.projectiles[slot] = Some(MatchProjectile {
            body,
            weapon,
            world: None,
            packet,
            order: *self.effects.sequence,
            homing: None,
            constructor_pending: false,
            team_task_notification: false,
            blast_damage: 0,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
            dragon_ball: Some(task),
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
        });
        *self.effects.sequence = next;
        Ok(super::projectile_key(slot) as u32)
    }
}
