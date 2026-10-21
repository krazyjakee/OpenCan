use super::super::request_journal::MatchRequestJournal;
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::MovementMatchServices;

/// Actor41a9a0's actual419 case, AFTER the normal event/child visitor's guards.
/// Lookup415a50 reads the bound current roster cell;419f60 receives current-1
/// with force0. Reuse its context/signed gates, notifications and pending damage.
/// The enclosing common visitor drains/journals the normal request windows at
/// the same synchronous boundaries; this function never acknowledges damage.
pub(in crate::hotseat_match::engine) fn reduce_actor_energy_419(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
) -> Result<i32, String> {
    let current = services
        .actor(slot)
        .string_err()?
        .health()
        .ok_or_else(|| "Environmental419 requires the existing actor health binding.".to_owned())?
        .current;
    services
        .damage(slot, current.wrapping_sub(1), 0)
        .string_err()
}

/// Base419 visits the actual registered actors in physical order. The same
/// journal drains each synchronous receiver before another actor can observe
/// its health, notifications or RNG. The caller owns the encompassing staged
/// transaction; this does not acknowledge pending damage or settle a turn.
pub(in crate::hotseat_match::engine) fn reduce_registered_energy_419(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    journal: &mut MatchRequestJournal,
) -> Result<(), String> {
    for slot in 0..MATCH_WORMS {
        if services.actors()[slot].is_none() {
            continue;
        }
        journal.flush(services).string_err()?;
        reduce_actor_energy_419(services, slot)?;
        journal.flush(services).string_err()?;
    }
    Ok(())
}
