//! Original41d3c0 off-world/wet selection at the existing entity visit.
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::{GameRandomStream, GameRandomStreams};
use w2_sim::worm_movement::{MovementSessionError, PreparedControl};

pub(super) enum WaterControl {
    Dry,
    Sinking,
    Removed,
}

///41cac0 precedes this visit's principal and even its off-world branch. It
///sees the old mode: initial83 entry starts bubbles on the following visit.
pub(super) fn prefix(
    actor: &PreparedControl,
    phase: &mut u32,
    random: &mut GameRandomStreams,
    mut emit: impl FnMut([i32; 5]) -> Result<(), MovementSessionError>,
) -> Result<(), MovementSessionError> {
    //41cad5 samples position before the old-mode query and provider prefix.
    let body = actor.words().body;
    let position = body.contact.landing.position;
    let offset = (body.contact.word_1a0 as i32).wrapping_mul(0x30000);
    if matches!(body.contact.landing.entry.word_8c, 0x82 | 0x83) {
        *phase = phase.wrapping_add(0x4000);
        while (*phase as i32) > 0xffff {
            *phase = phase.wrapping_sub(0x10000);
            //Subtract first, draw once even on full30d0, then actual45c120.
            let kind = (random.next_u32(GameRandomStream::State113c) & 3) as i32 + 1;
            emit([
                position.x.wrapping_add(offset),
                position.y.wrapping_sub(0x50000),
                offset,
                0,
                kind,
            ])?;
        }
    }
    Ok(())
}

///42c200 already sampled its one113c kind in Grave::advance_event. Its45c120
///packet uses the grave position and ZERO velocity, with no worm-facing offset.
pub(super) fn emit_grave_bubble(
    grave: &w2_sim::hotseat_match::Grave,
    event: w2_sim::hotseat_match::GraveEvent,
    tasks: &mut super::environment_rules::SceneTasks,
    waterline: i32,
    journal: &mut super::request_journal::MatchRequestJournal,
) -> Result<(), String> {
    if let Some(kind) = event.bubble {
        tasks.emit_recorded(
            [
                grave.body.position.x,
                grave.body.position.y,
                0,
                0,
                i32::from(kind),
            ],
            waterline,
            journal,
        )?;
    }
    Ok(())
}

/// Called after the one provider/common prefix and before death/shot/locomotion
/// principals. Drowning removes no terrain and creates no ordinary death grave.
pub(super) fn control(
    slot: usize,
    actor: &mut PreparedControl,
    removal_y: i32,
    random: &mut GameRandomStreams,
    drowning_pose: Option<w2_sim::provider_phase::ProviderPhaseEntry>,
) -> Result<WaterControl, MovementSessionError> {
    let map = |error| MovementSessionError::Actor { slot, error };
    let words = actor.words();
    if words.body.contact.landing.position.y >> 16 >= removal_y {
        //41d3c0's off-world branch takes this obituary draw at the physical
        // entity visit, before any later worm can consume the shared stream.
        random.next_u32(GameRandomStream::State1138);
        return Ok(WaterControl::Removed);
    }
    let mode = words.body.contact.landing.entry.word_8c;
    if matches!(mode, 0x81 | 0x82) {
        return Ok(WaterControl::Dry);
    }
    if words.body.word_f8 != 0 && mode != 0x83 {
        let health = actor
            .health()
            .ok_or(MovementSessionError::Bounds("drowning health binding"))?
            .current;
        //4194f0 performs forced damage before storing the new83 mode. The
        //45cb10(9) call only selects presentation text; it draws no RNG.
        actor.apply_match_damage(health, 1).map_err(map)?;
        //44d990 registers selected-Water wdrown.spr as0x11. The checked
        //provider was resolved before Start; its existing prefix owns phase.
        let pose =
            drowning_pose.ok_or(MovementSessionError::Bounds("prepared drowning provider"))?;
        actor.enter_match_pose(0x83, true, &[pose]).map_err(map)?;
        return Ok(WaterControl::Sinking);
    }
    if mode == 0x83 {
        //The admitted water-only body remains active through f8 or velocity
        //until off-world removal. Its provider phase never gates that removal.
        Ok(WaterControl::Sinking)
    } else {
        Ok(WaterControl::Dry)
    }
}

///The same water principal with the live registry available for the OLD71
///exit between forced damage and83 entry. Other modes use the existing path.
pub(super) fn control_registered(
    slot: usize,
    services: &mut w2_sim::worm_movement::MovementMatchServices<'_, MATCH_WORMS>,
    removal_y: i32,
    resources: &super::PreparedMatchResources,
    collision: &[u8],
    controls: &mut super::MatchControls,
    registry: super::terrain_tools::ExitRegistry<'_>,
) -> Result<WaterControl, String> {
    let words = services.actor(slot).string_err()?.words();
    let entering = !matches!(words.body.contact.landing.entry.word_8c, 0x81..=0x83)
        && words.body.contact.landing.position.y >> 16 < removal_y
        && words.body.word_f8 != 0;
    let drowning_pose = entering
        .then(|| resources.common_drowning_pose())
        .transpose()?;
    if (words.body.contact.landing.entry.word_8c == 0x71
        || words.body.contact.landing.entry.word_104 != 0)
        && !matches!(words.body.contact.landing.entry.word_8c, 0x81..=0x83)
        && words.body.contact.landing.position.y >> 16 < removal_y
        && words.body.word_f8 != 0
    {
        let health = services
            .actor(slot)
            .string_err()?
            .health()
            .ok_or("The drowning actor has no roster health.")?
            .current;
        services.damage(slot, health, 1).string_err()?;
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
        super::terrain_tools::before_entry(
            services,
            controls,
            resources,
            collision,
            Some(registry),
            slot,
        )?;
        services
            .enter_match_pose(
                slot,
                0x83,
                true,
                &[drowning_pose.ok_or("Missing prepared drowning provider.")?],
            )
            .string_err()?;
        return Ok(WaterControl::Sinking);
    }
    services
        .with_actor(slot, |actor, random| {
            control(slot, actor, removal_y, random, drowning_pose)
        })
        .string_err()
}
