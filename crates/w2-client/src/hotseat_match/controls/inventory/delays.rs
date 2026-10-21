//! The existing inventory's parallel full-word delays and team413 activation.
//! Callers retain the cells and provide the SAME transactional random streams.
//! No timer, stock table, active owner or random state is retained here.
use super::{Ammunition, MatchWeapon};
use w2_formats::{
    game_weapon_dispatch::GAME_WEAPON_SLOTS,
    game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget},
};
use w2_sim::{
    random::{GameRandomStream, GameRandomStreams},
    worm_movement::MovementSessionError,
};

pub(in crate::hotseat_match) type Delays = [[i32; 6]; GAME_WEAPON_SLOTS];

///42cde0 clears all49 delay words before installing the checked WEP overrides.
pub(in crate::hotseat_match) fn settings_words(
    settings: &GameWeaponSettings,
) -> [u32; GAME_WEAPON_SLOTS] {
    core::array::from_fn(|raw| {
        settings
            .value(WeaponSettingTarget::Delay {
                selector: raw as u8,
            })
            .unwrap_or(0)
    })
}

///415540 copies a delay for nonzero signed stock; zero stock clears the delay.
///Unlike ammunition's prepared-index domain, delay cells use PHYSICAL IDs.
pub(in crate::hotseat_match) fn initialize(
    weapons: &[MatchWeapon],
    stock: &Ammunition,
    words: &[u32; GAME_WEAPON_SLOTS],
) -> Delays {
    let mut delays = [[0; 6]; GAME_WEAPON_SLOTS];
    for (index, weapon) in weapons.iter().enumerate() {
        for team in 0..6 {
            if stock[index][team] != 0 {
                delays[weapon.id.index()][team] = words[weapon.id.index()] as i32;
            }
        }
    }
    delays
}

///One407d30 unlock visit, not a guess at the private original message table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelayUnlock {
    ///Physical1..48 only, in the same scan domain as the original routine.
    pub physical_mask: u64,
    ///Original low8 of ONE45ca70 draw, irrespective of the unlock count.
    pub message_draw: u8,
}

///407e40/413 increments signed94, forwards actor413, then invokes407d30 only
///when the incremented signed counter exceeds1. The common caller must place
///this delegate AFTER its actual actor413 and inside the same tick transaction.
pub(in crate::hotseat_match) fn begin_team_activation(
    turns: &mut [i32],
    team: usize,
) -> Result<(), MovementSessionError> {
    let counter = turns
        .get_mut(team)
        .ok_or(MovementSessionError::Bounds("inventory team activation"))?;
    *counter = counter.wrapping_add(1);
    Ok(())
}

///The caller already incremented94 and delivered413 to the actual actor.
///Reread the retained counter here, matching4085ee after that callback.
pub(in crate::hotseat_match) fn after_actor_activation(
    delays: &mut Delays,
    turns: &[i32],
    team: usize,
    random: &mut GameRandomStreams,
) -> Result<Option<DelayUnlock>, MovementSessionError> {
    let counter = turns
        .get(team)
        .ok_or(MovementSessionError::Bounds("inventory team activation"))?;
    if *counter <= 1 {
        return Ok(None);
    }
    let mut physical_mask = 0;
    for (physical, teams) in delays.iter_mut().enumerate().skip(1) {
        let delay = &mut teams[team];
        if *delay > 0 {
            *delay -= 1;
            if *delay == 0 {
                physical_mask |= 1_u64 << physical;
            }
        }
    }
    Ok((physical_mask != 0).then(|| DelayUnlock {
        physical_mask,
        message_draw: random.next_u32(GameRandomStream::State1138) as u8,
    }))
}

///The production normal adapter borrows the existing services/controls. Its
///publisher can reject a full committed-receipt budget; the caller retains the
///existing outer transaction and installs neither controls nor RNG on failure.
pub(in crate::hotseat_match) fn normal_after_actor_activation<'session>(
    controls: &mut super::super::MatchControls,
    services: &mut w2_sim::worm_movement::MovementMatchServices<'session, 48>,
    team: usize,
    publish: impl FnOnce(
        &mut w2_sim::worm_movement::MovementMatchServices<'session, 48>,
        DelayUnlock,
    ) -> Result<(), MovementSessionError>,
) -> Result<Option<DelayUnlock>, MovementSessionError> {
    let unlock = services.with_random(|random| {
        after_actor_activation(
            &mut controls.weapon_delays,
            &controls.inventory_team_turns,
            team,
            random,
        )
    })?;
    if let Some(unlock) = unlock {
        publish(services, unlock)?;
    }
    Ok(unlock)
}
