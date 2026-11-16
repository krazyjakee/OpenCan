//! Borrowed common services for the installed placed-explosive adapters.
//! Family arithmetic, proximity, arming, fuses and dud selection stay in55.
use super::placed_explosives::NormalMineContext;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::placed_explosives::{MineCandidate, MineDudDeck};
use w2_sim::worm_movement::MovementMatchServices;

/// Caller-bound native view inputs, retained separately from simulation.
/// None at the owner means this context has not been supplied. No default
/// local kind, replay word or original constructor30c value is inferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ActorCameraViewContext {
    pub raw_local_kind_9d44: u8,
    pub raw_replay_a788: u32,
}

///Shared registry278 and3144 group outputs, independent of family timers.
///The accepted drain decrements278 before3e9. Scorebar/water/mine activity
///can refresh that SAME word later during3ea; actor278 is a separate timer.
///Actor view fields are provisional copies in the enclosing match transaction;
///only its successful outer tick may commit them. They are never canonical.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RegistryActivity {
    pub pending_278: u32,
    pub focus: [[u32; 5]; 13],
    ///42c200 active-grave group13, consumed only by presentation.
    ///This derived view output never enters gameplay/canonical authority.
    pub camera_grave: [u32; 5],
    /// Derived418a80 actor regions, folded only at actual producer visits.
    /// These are separate from the canonical shared focus records above.
    pub camera_actor: [[u32; 5]; 13],
    /// One derived refresh latch per existing physical worm slot. The low48
    /// bits name sparse physical slots; no additional actor or timer exists.
    /// Default zero initializes Rust storage only, not native constructor30c.
    pub camera_actor_refresh: u64,
    pub camera_actor_context: Option<ActorCameraViewContext>,
}
impl RegistryActivity {
    ///4459d2..4459e9 inside the accepted4458d0 drain, before its3e9 dispatch.
    ///Stage this once in MatchCore's existing outer transaction. A later
    ///45cce0 refresh must retain12 until the following accepted drain.
    pub(super) fn begin_accepted_drain(&mut self) {
        if self.pending_278 != 0 {
            self.pending_278 = self.pending_278.wrapping_sub(1);
        }
        //4459eb..445a27 clears each represented group's active flag before
        //3e9, retaining its coordinates. Later45caa0 can start a fresh region.
        self.camera_grave[0] = 0;
        for region in &mut self.camera_actor {
            region[0] = 0;
        }
        for region in &mut self.focus {
            region[0] = 0;
        }
    }

    /// Bind checked caller inputs without deriving an offline native identity.
    pub(super) fn set_actor_camera_context(&mut self, context: Option<ActorCameraViewContext>) {
        self.camera_actor_context = context;
    }

    /// Called only for a producer already admitted by the enclosing match.
    /// A duplicate refresh coalesces until that physical actor consumes it.
    pub(super) fn request_actor_camera_refresh(&mut self, slot: usize) {
        assert!(slot < MATCH_WORMS, "actor camera physical slot");
        self.camera_actor_refresh |= 1_u64 << slot;
    }

    pub(super) fn actor_camera_refresh_pending(&self, slot: usize) -> bool {
        assert!(slot < MATCH_WORMS, "actor camera physical slot");
        self.camera_actor_refresh & (1_u64 << slot) != 0
    }

    /// Clear only the current physical actor's pending refresh at its actual
    /// prefix. The accepted drain alone must not consume these producer bits.
    pub(super) fn take_actor_camera_refresh(&mut self, slot: usize) -> bool {
        let pending = self.actor_camera_refresh_pending(slot);
        self.camera_actor_refresh &= !(1_u64 << slot);
        pending
    }

    /// Fold an already classified actor submission with the same signed point
    /// accumulator. This helper does not choose eligibility, group or cadence.
    pub(super) fn submit_actor_camera(&mut self, group: usize, position: GroundPosition) {
        super::camera_regions::point(&mut self.camera_actor[group], position);
    }
}

