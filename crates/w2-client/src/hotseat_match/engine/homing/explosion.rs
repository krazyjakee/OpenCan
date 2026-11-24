//! Projectile explosion settlement, fragmentation emission, and projectile blast receivers.

use super::super::fire_host::FireEvent;
use super::super::terrain_changes::LazyStagedTerrain;
use super::super::{
    CheckedHotseatSetup, MatchBlast, MatchProjectile, PreparedMatchResources, ProjectilePool,
    launch_into, projectile_key, request_journal, terrain_changes, world_objects,
};
use super::constructors::profile;
use super::{BlastReceiver, FireReceiver, JournalCell};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::MovementMatchServices;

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
pub(in crate::hotseat_match::engine) fn receive_projectile_blast(
    projectiles: &mut ProjectilePool,
    blast: MatchBlast,
    emitting: Option<u64>,
    tiers: &mut request_journal::BlastTiers,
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

#[allow(clippy::too_many_arguments)]
pub(super) fn explosion(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    active: MatchProjectile,
    slot: usize,
    terrain: &mut LazyStagedTerrain,
    blasts: &mut terrain_changes::TerrainChanges,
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
                projectile_key(slot),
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
        receiver(services, blast, terrain.collision(resources), projectiles)?;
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
                return Err(super::super::POOL_BOUND.to_owned());
            }
            let mask = w2_sim::terrain::MonoMask::new(
                resources.terrain.mask().layout(),
                terrain.collision(resources),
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
    Ok(())
}

/// Appended children join this same live visit in creation order. A physical
/// hole never causes an older child to be revisited or moves a new one ahead.
pub(super) fn append_new_visits(projectiles: &ProjectilePool, visits: &mut Vec<(u64, usize)>) {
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
