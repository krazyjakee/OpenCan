//! Named51 entity stages, consumed by the existing transactional match owner.
//! No independent tick loop, terrain owner or RNG stream exists here.
use super::fire_host::FireEvent;
use super::*;
use crate::StringErr;
use crate::hotseat_match::MatchWeapon;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::MovementMatchServices;
pub(super) type JournalCell<'a> =
    std::cell::RefCell<&'a mut super::request_journal::MatchRequestJournal>;
pub(super) type FireReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut StagedTerrain,
        FireEvent<'_>,
    ) -> Result<bool, String>
    + 'a;

pub(super) type BlastReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        MatchBlast,
        &[u8],
        &ProjectilePool,
    ) -> Result<(), String>
    + 'a;

/// A contextual Fire edge reaches existing bodies before the later3ea visit.
/// Children constructed during that visit never receive an earlier40b event.
pub(super) fn remote_fire(
    slot: usize,
    controls: &MatchControls,
    turn: &TurnState,
    configuration: &CheckedHotseatSetup,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
) -> Result<bool, MovementSessionError> {
    use w2_sim::cluster_weapons::{RemoteEffect, RemoteSelector, accept_remote_event};
    if turn.active.map(physical_slot) != Some(slot)
        || !matches!(
            turn.phase,
            w2_sim::hotseat_match::TurnPhase::Active
                | w2_sim::hotseat_match::TurnPhase::Retreat
                | w2_sim::hotseat_match::TurnPhase::Resolving
        )
        || controls
            .selected_profile(slot)
            .and_then(|index| configuration.weapons.get(index))
            .is_none_or(|weapon| weapon.id.value() != 33)
    {
        return Ok(false);
    }
    let actor = services.actor(slot)?;
    if actor.health().is_none_or(|health| health.current <= 0) {
        return Ok(false);
    }
    let owner = actor.words().body.contact.landing.entry.word_134;
    let mut visits: Vec<_> = projectiles
        .iter()
        .enumerate()
        .filter_map(|(slot, projectile)| {
            projectile
                .filter(|projectile| {
                    !projectile.body.removed
                        && projectile.packet[0] == owner
                        && projectile.remote != RemoteSelector::None
                })
                .map(|projectile| (projectile.order, slot))
        })
        .collect();
    if visits.is_empty() {
        return Ok(false);
    }
    visits.sort_unstable();
    for (_, slot) in visits {
        let projectile = projectiles[slot]
            .as_mut()
            .expect("retained remote receiver");
        let effect = services.with_random(|random| {
            Ok::<_, MovementSessionError>(accept_remote_event(
                &mut projectile.remote,
                projectile.packet[0],
                owner,
                projectile.body.wet_word != 0,
                random,
            ))
        })?;
        match effect {
            RemoteEffect::Ignored => {}
            RemoteEffect::RequestDetonation => projectile.body.detonation_requested = true,
            RemoteEffect::ReplaceFuse { milliseconds } => {
                projectile.body.primary_fuse_ms = milliseconds
            }
        }
    }
    Ok(true)
}

struct FragmentAdapter<'a, 'world, F> {
    services: &'a mut MovementMatchServices<'world, MATCH_WORMS>,
    construct: F,
}

impl<'world, F> w2_sim::cluster_weapons::FragmentHost for FragmentAdapter<'_, 'world, F>
where
    F: FnMut(
        &mut MovementMatchServices<'world, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<w2_sim::cluster_weapons::ChildConstruction, String>,
{
    type Error = String;
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut w2_sim::random::GameRandomStreams) -> Result<R, String>,
    ) -> Result<R, String> {
        self.services.with_random(consume)
    }
    fn construct_child(
        &mut self,
        packet: [u32; 11],
    ) -> Result<w2_sim::cluster_weapons::ChildConstruction, String> {
        (self.construct)(self.services, packet)
    }
}