///A retained inert mine is not the435b40 pending-projectile count. Its actual
///motion/trigger decides activity, rather than membership of the entity pool.
pub(super) fn blocks_settlement(entry: &MatchProjectile) -> bool {
    if entry.fire_spark.is_some() || entry.common_debris.is_some() {
        return false;
    }
    if let Some(world_objects::WorldObjectState::Crate(state)) = entry.world {
        return !entry.body.removed && (state.mode == 0x67 || physically_active(&entry.body));
    }
    if let Some(world_objects::WorldObjectState::OilDrum(state)) = entry.world {
        return !entry.body.removed && (state.mode != 0 || physically_active(&entry.body));
    }
    if let Some(mine) = entry.mine {
        return !mine.removed && (mine.triggered != 0 || physically_active(&entry.body));
    }
    true
}
fn physically_active(body: &BallisticBody) -> bool {
    body.velocity.x != 0 || body.velocity.y != 0 || body.active_force != 0 || body.wet_word != 0
}

///Common nonworm413e50/426 before the owned Mine452480 suffix. This body
///has118 accumulation and virtual114 impulse, not a second worm health cell.
pub(super) fn receive_contact(
    entry: &mut MatchProjectile,
    hit: super::direct_contact::DirectHit,
) -> Result<(), String> {
    if matches!(entry.world, Some(world_objects::WorldObjectState::Crate(_))) {
        return world_objects::receive_crate_contact(entry, hit);
    }
    if matches!(
        entry.world,
        Some(world_objects::WorldObjectState::OilDrum(_))
    ) {
        return world_objects::receive_oil_contact(entry, hit);
    }
    let state = entry
        .mine
        .as_mut()
        .ok_or("The physical contact has no installed mine receiver.")?;
    entry.body.add_impulse(hit.impulse, 0);
    entry.blast_damage = entry.blast_damage.wrapping_add(hit.damage);
    state.after_direct_hit(hit.kind);
    Ok(())
}

