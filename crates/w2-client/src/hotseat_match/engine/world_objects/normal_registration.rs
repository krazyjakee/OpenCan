//!43bf10/4580f0 use the existing physical registry and current staged masks.
//!There is no inventory grant here: contents remain on the registered crate
//!until the actor's automatic4151a0 transaction accepts them.
use super::super::*;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    world_objects::{CrateContents, CrateState, crate_body, position_crate, random_crate_position},
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldDropNotice {
    pub team: u32,
    pub selector: i32,
}

pub(super) struct Registration<'a> {
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub entries: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub terrain: &'a homing::StagedTerrain,
    pub live_crates: &'a mut i32,
    pub activity: &'a mut placed_host::RegistryActivity,
    pub journal: &'a mut request_journal::MatchRequestJournal,
    pub notices: &'a mut Vec<WorldDropNotice>,
}

impl Registration<'_> {
    pub fn construct(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Result<bool, String> {
        let slot = self.entries.free_slot().ok_or(super::super::POOL_BOUND)?;
        let next = self
            .sequence
            .checked_add(1)
            .ok_or("World appearance order is exhausted.")?;
        let geometry = super::initial::ConstructionGeometry {
            resources: self.resources,
            actors: services.actors(),
            entries: self.entries,
            holder: 4,
            collision: Some(&self.terrain.collision),
            exclude: None,
        };
        let mut body = crate_body(
            position,
            self.configuration.friction_byte,
            |position, mask| geometry.query(position, mask),
        )?
        .body;
        let mut state = CrateState::initialized(position, contents, forced);
        let effect = state.enter_mode(&mut body, state.mode);
        let order = *self.sequence;
        self.journal.register_projectile(
            slot,
            order,
            super::super::common_registry::RegistrationKind::PhysicalFront,
            None,
        )?;
        let rank = 0;
        let entry = MatchProjectile {
            body,
            weapon: usize::MAX,
            world: Some(WorldObjectState::Crate(state)),
            packet: [
                0,
                0,
                position.x as u32,
                position.y as u32,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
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
            physical_rank: rank,
            animal_loop: None,
            strike_carrier: None,
            strike_payload: false,
            strike_sprite: None,
        };
        //4582c4 falling cue precedes458af0 mode entry. Ordinal14 is the
        //global AirStrike cue here, with actual effect kind2, not a speech ID.
        self.journal.flush(services).string_err()?;
        if state.falling_sound(forced) {
            self.journal
                .retain_queued_entity_effect(
                    super::super::projectile_key(slot),
                    order,
                    [0, 0],
                    [0x14, 2, 65536, 65536, 0],
                )
                .string_err()?;
        }
        if let Some(effect) = effect {
            self.journal
                .retain_queued_entity_effect(
                    super::super::projectile_key(slot),
                    order,
                    [0, 0],
                    effect,
                )
                .string_err()?;
        }
        for entry in self.entries.iter_mut().flatten() {
            entry.physical_rank = entry.physical_rank.wrapping_add(1);
        }
        self.entries[slot] = Some(entry);
        *self.sequence = next;
        *self.live_crates = self.live_crates.wrapping_add(1);
        self.activity.focus[12] = [
            1,
            position.x as u32,
            position.y as u32,
            position.x as u32,
            position.y as u32,
        ];
        self.activity.pending_278 = 12;
        Ok(true)
    }
}

/// Only physical queries, registration and committed-output staging belong to
/// the enclosing owner. This interface does not admit a replacement crate
/// selector, random stream, inventory table or health model.
impl Registration<'_> {
    pub(super) fn assisted_position(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        team: u32,
    ) -> Result<Option<GroundPosition>, String> {
        let Some(slot) = super::normal_points::choose_actor(services, self.configuration, team)?
        else {
            return Ok(None);
        };
        let points = super::normal_points::query(
            services,
            self.configuration,
            self.resources,
            self.entries,
            &self.terrain.collision,
            slot,
        )?;
        let actors = *services.actors();
        let origin = actors[slot]
            .as_ref()
            .ok_or("The intelligence crate actor was removed.")?
            .words()
            .body
            .contact
            .landing
            .position;
        let geometry = super::initial::ConstructionGeometry {
            resources: self.resources,
            actors: &actors,
            entries: self.entries,
            holder: 4,
            collision: Some(&self.terrain.collision),
            exclude: None,
        };
        for &point in points.points() {
            let Some(requested) = super::normal_points::candidate_position(origin, point) else {
                continue;
            };
            let Some(candidate) = position_crate(
                requested,
                services.environment().waterline,
                false,
                |position, mask| geometry.query(position, mask),
            )
            .string_err()?
            else {
                continue;
            };
            if nearest(&actors, self.entries, candidate.ground, 0x6200)
                .is_none_or(|distance| distance >= 0x400000)
            {
                return Ok(Some(candidate.start));
            }
        }
        Ok(None)
    }
    pub(super) fn random_position(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        forced: bool,
    ) -> Result<Option<GroundPosition>, String> {
        //with_random stages the SAME services owner. The immutable actor copy
        //is only this query's input; no roster state is retained separately.
        let actors = *services.actors();
        let waterline = services.environment().waterline;
        let geometry = super::initial::ConstructionGeometry {
            resources: self.resources,
            actors: &actors,
            entries: self.entries,
            holder: 4,
            collision: Some(&self.terrain.collision),
            exclude: None,
        };
        services.with_random(|random| {
            random_crate_position(
                self.resources.terrain.opaque_scalar() != 0,
                forced,
                || random.next_u32(w2_sim::random::GameRandomStream::State1138),
                |position, forced| {
                    position_crate(position, waterline, forced, |position, mask| {
                        geometry.query(position, mask)
                    })
                    .string_err()
                },
                |position, mask| Ok(nearest(&actors, self.entries, position, mask)),
            )
        })
    }
    pub(super) fn construct_crate(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Result<bool, String> {
        self.construct(services, position, contents, forced)
    }
    pub(super) fn announce_weapon_crate(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        team: u32,
        selector: i32,
    ) -> Result<(), String> {
        self.journal.flush(services).string_err()?;
        //43bf10 announces the selected nonzero weapon BEFORE allocating its
        //crate:45bec0(param1,0xb), then45c000 queued8/unity/unity/final0.
        //This is a real team bank, with no fabricated actor or extra draw.
        self.journal
            .retain_common_cue(
                crate::hotseat_match::common_audio::CommonCue {
                    source: crate::hotseat_match::common_audio::CommonCueSource::Team(team),
                    banked: true,
                    delivery: crate::hotseat_match::common_audio::CommonCueDelivery::Queued,
                    words: [0xb, 8, 0x10000, 0x10000, 0],
                },
                &self.configuration.roster.counts[..self.configuration.teams.len()],
            )
            .string_err()?;
        if self.notices.len() < super::super::request_journal::MAX_PRESENTATION_RECEIPTS {
            self.notices.push(WorldDropNotice { team, selector });
        }
        Ok(())
    }
    pub(super) fn finish_drop(&mut self) -> Result<(), String> {
        self.activity.pending_278 = 12;
        Ok(())
    }
}

///45d000 includes every matching registered body regardless of active/health.
///Wrapped signed distance is deliberately not replaced with Euclidean math.
fn nearest(
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; MATCH_WORMS],
    entries: &ProjectilePool,
    position: GroundPosition,
    mask: u32,
) -> Option<i32> {
    let distance = |point: GroundPosition| {
        position
            .x
            .wrapping_sub(point.x)
            .wrapping_abs()
            .wrapping_add(position.y.wrapping_sub(point.y).wrapping_abs())
    };
    let actors = actors.iter().flatten().filter_map(|actor| {
        let landing = actor.words().body.contact.landing;
        (mask & 1_u32.wrapping_shl(landing.entry.word_78) != 0).then(|| distance(landing.position))
    });
    let entries = entries
        .iter()
        .flatten()
        .filter(|entry| !entry.body.removed)
        .filter_map(|entry| {
            let (category, point) = if let Some(world) = entry.world {
                (u32::from(world.category()), entry.body.position)
            } else if entry.mine.is_some() {
                (13, entry.body.position)
            } else if let Some(flame) = entry.flame {
                (w2_sim::fire_hazards::FLAME_CATEGORY, flame.position)
            } else if let Some(spark) = entry.fire_spark {
                (w2_sim::fire_hazards::FIRE_SPARK_CATEGORY, spark.position)
            } else {
                (20, entry.body.position)
            };
            (mask & 1_u32.wrapping_shl(category) != 0).then(|| distance(point))
        });
    actors.chain(entries).min()
}

