//!43bb90's real actor7d5 query, using the SAME FC/F8 registry projection.
use super::super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ground_step::{GroundPosition, GroundStep},
    world_objects::{CratePointHost, TerrainPoint, crate_terrain_points},
    worm_movement::MovementMatchServices,
};
struct Points<'a, 's> {
    services: &'a MovementMatchServices<'s, MATCH_WORMS>,
    configuration: &'a CheckedHotseatSetup,
    resources: &'a PreparedMatchResources,
    entries: &'a ProjectilePool,
    collision: &'a [u8],
    slot: usize,
}
impl CratePointHost for Points<'_, '_> {
    type Error = String;
    fn blocked(&mut self, p: GroundPosition) -> Result<bool, String> {
        //65/67 excludes grave15. Keep a genuinely changed mask diagnostic,
        //rather than pretending the empty grave projection owns a real grave.
        if self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .word_7c
            & (1 << 15)
            != 0
        {
            return Err("Crate point query requires an admitted grave holder.".into());
        }
        super::super::constraint_host::position_blocked(
            self.services,
            self.resources,
            self.configuration,
            self.entries,
            &[None; MATCH_WORMS],
            self.collision,
            self.slot,
            p,
        )
    }
    fn ground(&mut self, p: GroundPosition, delta: i32, limit: i32) -> Result<GroundStep, String> {
        let mut error = None;
        let result = w2_sim::ground_step::ground_step(p, delta, limit, |x, y| {
            if error.is_some() {
                return false;
            }
            match self.blocked(GroundPosition { x, y }) {
                Ok(value) => value,
                Err(failure) => {
                    error = Some(failure);
                    false
                }
            }
        })
        .string_err()?;
        if let Some(error) = error {
            Err(error)
        } else {
            Ok(result)
        }
    }
    fn nearby_mine(&mut self, p: GroundPosition) -> Result<bool, String> {
        //Actual46bc94=452c30; query7d6 returns raw164, the retained dud
        //word. Disabled/arming/triggered/protection are not substitutes. The
        //original subtracts fixed words BEFORE shifting signed pixels.
        Ok(self
            .entries
            .iter()
            .flatten()
            .filter(|entry| !entry.body.removed)
            .any(|entry| {
                entry
                    .mine
                    .is_some_and(|mine| mine_blocks_point(p, entry.body.position, mine.dud))
            }))
    }
}

pub(super) fn query(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    entries: &ProjectilePool,
    collision: &[u8],
    slot: usize,
) -> Result<w2_sim::world_objects::CrateTerrainPoints, String> {
    let actor = services.actor(slot).string_err()?;
    let words = actor.words();
    let body = words.body;
    let clearance = if let Some(value) = actor.tools().clearance_198 {
        value
    } else {
        w2_sim::mobility_tools::constraint::constructor_clearance_198(
            services.environment().force_y,
        )
        .string_err()?
    };
    let mut host = Points {
        services,
        configuration,
        resources,
        entries,
        collision,
        slot,
    };
    crate_terrain_points(
        &mut host,
        body.contact.landing.position,
        body.contact.landing.entry.word_8c,
        body.contact.word_1a0 as i32,
        services.environment().waterline,
        clearance,
        services.environment().force_y,
        services.control_context(slot).string_err()?.input_gate_9d3a,
    )
}

///402a10/402a90 on living worms in actual one-based team order. There is
///exactly ONE1138 draw even when no living/positive-weight entries exist.
pub(super) fn choose_actor(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    team: u32,
) -> Result<Option<usize>, String> {
    let team = team
        .checked_sub(1)
        .filter(|&team| {
            configuration
                .roster
                .counts
                .get(team as usize)
                .is_some_and(|count| *count != 0)
        })
        .ok_or("Intelligence crate team is unavailable.")? as usize;
    let mut candidates = [(0usize, 0i32); 8];
    let mut len = 0;
    let mut total = 0i32;
    for worm in 0..usize::from(configuration.roster.counts[team]) {
        let slot = team * 8 + worm;
        let Some(actor) = services.actors()[slot].as_ref() else {
            continue;
        };
        let current = actor
            .health()
            .ok_or("Intelligence candidate has no health binding.")?
            .current;
        if current == 0 {
            continue;
        }
        let initial = i32::from(configuration.roster.health[team][worm]);
        let missing = initial.wrapping_sub(current);
        let missing = if missing < 0 { 1 } else { missing };
        let weight = (initial / 2).wrapping_add(missing);
        if weight < 1 {
            continue;
        }
        total = total
            .checked_add(weight)
            .ok_or("Intelligence candidate weight overflow.")?;
        candidates[len] = (slot, weight);
        len += 1;
    }
    let draw = services.with_random(|random| {
        Ok::<_, String>(random.next_u32(w2_sim::random::GameRandomStream::State1138))
    })?;
    if len == 0 {
        return Ok(None);
    }
    let mut cumulative = 0i32;
    for &(slot, weight) in &candidates[..len] {
        cumulative = cumulative
            .checked_add(weight)
            .ok_or("Intelligence cumulative weight overflow.")?;
        let threshold = cumulative
            .checked_mul(65536)
            .ok_or("Intelligence scaled weight overflow.")?
            / total;
        if (draw >> 8) & 0xffff < threshold as u32 {
            return Ok(Some(slot));
        }
    }
    Ok(None)
}

pub(super) fn candidate_position(
    origin: GroundPosition,
    point: TerrainPoint,
) -> Option<GroundPosition> {
    let distance = i32::from(point.x)
        .wrapping_sub(origin.x >> 16)
        .wrapping_abs()
        .wrapping_add(
            i32::from(point.y)
                .wrapping_sub(origin.y >> 16)
                .wrapping_abs(),
        );
    (64..=256)
        .contains(&distance)
        .then_some(GroundPosition::new(
            i32::from(point.x) << 16,
            i32::from(point.y).wrapping_sub(48).wrapping_shl(16),
        ))
}

fn mine_blocks_point(p: GroundPosition, mine: GroundPosition, dud: u32) -> bool {
    dud == 0
        && p.x
            .wrapping_sub(mine.x)
            .wrapping_shr(16)
            .wrapping_abs()
            .wrapping_add(p.y.wrapping_sub(mine.y).wrapping_shr(16).wrapping_abs())
            <= 56
}
