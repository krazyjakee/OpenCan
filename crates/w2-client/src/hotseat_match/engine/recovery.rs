//! Recovered41b235 blast receiver in the existing match event transaction.

use super::{MatchBlast, MatchControls, PreparedMatchResources, TurnState};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::{blast_effect_particles, blast_hit};
use w2_sim::mobility_tools::constraint::constraint_blast_reach;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::worm_movement::{MovementMatchServices, MovementTerrain, ToolEntryPlan};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_registered(
    blasts: &[MatchBlast],
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    terrain: MovementTerrain<'_>,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    registry: Option<super::terrain_tools::ExitRegistry<'_>>,
    journal: &mut super::request_journal::MatchRequestJournal,
) -> Result<(), String> {
    for blast in blasts {
        for slot in 0..MATCH_WORMS {
            let Some(actor) = services.actors()[slot] else {
                continue;
            };
            let body = actor.words().body.contact.landing;
            if matches!(body.entry.word_8c, 0x6d | 0x81..=0x83) {
                continue;
            }
            let hit = blast_hit(
                body.position,
                blast.position,
                blast.power,
                blast.impulse_percent,
            )
            .map_err(|error| format!("Blast arithmetic is unavailable: {error:?}"))?;
            //41b2b2..2e7: BEFORE the damage-zero exit, an attached104 actor
            //whose tether415020 reaches enters72. That4194f0 entry writes
            //154 from9d1d and releases the SAME constraint, as Jump405 does.
            if constraint_blast_reach(
                body.entry.word_104 != 0,
                actor.constraint(),
                body.position,
                blast.position,
                blast.power,
            )
            .map_err(|error| format!("Blast tether reach is unavailable: {error}"))?
            {
                release_attached_constraint(services, slot)?;
                let pose = resources.pose(0x17, 0)?;
                services
                    .enter_match_tool_pose(
                        slot,
                        &ToolEntryPlan {
                            mode: 0x72,
                            clear: true,
                            poses: &[pose],
                            roster_before_provider: None,
                            coefficient_c8_after_provider: None,
                            parachute_6c: 0,
                        },
                    )
                    .string_err()?;
            }
            if hit.damage_word == 0 {
                continue;
            }
            //41b2a0 enters base413e50 after the same mode filter.
            journal.blast_tiers.record(blast, hit.damage_word)?;
            //41b2f9 adds the full hit to1ec, which picks the hurt fidget.
            //VirtualE8 (40a8a0, ec!=0) then halves it (41b301) before the
            //particles and damage, and ends the receiver after the damage.
            let mut combat = *services.actor(slot).string_err()?.combat();
            combat.damage_1ec = combat.damage_1ec.wrapping_add(hit.damage_word);
            services.set_combat(slot, combat).string_err()?;
            let held = combat.word_ec != 0;
            let damage = if held {
                hit.damage_word / 2 + 1
            } else {
                hit.damage_word
            };
            hit_particles(
                services,
                journal,
                controls,
                body.position,
                blast.position,
                damage,
            )
            .map_err(|error| format!("Blast effects are unavailable: {error}"))?;
            services.damage(slot, damage, 0).string_err()?;
            if held {
                continue;
            }
            let velocity = MotionVelocity::new(
                body.velocity_x.wrapping_add(hit.impulse.x),
                body.entry.velocity_y.wrapping_add(hit.impulse.y),
            );
            services.set_motion(slot, velocity, 1).string_err()?;
            //4194f0 releases the SAME attachment before its recovery tail.
            //The sole CC host/kernel retains anchor/length/count/segments.
            release_attached_constraint(services, slot)?;
            super::terrain_tools::before_entry(
                services,
                controls,
                resources,
                terrain.terrain().rows(),
                registry,
                slot,
            )?;
            if velocity
                .x
                .wrapping_abs()
                .wrapping_add(velocity.y.wrapping_abs())
                >= 0x70000
            {
                let pose = resources.pose(0x12, 0)?;
                services
                    .enter_match_pose(slot, 0x7e, true, &[pose])
                    .string_err()?;
            } else {
                services.enter_mode(slot, terrain, 0x7d).string_err()?;
            }
            //4194f0 excludes a retained class2 herd (actual2a0!=0) from
            //its firing-exit425. Its later425520/419480 still owns the one
            //armed inventory debit, even when this blast kills the owner.
            if services
                .actor(slot)
                .string_err()?
                .words()
                .body
                .contact
                .landing
                .entry
                .word_2a0
                == 0
            {
                controls.finish_ammunition(slot);
            }
            controls.shooting[slot].interrupt();
            controls.firearms[slot].interrupt();
            controls.melee[slot].interrupt();
            controls.terrain_tools[slot].interrupt();
            if !matches!(body.entry.word_8c, 0x6e | 0x71) {
                controls.firearm_loop[slot] = false;
            }
            if velocity.x < -0x6666 {
                services.set_facing(slot, -1).string_err()?;
            }
            if velocity.x > 0x6666 {
                services.set_facing(slot, 1).string_err()?;
            }
            if turn.active.map(super::super::controls::physical_slot) == Some(slot) {
                turn.skip();
            }
        }
    }
    Ok(())
}

/// Release an attached actor's constraint (`word_104 != 0`) after publishing
/// fall context from the current environment.
pub(super) fn release_attached_constraint(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<(), String> {
    if services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_104
        != 0
    {
        services
            .set_match_fall_context(slot, u32::from(services.environment().context))
            .string_err()?;
        super::mobility_tools::borrowed_constraint_release(services, slot)?;
    }
    Ok(())
}

///41a850's worm-hit particles, retained in task7 order by the journal. The
///sprite follows the shared1154 word set by `**redblood**`.
pub(super) fn hit_particles(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    journal: &mut super::request_journal::MatchRequestJournal,
    controls: &MatchControls,
    position: w2_sim::ground_step::GroundPosition,
    origin: w2_sim::ground_step::GroundPosition,
    amount: i32,
) -> Result<(), String> {
    let red_blood =
        controls.cheat_shared & super::cheats::bit(w2_sim::cheat_codes::CheatCode::Four) != 0;
    let gravity = services.environment().force_y;
    services.with_random(|random| {
        blast_effect_particles(
            position,
            origin,
            amount,
            red_blood,
            gravity,
            random,
            |packet| journal.retain_hit_particle(packet),
        )
        .map_err(|error| format!("{error:?}"))
    })
}