///43aa40's settled4ec branch precedes owner selection. A successful attempt
///(even failed allocation) occupies the controller visit and clears4ec. The
///owner-start event reinstalls it; no failed chance is retried on later frames.
#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn controller_drop(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    entries: &mut ProjectilePool,
    sequence: &mut u64,
    terrain: &homing::StagedTerrain,
    state: &mut WorldMatchState,
    activity: &mut placed_host::RegistryActivity,
    journal: &mut request_journal::MatchRequestJournal,
    notices: &mut Vec<WorldDropNotice>,
    next_team: u8,
    sudden_death: bool,
) -> Result<bool, String> {
    if !state.registry.drop_due {
        return Ok(false);
    }
    //43aa40 selects the next positive4159d0 team before43bf10. The same
    //controller scan also owns the following turn choice; do not guess it here.
    if next_team == 0 || usize::from(next_team) > configuration.teams.len() {
        return Err("The crate drop has no registered next team.".to_owned());
    }
    let next_team = u32::from(next_team);
    let catalog = state.catalog;
    let initial = state.initial_stock;
    let settings = state.options.drop;
    let live = state.registry.live_crates;
    let priority_1144 = state.registry.priority_1144;
    let mut drop = state.registry.drops;
    let mut registration = Registration {
        resources,
        configuration,
        entries,
        sequence,
        terrain,
        live_crates: &mut state.registry.live_crates,
        activity,
        journal,
        notices,
    };
    let mut context = normal_drop::NormalCrateContext {
        services,
        configuration,
        initial_stock: &initial,
        catalog: &catalog,
        terrain_scalar: resources.terrain.opaque_scalar(),
        //Only typed word3's3f5 sets shared1144; never infer it from crate
        //contents, stock or a sentinel.
        priority: normal_drop::CratePriority {
            phase: priority_1144,
        },
        world: &mut registration,
    };
    let result = normal_drop::normal_turn_drop(
        &mut context,
        &mut drop,
        live,
        settings,
        next_team,
        0,
        sudden_death,
    )?;
    state.registry.drops = drop;
    let attempted = matches!(
        result,
        w2_sim::world_objects::CrateDropOutcome::Attempted { .. }
    );
    if attempted {
        state.registry.drop_due = false;
    }
    Ok(attempted)
}