/// Same synchronous3fd receiver, independent of collision category masks.
/// Original414680 adds scaled impulses and leaves force/sleep words untouched.
pub(super) fn receive_projectile_blast(
    projectiles: &mut ProjectilePool,
    blast: MatchBlast,
    emitting: Option<u64>,
    tiers: &mut super::request_journal::BlastTiers,
) -> Result<(), String> {
    for projectile in projectiles.iter_mut().flatten() {
        if Some(projectile.order) == emitting
            || projectile.dragon_ball.is_some()
            || projectile.fire_spark.is_some()
            || projectile.common_debris.is_some()
            || projectile.strike_carrier.is_some()
        {
            continue;
        }
        if let Some(flame) = &mut projectile.flame {
            flame
                .receive_blast(blast.power, blast.position)
                .map_err(|error| format!("Flame blast arithmetic is unavailable: {error:?}"))?;
            continue;
        }
        if projectile.body.removed {
            continue;
        }
        let hit = w2_sim::hotseat_match::blast_hit(
            projectile.body.position,
            blast.position,
            blast.power,
            blast.impulse_percent,
        )
        .map_err(|error| format!("Projectile blast is unavailable: {error:?}"))?;
        projectile.blast_damage = projectile.blast_damage.wrapping_add(hit.damage_word);
        //Base413e50 sends3fe beside its118 add; oil40b191 does not enter it.
        if !matches!(
            projectile.world,
            Some(world_objects::WorldObjectState::OilDrum(_))
        ) {
            tiers.record(&blast, hit.damage_word)?;
        }
        //414680 retains118 damage on a held body but rejects its virtual114
        //impulse. Default94=0x10000 preserves ordinary projectile arithmetic.
        projectile.body.add_impulse(hit.impulse, 0);
        if let Some(world_objects::WorldObjectState::Crate(state)) = &mut projectile.world
            && projectile.blast_damage != 0
        {
            let _ = state.enter_mode(&mut projectile.body, 0x67);
        }
        if let Some(world_objects::WorldObjectState::OilDrum(state)) = &mut projectile.world
            && state.after_blast(projectile.blast_damage)
        {
            state.mode = 1;
        }
    }
    Ok(())
}

