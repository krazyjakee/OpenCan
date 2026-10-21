//! Synchronous blast settlement against actors and graves.
use super::*;
use crate::StringErr;

#[allow(clippy::too_many_arguments)]
fn settle_blast_inner(
    blast: MatchBlast,
    services: &mut w2_sim::worm_movement::MovementMatchServices<'_, 48>,
    resources: &PreparedMatchResources,
    rows: &[u8],
    controls: &mut MatchControls,
    turn: &mut TurnState,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; 48],
    journal: &mut request_journal::MatchRequestJournal,
    registry: Option<(&CheckedHotseatSetup, &ProjectilePool)>,
) -> Result<(), String> {
    let mask = w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), rows)
        .map_err(|error| format!("Blast receiver terrain is unavailable: {error:?}"))?;
    let terrain = MovementTerrain::new(
        mask,
        resources.worm.mask(),
        resources.worm.offset.0,
        resources.worm.offset.1,
    );
    journal.flush(services).string_err()?;
    recovery::apply_registered(
        &[blast],
        services,
        resources,
        terrain,
        controls,
        turn,
        registry.map(|(configuration, projectiles)| terrain_tools::ExitRegistry {
            configuration,
            projectiles,
            graves,
        }),
        &mut journal.blast_tiers,
    )?;
    journal.flush(services).string_err()?;
    for grave in graves.iter_mut().flatten() {
        grave
            .receive_blast(blast.position, blast.power, blast.impulse_percent)
            .map_err(|error| format!("Grave blast arithmetic is unavailable: {error:?}"))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn settle_registered_blast(
    blast: MatchBlast,
    services: &mut w2_sim::worm_movement::MovementMatchServices<'_, 48>,
    resources: &PreparedMatchResources,
    rows: &[u8],
    controls: &mut MatchControls,
    turn: &mut TurnState,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; 48],
    journal: &mut request_journal::MatchRequestJournal,
    configuration: &CheckedHotseatSetup,
    projectiles: &ProjectilePool,
) -> Result<(), String> {
    //439c80/3fd stores packet1/2 in534/538 BEFORE forwarding.
    //Retain this exact synchronous writer, not a later scan of blast receipts.
    journal.controller_position = Some(blast.position);
    settle_blast_inner(
        blast,
        services,
        resources,
        rows,
        controls,
        turn,
        graves,
        journal,
        Some((configuration, projectiles)),
    )
}
