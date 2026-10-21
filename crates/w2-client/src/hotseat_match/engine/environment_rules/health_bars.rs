//! Borrow the normal health cells at the core4279f0 point. Retained fractions
//! affect shared pending work, never authoritative damage or roster health.
use w2_sim::{environment_rules::TeamHealthBars, worm_movement::MovementMatchServices};

pub(in crate::hotseat_match::engine) fn advance_health_bars(
    services: &MovementMatchServices<'_, 48>,
    bars: &mut TeamHealthBars<6>,
    pending: &mut u32,
) -> Result<(), String> {
    let mut current = [0i32; 6];
    let mut combined = [0i32; 6];
    for (slot, actor) in services.actors().iter().enumerate() {
        let Some(health) = actor.as_ref().and_then(|actor| actor.health()) else {
            continue;
        };
        let team = slot / 8;
        current[team] = current[team].wrapping_add(health.current);
        combined[team] = combined[team].wrapping_add(health.current.wrapping_add(health.pending));
    }
    if bars.advance(current, combined).map_err(|_| {
        "Environmental team bars have an invalid signed health denominator.".to_owned()
    })? {
        *pending = 12;
    }
    Ok(())
}