pub(super) fn profile(
    configuration: &CheckedHotseatSetup,
    weapon: usize,
    secondary: bool,
) -> Result<MatchWeapon, String> {
    let mut result = *configuration
        .weapons
        .get(weapon)
        .ok_or("The selected weapon is unavailable.")?;
    if let Some(strike) = result.strike {
        let payload = strike.payload.projectile();
        result.ballistic = payload.ballistic;
        result.body_mode = payload.body_mode;
        result.blast_power = payload.blast_power;
        result.blast_variation_percent = payload.blast_variation_percent;
        result.impulse_percent = payload.impulse_percent;
        result.blast_y_offset_percent = payload.blast_y_offset_percent;
        result.homing = payload.homing;
        result.remote = payload.remote;
        result.fire = strike.payload.fire();
        result.children = None;
        result.animal = None;
        return Ok(result);
    }
    if secondary {
        let child = result
            .children
            .ok_or("The selected weapon has no child projectile profile.")?;
        result.ballistic = child.ballistic;
        result.body_mode = child.body_mode;
        result.blast_power = child.blast_power;
        result.blast_variation_percent = child.blast_variation_percent;
        result.impulse_percent = child.impulse_percent;
        result.blast_y_offset_percent = child.blast_y_offset_percent;
        result.children = None;
        result.animal = None;
        //A secondary owns its own descriptor. In particular Ming fragments
        //must not retain the primary's class2/fuse-policy projection.
        result.placed = None;
        result.homing = child.homing;
        result.remote = child.remote;
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_constructors(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    blasts: &mut super::terrain_changes::TerrainChanges,
    receiver: &mut BlastReceiver<'_>,
    fire_receiver: &mut FireReceiver<'_>,
    journal: &JournalCell<'_>,
) -> Result<(), String> {
    if !projectiles
        .iter()
        .flatten()
        .any(|body| body.constructor_pending)
    {
        return Ok(());
    }
    let mut terrain = staged_terrain(resources, blasts)?;
    let mut pending: Vec<_> = projectiles
        .iter()
        .enumerate()
        .filter_map(|(slot, body)| {
            body.filter(|body| body.constructor_pending)
                .map(|body| (body.order, slot))
        })
        .collect();
    pending.sort_unstable();
    for (_, slot) in pending {
        if let Some(active) = projectiles[slot] {
            explosion(
                configuration,
                resources,
                services,
                projectiles,
                sequence,
                active,
                slot,
                &mut terrain,
                blasts,
                &mut Vec::new(),
                receiver,
                fire_receiver,
                journal,
            )?;
            journal.borrow_mut().remove_projectile(slot, active.order)?;
            projectiles[slot] = None;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct StagedTerrain {
    pub(super) collision: Vec<u8>,
    pub(super) cluster: Option<super::super::resources::ClusterTerrain>,
}

impl StagedTerrain {
    pub(super) fn apply(
        &mut self,
        resources: &PreparedMatchResources,
        position: GroundPosition,
        power: i32,
    ) -> Result<(), String> {
        let mut collision = w2_sim::terrain::MonoMaskMut::new(
            resources.terrain.mask().layout(),
            &mut self.collision,
        )
        .map_err(|error| format!("Blast collision staging failed: {error:?}"))?;
        if let Some(cluster) = &mut self.cluster {
            let material = w2_sim::terrain::MonoMaskMut::new(
                cluster.material.layout,
                &mut cluster.material.rows,
            )
            .map_err(|error| format!("Blast material staging failed: {error:?}"))?;
            let mut surface = w2_sim::cluster_weapons::ClusterCraterSurface::new(
                collision,
                material,
                &mut cluster.indexed,
                cluster.indexed_stride,
                cluster.soil.as_ref(),
                cluster.grass,
            )
            .map_err(|error| format!("Blast terrain planes are unavailable: {error:?}"))?;
            surface.apply(position, power);
            Ok(())
        } else {
            clear_ordinary_crater(&mut collision, position, power)
                .map(|_| ())
                .map_err(|error| format!("Blast terrain staging failed: {error:?}"))
        }
    }
}

pub(super) fn staged_terrain(
    resources: &PreparedMatchResources,
    changes: &super::terrain_changes::TerrainChanges,
) -> Result<StagedTerrain, String> {
    changes.stage(resources)
}

pub(super) type DragonTaskReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        u32,
        usize,
        &mut w2_sim::melee::DragonBallTask,
    ) -> Result<bool, String>
    + 'a;

pub(super) type AnimalReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut StagedTerrain,
        usize,
        &mut MatchProjectile,
    ) -> Result<(), String>
    + 'a;

pub(super) type StrikeReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut StagedTerrain,
        usize,
        &mut MatchProjectile,
    ) -> Result<bool, String>
    + 'a;

pub(super) type MineReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut StagedTerrain,
        usize,
        &mut MatchProjectile,
    ) -> Result<(), String>
    + 'a;

#[allow(clippy::too_many_arguments)]
pub(super) fn advance_events(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    counter: i32,
    removal_y: i32,
    blasts: &mut super::terrain_changes::TerrainChanges,
    receiver: &mut BlastReceiver<'_>,
    task_receiver: &mut DragonTaskReceiver<'_>,
    fire_receiver: &mut FireReceiver<'_>,
    animal_receiver: &mut AnimalReceiver<'_>,
    strike_receiver: &mut StrikeReceiver<'_>,
    mine_receiver: &mut MineReceiver<'_>,
    focus_receiver: &mut dyn FnMut(GroundPosition, bool),
    homing_announced: &mut [u32; 6],
    journal: &JournalCell<'_>,
) -> Result<(), String> {
    if projectiles.iter().all(Option::is_none) {
        return Ok(());
    }
    let mut terrain = staged_terrain(resources, blasts)?;
    //412000 reloads the live child count. Physical holes never move an older
    //child behind a new allocation; appended Mortar children receive this visit.
    let mut visits: Vec<_> = projectiles
        .iter()
        .enumerate()
        .filter_map(|(slot, body)| body.as_ref().map(|body| (body.order, slot)))
        .collect();
    visits.sort_unstable();
    let mut cursor = 0;
    while cursor < visits.len() {
        let (_, slot) = visits[cursor];
        cursor += 1;
        let Some(mut active) = projectiles[slot] else {
            continue;
        };
        if active.fire_spark.is_some() || active.common_debris.is_some() {
            continue;
        } //Class17 advances only on fixed3ed, not3ea.
        if active.mine.is_some() || active.world.is_some() {
            mine_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                &mut terrain,
                slot,
                &mut active,
            )?;
            if active.body.removed {
                journal.borrow_mut().remove_projectile(slot, active.order)?;
            }
            projectiles[slot] = (!active.body.removed).then_some(active);
            append_new_visits(projectiles, &mut visits);
            continue;
        }
        if active.strike_carrier.is_some() {
            let keep = strike_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                &mut terrain,
                slot,
                &mut active,
            )?;
            if !keep {
                journal.borrow_mut().remove_projectile(slot, active.order)?;
            }
            projectiles[slot] = keep.then_some(active);
            append_new_visits(projectiles, &mut visits);
            continue;
        }
        if let Some(mut flame) = active.flame {
            let keep = fire_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                &mut terrain,
                FireEvent::Visit {
                    slot,
                    weapon: active.weapon,
                    packet: active.packet,
                    flame: &mut flame,
                },
            )?;
            active.flame = Some(flame);
            if !keep {
                journal.borrow_mut().remove_projectile(slot, active.order)?;
            }
            projectiles[slot] = keep.then_some(active);
            append_new_visits(projectiles, &mut visits);
            continue;
        }
        if let Some(mut task) = active.dragon_ball {
            let team = active.packet[0];
            let worm = active.packet[1];
            if !team.checked_sub(1).is_some_and(|team| {
                configuration
                    .roster
                    .counts
                    .get(team as usize)
                    .is_some_and(|count| *count != 0)
            }) || !(1..=8).contains(&worm)
            {
                return Err("The ordered attack task has an invalid source identity.".to_owned());
            }
            let owner = ((team - 1) * 8 + worm - 1) as usize;
            let keep = task_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                super::projectile_key(slot) as u32,
                owner,
                &mut task,
            )?;
            active.dragon_ball = Some(task);
            if !keep {
                journal.borrow_mut().remove_projectile(slot, active.order)?;
            }
            projectiles[slot] = keep.then_some(active);
            terrain = staged_terrain(resources, blasts)?;
            continue;
        }
        let environment = services.environment();
        if active.animal.is_some() {
            //437cc0 snapshots5c before its mode4 prelude/motion.436db0 and
            //its children use that event coordinate even when flight moved.
            let event_position = active.body.position;
            //The owned mode4 event replaces ordinary mode3 prelude/fuse work.
            animal_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                &mut terrain,
                slot,
                &mut active,
            )?;
            if active.body.removed {
                journal.borrow_mut().remove_projectile(slot, active.order)?;
                projectiles[slot] = None;
                continue;
            }
            if active.body.detonation_requested {
                active.body.removed = true;
                //Only this removed copy supplies the explosion arguments;
                //the completed motion, particle/RNG and service visits remain.
                active.body.position = event_position;
                explosion(
                    configuration,
                    resources,
                    services,
                    projectiles,
                    sequence,
                    active,
                    slot,
                    &mut terrain,
                    blasts,
                    &mut visits,
                    receiver,
                    fire_receiver,
                    journal,
                )?;
                journal.borrow_mut().remove_projectile(slot, active.order)?;
                projectiles[slot] = None;
            } else {
                projectiles[slot] = Some(active);
            }
            continue;
        }
        //437bb0 precedes animation and fuse work even for a wet/detonating body.
        //Task7's receiver allocates without RNG; refused allocations retain draws.
        let mut motion_sprites = Vec::new();
        services.with_random(|random| {
            active.trail.motion.advance_with(
                active.body.profile.collision_mask,
                active.body.position,
                random,
                |packet| {
                    motion_sprites.push(packet);
                    Ok::<_, String>(())
                },
            )
        })?;
        for words in motion_sprites {
            fire_receiver(
                services,
                projectiles,
                sequence,
                blasts,
                &mut terrain,
                FireEvent::Sprite {
                    packet: w2_sim::common_effects::CommonExplosion { words },
                },
            )?;
        }
        //437cc0 advances retained3b8/160 before any jitter or fuse draw.
        //Presentation reads this state and never advances it.
        if let Some(mut state) = active.strike_sprite {
            let weapon = configuration.weapons[active.weapon];
            let visual = if let Some(strike) = weapon.strike {
                strike.payload.visual()
            } else {
                super::special_weapons::projectile_visual(weapon.id.value(), &active)
                    .ok_or("The projectile sprite has no checked family profile.")?
            };
            state.advance(visual.sprite_kind);
            active.strike_sprite = Some(state);
        }
        let policy = (active.packet[8] == 0)
            .then_some(configuration.weapons[active.weapon].placed)
            .flatten()
            .and_then(|settings| match settings.body {
                super::placed_explosives::PlacedBodyProfile::Shared(profile) => {
                    Some(profile.fuse_policy)
                }
                _ => None,
            });
        let primary_fuse_before = active.body.primary_fuse_ms;
        let event = services.with_random(|random| {
            Ok::<_, String>(active.body.advance_event_with_fuse_policy(
                forces(
                    configuration,
                    environment.force_x,
                    counter,
                    slot,
                    [environment.waterline, removal_y],
                ),
                random,
                policy,
            ))
        })?;
        //The 436210 primary loop ends with its primary fuse; animals' own
        //movement loops stay with their animal host.
        if primary_fuse_before != 0
            && active.body.primary_fuse_ms == 0
            && matches!(
                active.animal_loop,
                Some(0x1001d | 0x1001e | 0x10021 | 0x10022)
            )
        {
            active.animal_loop = None;
        }
        //437cc0 calls437a80 with its sampled case and twice the projectile's
        //1ac, the copied primary descriptor88 blast power.
        if let Some(selector) = event.late_fuse_notice {
            let radius = profile(configuration, active.weapon, false)?
                .blast_power
                .wrapping_mul(2);
            let mut journal = journal.borrow_mut();
            if let Some(cue) = super::common_audio::late_fuse_warning(
                selector,
                active.body.position,
                radius,
                &journal.common_registry,
                services.actors(),
            )? {
                journal
                    .retain_common_cue(
                        cue,
                        &configuration.roster.counts[..configuration.teams.len()],
                    )
                    .string_err()?;
            }
        }
        //437f33..54: the first secondary-fuse visit queues descriptor cc at
        //priority4. Only Holy Grenade's primary (42cde0) stores a nonzero cue.
        if event.secondary_fuse_started
            && active.packet[8] == 0
            && configuration.weapons[active.weapon].id.value() == 34
        {
            let mut journal = journal.borrow_mut();
            journal.flush(services).string_err()?;
            journal
                .retain_queued_entity_effect(
                    super::projectile_key(slot),
                    active.order,
                    [active.packet[0], active.packet[1]],
                    [0x47, 4, 0x10000, 0x10000, 0],
                )
                .string_err()?;
        }
        if !event.removed_below_boundary
            && let Some(homing) = &mut active.homing
        {
            let mask = w2_sim::terrain::MonoMask::new(
                resources.terrain.mask().layout(),
                &terrain.collision,
            )
            .unwrap();
            let step = homing
                .advance(
                    active.body.position,
                    active.body.velocity,
                    active.body.wet_word != 0,
                    active.body.profile.impact_detonation_mask,
                    |x, y| mask.get(x, y) != 0,
                )
                .map_err(|error| format!("Target steering arithmetic is unavailable: {error:?}"))?;
            //46b9c8+100 ->40a990 writes only d8/dc; no implicit wake/force flag.
            if step.wrote_velocity {
                active.body.velocity = step.velocity;
            }
            //437730: an expired36c delay sends428 with the owner team. Its
            //409210 receiver queues WeaponHoming3b (priority8, unity words)
            //once per team activation through the9c latch.
            let team = active.packet[0];
            if step.delay_expired
                && (1..=configuration.teams.len() as u32).contains(&team)
                && homing_announced[team as usize - 1] == 0
            {
                let mut journal = journal.borrow_mut();
                journal.flush(services).string_err()?;
                journal
                    .retain_common_cue(
                        super::super::common_audio::CommonCue {
                            source: super::super::common_audio::CommonCueSource::Team(team),
                            banked: false,
                            delivery: super::super::common_audio::CommonCueDelivery::Queued,
                            words: [0x3b, 8, 0x10000, 0x10000, 0],
                        },
                        &configuration.roster.counts[..configuration.teams.len()],
                    )
                    .string_err()?;
                homing_announced[team as usize - 1] = 1;
            }
        }
        if event.exploded {
            explosion(
                configuration,
                resources,
                services,
                projectiles,
                sequence,
                active,
                slot,
                &mut terrain,
                blasts,
                &mut visits,
                receiver,
                fire_receiver,
                journal,
            )?;
        } else if !active.body.removed {
            let physical = configuration.weapons[active.weapon].id.value();
            let trail_visual =
                w2_sim::cluster_weapons::ClusterFamily::from_physical_id(physical as u8)
                    //42cde0 copies the primary common trail words to these secondary
                    //descriptors; only their existing rate profile is overridden.
                    .map(|family| (family.trail_profile(active.packet[8] != 0), 0x275, 100))
                    .or_else(|| {
                        configuration.weapons[active.weapon]
                            .animal
                            .and_then(|settings| settings.offspring)
                            .filter(|_| active.packet[8] != 0)
                            .map(|child| {
                                (
                                    w2_sim::cluster_weapons::ClusterTrailProfile {
                                        dry_rate: child.dry_trail_rate,
                                        wet_rate: child.wet_trail_rate,
                                    },
                                    0x275,
                                    100,
                                )
                            })
                    })
                    .or_else(|| {
                        active.strike_payload.then(|| {
                            let visual = configuration.weapons[active.weapon]
                                .strike
                                .expect("checked strike payload")
                                .payload
                                .visual();
                            (
                                visual.trail,
                                visual.extra_sprite,
                                visual.trail_lifetime_percent,
                            )
                        })
                    })
                    .or_else(|| {
                        super::special_weapons::projectile_visual(physical, &active)
                            .filter(|visual| visual.extra_sprite != 0)
                            .map(|visual| {
                                (
                                    visual.trail,
                                    visual.extra_sprite,
                                    visual.trail_lifetime_percent,
                                )
                            })
                    })
                    .or_else(|| {
                        w2_sim::cluster_weapons::common_trail(physical, active.packet[8] != 0)
                    });
            if let Some((profile, resource, lifetime_percent)) = trail_visual {
                let dry = active.body.wet_word == 0
                    && active.body.guard_ec == 0
                    && (active.body.position.y >> 16) < environment.waterline;
                //Receivers allocate from the same owners without drawing.
                //Keep the exact existing rate/fraction and collected113c words.
                let mut emissions = Vec::new();
                services.with_random(|random| {
                    active.trail.advance_with(profile, dry, random, |emission| {
                        emissions.push(emission);
                        Ok::<_, String>(())
                    })
                })?;
                for emission in emissions {
                    let event = if let Some(packet) = emission.bubble_words(active.body.position) {
                        FireEvent::SceneBubble { packet }
                    } else {
                        let words = emission.sprite_words(active.body.position, resource,
                            lifetime_percent)
                            .ok_or("The projectile trail lifetime has no admitted nonnegative bounded packet.")?;
                        FireEvent::Sprite {
                            packet: w2_sim::common_effects::CommonExplosion { words },
                        }
                    };
                    fire_receiver(services, projectiles, sequence, blasts, &mut terrain, event)?;
                }
            }
            if active.body.wet_word != 0 {
                //437cc0's surviving first-submerge suffix disables344. A
                // later dry predicate must never re-enable the old receiver.
                active.remote = w2_sim::cluster_weapons::RemoteSelector::None;
            }
        }
        if !active.body.removed {
            //437d18 snapshots5c after the common3ea base, before the timer/
            //steering/trail suffix. That suffix changes velocity, never this
            //ordinary body's position;4383e0..438472 collects only survivors.
            focus_receiver(active.body.position, active.body.wet_word != 0);
        }
        if active.body.removed {
            journal.borrow_mut().remove_projectile(slot, active.order)?;
        }
        projectiles[slot] = if active.body.removed {
            None
        } else {
            Some(active)
        };
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn explosion(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    active: MatchProjectile,
    slot: usize,
    terrain: &mut StagedTerrain,
    blasts: &mut super::terrain_changes::TerrainChanges,
    visits: &mut Vec<(u64, usize)>,
    receiver: &mut BlastReceiver<'_>,
    fire_receiver: &mut FireReceiver<'_>,
    journal: &JournalCell<'_>,
) -> Result<(), String> {
    //436db0's entry queues VaseSmash20 (priority5, unity words) on the
    //projectile when its sprite304 is0x1ef. That descriptor94 sprite belongs
    //only to the Ming Vase primary (42cde0); its fragments carry their own.
    if active.packet[8] == 0
        && configuration
            .weapons
            .get(active.weapon)
            .is_some_and(|weapon| weapon.id.value() == 38)
    {
        let mut journal = journal.borrow_mut();
        journal.flush(services).string_err()?;
        journal
            .retain_queued_entity_effect(
                super::projectile_key(slot),
                active.order,
                [active.packet[0], active.packet[1]],
                [0x20, 5, 0x10000, 0x10000, 0],
            )
            .string_err()?;
    }
    let weapon = profile(configuration, active.weapon, active.packet[8] != 0)?;
    let power = services.with_random(|random| {
        Ok::<_, String>(
            random.percentage_variation(weapon.blast_power, weapon.blast_variation_percent),
        )
    })?;
    if !(0..=255).contains(&power) {
        return Err("This blast requires an unavailable terrain composition profile.".to_owned());
    }
    if power != 0 {
        let mut position = active.body.position;
        position.y = position.y.wrapping_add(
            (weapon
                .blast_y_offset_percent
                .wrapping_mul(weapon.blast_power)
                / 200)
                .wrapping_shl(16),
        );
        //436db0 always passes final1 to45cfa0.
        let blast = MatchBlast {
            position,
            power,
            impulse_percent: weapon.impulse_percent,
            percentage_notice: true,
        };
        //45b1b0 queues its sampled cue, applies417040, then constructs debris
        //and rings in this SAME transaction before the synchronous3fd damage.
        fire_receiver(
            services,
            projectiles,
            sequence,
            blasts,
            terrain,
            FireEvent::TerrainBurst {
                blast,
                effect_word: 1,
            },
        )?;
        receiver(services, blast, &terrain.collision, projectiles)?;
        receive_projectile_blast(
            projectiles,
            blast,
            Some(active.order),
            &mut journal.borrow_mut().blast_tiers,
        )?;
    }
    if let Some(profile) = weapon.fire {
        //436db0 sends its complete shared3fd before436e70 constructs the one
        //initial flame and queues27. Even generation0 retains this producer.
        fire_receiver(
            services,
            projectiles,
            sequence,
            blasts,
            terrain,
            FireEvent::Emit {
                weapon: active.weapon,
                packet: active.packet,
                profile,
                position: active.body.position,
            },
        )?;
        append_new_visits(projectiles, visits);
    }
    if let Some(child) = weapon.children {
        let free = projectiles.available();
        if weapon.id.value() == 3 && free < usize::from(child.launch.count) {
            return Err(
                "The Mortar child registry is full; the match tick was not committed.".to_owned(),
            );
        }
        let construct = |services: &mut MovementMatchServices<'_, MATCH_WORMS>, packet| {
            use w2_sim::cluster_weapons::ChildConstruction;
            //436bb0 has already drawn this packet. The original task allocator
            //never refuses, so its null branch is unreachable; only the
            //original-defined arena bound can fail, as an explicit fault.
            if projectiles.available() == 0 {
                return Err(super::POOL_BOUND.to_owned());
            }
            let mask = w2_sim::terrain::MonoMask::new(
                resources.terrain.mask().layout(),
                &terrain.collision,
            )
            .unwrap();
            let slot = launch_into(
                configuration,
                resources,
                services.actors(),
                projectiles,
                sequence,
                Some(mask),
                active.weapon,
                packet,
                &mut journal.borrow_mut(),
            )?;
            let constructed = projectiles[slot].expect("constructed child");
            if constructed.constructor_pending {
                //435b40 calls436db0 synchronously on failed placement, before
                //436bb0 draws the next child's launch speed/angle.
                explosion(
                    configuration,
                    resources,
                    services,
                    projectiles,
                    sequence,
                    constructed,
                    slot,
                    terrain,
                    blasts,
                    visits,
                    receiver,
                    fire_receiver,
                    journal,
                )?;
                journal
                    .borrow_mut()
                    .remove_projectile(slot, constructed.order)?;
                projectiles[slot] = None;
                Ok(ChildConstruction::ExplodedAtConstruction)
            } else {
                visits.push((constructed.order, slot));
                Ok(ChildConstruction::Placed)
            }
        };
        let fragmentation = w2_sim::cluster_weapons::Fragmentation {
            children: child.launch,
        };
        if weapon.id.value() == 38 {
            super::special_weapons::emit_ming_fragments(
                services,
                fragmentation,
                active.packet,
                active.body.position,
                active.body.impact_velocity,
                construct,
            )?;
        } else {
            let mut host = FragmentAdapter {
                services,
                construct,
            };
            fragmentation.emit(
                active.packet,
                active.body.position,
                active.body.impact_velocity,
                &mut host,
            )?;
        }
    }
    Ok(())
}

/// Appended children join this same live visit in creation order. A physical
/// hole never causes an older child to be revisited or moves a new one ahead.
fn append_new_visits(projectiles: &ProjectilePool, visits: &mut Vec<(u64, usize)>) {
    let mut appended: Vec<_> = projectiles
        .iter()
        .enumerate()
        .filter_map(|(slot, entry)| {
            entry
                .filter(|entry| !visits.iter().any(|(order, _)| *order == entry.order))
                .map(|entry| (entry.order, slot))
        })
        .collect();
    appended.sort_unstable();
    visits.extend(appended);
}
