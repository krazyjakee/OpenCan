//! Shared synchronous actor426 receiver used by real firing/task callers.
//! The enclosing staged owner supplies one candidate at a time in registry
//! order. This consumer neither schedules hits nor keeps a health mirror.

use super::{MatchControls, PreparedMatchResources, TurnState};
use crate::StringErr;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::random::GameRandomStream;
use w2_sim::worm_movement::{MovementMatchServices, MovementTerrain};

#[derive(Clone, Copy, Debug)]
pub(super) struct DirectHit {
    pub kind: u32,
    pub position: GroundPosition,
    pub impulse: MotionVelocity,
    pub damage: i32,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn receive_with_registry(
    slot: usize,
    hit: DirectHit,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    collision: &[u8],
    controls: &mut MatchControls,
    turn: &mut TurnState,
    registry: Option<super::terrain_tools::ExitRegistry<'_>>,
    journal: &mut super::request_journal::MatchRequestJournal,
) -> Result<bool, String> {
    let actor = *services.actor(slot).string_err()?;
    let mut combat = *actor.combat();
    if combat.hit_latch_158 != 0 {
        return Ok(false);
    }
    combat.hit_latch_158 = 1;
    services.set_combat(slot, combat).string_err()?;
    let words = actor.words();
    if matches!(words.body.contact.landing.entry.word_8c, 0x6d | 0x81..=0x83) {
        return Ok(false);
    }
    services.add_match_impulse(slot, hit.impulse).string_err()?;
    combat.damage_1ec = combat.damage_1ec.wrapping_add(hit.damage);
    let mut damage = hit.damage;
    match hit.kind {
        0 | 4 | 5 | 6 | 8 => services
            .set_match_fall_context(slot, u32::from(services.environment().context))
            .string_err()?,
        1 => combat.word_208 = 0x10000,
        2 | 7 => {
            damage = damage
                .checked_div(combat.repeated_hits_284.wrapping_add(1))
                .ok_or("The repeated-contact divisor is outside the supported domain.")?;
            combat.repeated_hits_284 = combat.repeated_hits_284.wrapping_add(1);
        }
        _ => {}
    }
    let counter = services.accepted_counter();
    if counter.wrapping_sub(combat.last_voice_280) >= 25 {
        let cue = services.with_random(|random| {
            Ok::<_, String>((random.next_u32(GameRandomStream::State1138) & 255) % 3 + 0x26)
        })?;
        services.emit_match_voice(slot, cue).string_err()?;
        combat.last_voice_280 = counter;
    }
    services.set_combat(slot, combat).string_err()?;
    if combat.word_ec == 0 {
        super::terrain_tools::before_entry(
            services, controls, resources, collision, registry, slot,
        )?;
        let mask = w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), collision)
            .string_err()?;
        let terrain = MovementTerrain::new(
            mask,
            resources.worm.mask(),
            resources.worm.offset.0,
            resources.worm.offset.1,
        );
        services
            .enter_mode(slot, terrain, if hit.kind == 1 { 0x7c } else { 0x7d })
            .string_err()?;
        controls.finish_ammunition(slot);
        controls.shooting[slot].interrupt();
        controls.firearms[slot].interrupt();
        controls.melee[slot].interrupt();
        controls.terrain_tools[slot].interrupt();
        //Digging owns314 through its next41d3c0 prefix.422a20 does not
        //release it at mode entry; preserve that phase for the new family.
        if !matches!(words.body.contact.landing.entry.word_8c, 0x6e | 0x71) {
            controls.firearm_loop[slot] = false;
        }
        if turn.active.map(super::super::controls::physical_slot) == Some(slot) {
            turn.skip();
        }
    }
    if damage != 0 {
        if services.actor(slot).string_err()?.combat().word_ec != 0 {
            damage = damage / 2 + 1;
        }
        super::recovery::hit_particles(
            services,
            journal,
            controls,
            words.body.contact.landing.position,
            hit.position,
            damage,
        )
        .map_err(|error| format!("Contact effects are unavailable: {error}"))?;
        services.damage(slot, damage, 0).string_err()?;
    }
    Ok(true)
}