///43ad71..43ad81 calls the forced scheduler while484 still names an active
///owner, BEFORE pending-damage/settlement. Zero remaining is draw-free. The
///only producer is typed word2's3f5 through439c80 (`engine::cheats`).
#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn controller_forced(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    entries: &mut ProjectilePool,
    sequence: &mut u64,
    terrain: &homing::StagedTerrain,
    state: &mut WorldMatchState,
    activity: &mut placed_host::RegistryActivity,
    journal: &mut request_journal::MatchRequestJournal,
    notices: &mut Vec<WorldDropNotice>,
) -> Result<(), String> {
    let mut forced = state.registry.forced;
    let priority_1144 = state.registry.priority_1144;
    let mut registration = Registration {
        resources,
        configuration,
        entries,
        sequence,
        terrain,
        live_crates: &mut state.registry.live_crates,
        activity,
        journal,
        notices,
    };
    let mut context = normal_drop::NormalCrateContext {
        services,
        configuration,
        initial_stock: &state.initial_stock,
        catalog: &state.catalog,
        terrain_scalar: resources.terrain.opaque_scalar(),
        priority: normal_drop::CratePriority {
            phase: priority_1144,
        },
        world: &mut registration,
    };
    normal_drop::normal_forced_drop(&mut context, &mut forced)?;
    state.registry.forced = forced;
    Ok(())
}
