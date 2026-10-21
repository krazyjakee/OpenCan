//! Checked profiles installed in the ordinary configuration. Existing class2
//! action cells, class1 shooting, registry and synchronous blast receivers are
//! borrowed by the family; no second simulation or inventory is introduced.
use super::*;
use crate::hotseat_match::{MatchWeapon, SecondaryWeapon};

pub(in crate::hotseat_match) fn prepare_match_weapon(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
    ammo: [u8; w2_sim::hotseat_match::MAX_TEAMS],
) -> Result<MatchWeapon, String> {
    //48 has no WEP row or delay projection. Its initialized descriptor is
    //not permission to create an unrelated imported delay setting.
    //The common inventory owner retains Ming's imported initial delay. Family
    //preparation does not reject a valid delayed capability or grant its stock.
    let profile = prepare_projectile(settings, id)?;
    if profile.actions != 1 {
        return Err(
            "The selected special action count is outside the recovered one-action profile.".into(),
        );
    }
    let primary = profile.primary;
    let placed = if id.value() == 38 {
        Some(super::super::placed_explosives::prepare(settings, id)?)
    } else {
        None
    };
    let children = match (profile.secondary, profile.fragmentation) {
        (Some(child), Some(fragmentation)) => Some(SecondaryWeapon {
            launch: fragmentation.children,
            ballistic: child.ballistic,
            body_mode: child.body_mode,
            blast_power: child.blast_power,
            blast_variation_percent: child.blast_variation_percent,
            impulse_percent: child.impulse_percent,
            blast_y_offset_percent: child.blast_y_offset_percent,
            homing: child.homing,
            remote: child.remote,
        }),
        (None, None) => None,
        _ => return Err("The special projectile has an incomplete secondary composition.".into()),
    };
    Ok(MatchWeapon {
        id,
        terrain_tool: None,
        placed,
        strike: None,
        mobility: None,
        rope: None,
        animal: None,
        fire: None,
        firearm: None,
        melee: None,
        melee_actions: 0,
        melee_retreat_ms: 0,
        fire_retreat_ms: profile.retreat_ms,
        fire_selection_word: 0,
        ballistic: primary.ballistic,
        body_mode: primary.body_mode,
        blast_power: primary.blast_power,
        blast_variation_percent: primary.blast_variation_percent,
        impulse_percent: primary.impulse_percent,
        blast_y_offset_percent: primary.blast_y_offset_percent,
        fixed_power_percent: profile.fixed_power_percent,
        ammo,
        homing: primary.homing,
        remote: primary.remote,
        children,
    })
}