pub(super) struct MineWorld<'a> {
    configuration: &'a CheckedHotseatSetup,
    resources: &'a PreparedMatchResources,
    controls: &'a mut MatchControls,
    turn: &'a mut TurnState,
    entries: &'a mut ProjectilePool,
    effects: fire_host::CommonEffects<'a>,
    graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &'a mut terrain_changes::TerrainChanges,
    terrain: &'a mut homing::StagedTerrain,
    journal: &'a mut request_journal::MatchRequestJournal,
    busy: &'a mut bool,
    activity: &'a mut RegistryActivity,
    current: MatchProjectile,
    current_slot: usize,
}
///Common physical/registry/receiver primitives, borrowed at the current live
///event visit. ROOT supplies these from its single existing transaction. This
///host contains no mine state machine, candidate geometry or dud algorithm.
impl MineWorld<'_> {
    pub(super) fn next_candidate(
        &mut self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        cursor: &mut usize,
    ) -> Result<Option<MineCandidate>, String> {
        while *cursor < self.entries.key_count() {
            let key = *cursor;
            *cursor += 1;
            let candidate = match super::entity_key(key) {
                super::EntityKey::Actor(key) => services.actors()[key].map(|actor| {
                    let body = actor.words().body.contact.landing;
                    MineCandidate {
                        identity: key as u32,
                        category: body.entry.word_78,
                        position: body.position,
                    }
                }),
                super::EntityKey::Projectile(slot) => {
                    let entry = if slot == self.current_slot {
                        Some(&self.current)
                    } else {
                        self.entries[slot].as_ref()
                    };
                    entry.map(|entry| {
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
                        MineCandidate {
                            identity: key as u32,
                            category,
                            position,
                        }
                    })
                }
                super::EntityKey::Grave(grave) => {
                    self.graves[grave].as_ref().map(|grave| MineCandidate {
                        identity: key as u32,
                        category: 15,
                        position: grave.body.position,
                    })
                }
                super::EntityKey::Terrain => None,
            };
            if candidate.is_some() {
                return Ok(candidate);
            }
        }
        Ok(None)
    }
    pub(super) fn wet_f4(&self, body: &BallisticBody) -> bool {
        body.wet_word != 0
    }
    pub(super) fn touching_e8(&self, body: &BallisticBody) -> bool {
        body.guard_ec != 0
    }
    pub(super) fn physically_active_f0(&self, body: &BallisticBody) -> bool {
        physically_active(body)
    }
    ///Only the actual shared numeric leaf setter, not an arming algorithm.
    pub(super) fn coefficient_94(&mut self, body: &mut BallisticBody, value: i32) {
        body.motion.contact_bc = value;
    }
    pub(super) fn setter_58(&mut self, _body: &mut BallisticBody, value: u32) {
        //The sole retained88 is MineState.response_88; its event writes1
        //immediately after finish_arming returns. There is no second88 in
        //BallisticBody and numeric58 does not enable the separate body84.
        debug_assert_eq!(value, 1);
    }
    pub(super) fn refresh_physical_order(&mut self, _source: u32, wet: bool) {
        //452887..8f4 moves this physical rank to the front, incrementing
        //only earlier ranks. Appearance/creation identity never changes.
        let old = self.current.physical_rank;
        if old != 0 {
            for entry in self.entries.iter_mut().flatten() {
                if entry.order != self.current.order && entry.physical_rank < old {
                    entry.physical_rank = entry.physical_rank.wrapping_add(1);
                }
            }
            self.current.physical_rank = 0;
        }
        //45caa0 group5/10 and45cce0 follow the rank update. This is a
        //retained common output, not a per-mine pending count or private clock.
        let region = &mut self.activity.focus[if wet { 10 } else { 5 }];
        let p = self.current.body.position;
        if region[0] == 0 {
            *region = [1, p.x as u32, p.y as u32, p.x as u32, p.y as u32];
        } else {
            region[1] = (region[1] as i32).min(p.x) as u32;
            region[2] = (region[2] as i32).min(p.y) as u32;
            region[3] = (region[3] as i32).max(p.x) as u32;
            region[4] = (region[4] as i32).max(p.y) as u32;
        }
        self.activity.pending_278 = 12;
    }
    pub(super) fn request_turn_busy_45bf10(&mut self) {
        *self.busy = true;
    }
    pub(super) fn sound(&mut self, _source: u32, words: [u32; 5]) -> Result<(), String> {
        self.journal
            .retain_queued_entity_effect(
                super::projectile_key(self.current_slot),
                self.current.order,
                [self.current.packet[0], self.current.packet[1]],
                words,
            )
            .string_err()
    }
    ///4526e9..73c dud smoke: the shared45c3d0 spark, not a private effect.
    pub(super) fn spark(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        packet: w2_sim::fire_hazards::FireParticle,
    ) -> Result<(), String> {
        self.effects.spark(
            fire_host::TerrainEffectInputs {
                services,
                resources: self.resources,
                configuration: self.configuration,
                controls: self.controls,
                turn: self.turn,
                projectiles: self.entries,
                graves: self.graves,
                changes: self.changes,
                terrain: self.terrain,
                journal: self.journal,
            },
            packet,
        )
    }
    pub(super) fn blast(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _source: u32,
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
            fire_host::TerrainEffectInputs {
                services,
                resources: self.resources,
                configuration: self.configuration,
                controls: self.controls,
                turn: self.turn,
                projectiles: self.entries,
                graves: self.graves,
                changes: self.changes,
                terrain: self.terrain,
                journal: self.journal,
            },
            blast,
            1,
        )?;
        settle_registered_blast(
            blast,
            services,
            self.resources,
            &self.terrain.collision,
            self.controls,
            self.turn,
            self.graves,
            self.journal,
            self.configuration,
            self.entries,
        )?;
        homing::receive_projectile_blast(
            self.entries,
            blast,
            Some(self.current.order),
            &mut self.journal.blast_tiers,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn visit(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    entries: &mut ProjectilePool,
    effects: fire_host::CommonEffects<'_>,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut terrain_changes::TerrainChanges,
    terrain: &mut homing::StagedTerrain,
    journal: &mut request_journal::MatchRequestJournal,
    deck: &mut MineDudDeck,
    busy: &mut bool,
    activity: &mut RegistryActivity,
    slot: usize,
    active: &mut MatchProjectile,
    removal_y: i32,
) -> Result<(), String> {
    let mut state = active
        .mine
        .ok_or("The mine event has no retained family state.")?;
    let current = *active;
    let mut world = MineWorld {
        configuration,
        resources,
        controls,
        turn,
        entries,
        effects,
        graves,
        changes,
        terrain,
        journal,
        busy,
        activity,
        current,
        current_slot: slot,
    };
    let mut ctx = NormalMineContext {
        services,
        body: &mut active.body,
        deck,
        world: &mut world,
        source: super::projectile_key(slot) as u32,
        friction_byte: configuration.friction_byte,
        deletion_boundary: removal_y,
        //Normal deployed mines are protected1. Independent world mine/options
        //admission remains63; enabling its deck rule here grants no world mine.
        duds_enabled: configuration.dud_mines,
    };
    placed_explosives::normal_mine_event(&mut ctx, &mut state)?;
    active.mine = Some(state);
    active.physical_rank = world.current.physical_rank;
    Ok(())
}
