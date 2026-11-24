//! Named51 entity stages, consumed by the existing transactional match owner.
//! No independent tick loop, terrain owner or RNG stream exists here.

mod constructors;
mod explosion;

pub(super) use constructors::*;
pub(super) use explosion::receive_projectile_blast;

use super::fire_host::FireEvent;
use super::terrain_changes::LazyStagedTerrain;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use explosion::{append_new_visits, explosion};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::MovementMatchServices;

pub(super) type JournalCell<'a> =
    std::cell::RefCell<&'a mut super::request_journal::MatchRequestJournal>;

pub(super) type FireReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut LazyStagedTerrain,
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
        &mut LazyStagedTerrain,
        usize,
        &mut MatchProjectile,
    ) -> Result<(), String>
    + 'a;

pub(super) type StrikeReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut LazyStagedTerrain,
        usize,
        &mut MatchProjectile,
    ) -> Result<bool, String>
    + 'a;

pub(super) type MineReceiver<'a> = dyn FnMut(
        &mut MovementMatchServices<'_, MATCH_WORMS>,
        &mut ProjectilePool,
        &mut u64,
        &mut super::terrain_changes::TerrainChanges,
        &mut LazyStagedTerrain,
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
    let mut terrain = LazyStagedTerrain::from_changes(resources, blasts)?;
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
            terrain.refresh_from(resources, blasts)?;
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
                terrain.collision(resources),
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
                        let words = emission
                            .sprite_words(active.body.position, resource, lifetime_percent)
                            .ok_or(
                                "The projectile trail lifetime has no admitted nonnegative bounded packet.",
                            )?;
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
