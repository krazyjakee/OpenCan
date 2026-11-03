//! Bounded capability admission before Start, distinct from mutable stock.
//! Candidate construction belongs to world_objects; this consumer draws no RNG
//! and never implements a pickup, a drop trigger or a second inventory.
use super::{CheckedHotseatSetup, MatchWeapon, tool_weapon, weapon};
use crate::StringErr;
use crate::hotseat_match::engine::world_objects::{CrateCatalog, WorldObjectOptions};
use crate::shell::Shell;
use w2_formats::{game_weapon_settings::GameWeaponSettings, option_projection::OptionProjection};
use w2_sim::world_objects::{
    CRATE_PRIORITY_FLAGS, CrateCandidateInputs, CrateCandidates, CrateChoice,
};

/// Union of outputs possible in either recovered ordinary priority phase,
/// the enabled normal secret pool and the forced shower of word 2
/// (`**supershopper**`). This is an admission superset; the actual runtime
/// controller retains ownership of its selected priority phase.
fn possible_contents(
    catalog: &CrateCatalog,
    options: WorldObjectOptions,
    inventories: &[[u8; 49]],
    terrain_scalar: u32,
) -> Result<[bool; 49], String> {
    let mut possible = [false; 49];
    // 444270 reads typed words only with OPT27 (c4b) set, so 439c80's shower
    // can deal from the 4403e0 special bag, which shares the secret pool's
    // eligibility, even when the scheme drops no crates (#95).
    if options.drop.secrets_enabled != 0 {
        for &(choice, _) in catalog.special_candidates(terrain_scalar).entries() {
            if let CrateChoice::Weapon(raw) = choice {
                possible[usize::from(raw)] = true;
            }
        }
    }
    if options.drop.chance == 0 {
        return Ok(possible);
    }
    for inventory in inventories {
        for priority_phase in [false, true] {
            let candidates = CrateCandidates::ordinary(CrateCandidateInputs {
                inventory,
                weights: &catalog.weights,
                priority_flags: &CRATE_PRIORITY_FLAGS,
                priority_phase,
            })
            .map_err(|error| format!("Crate capability candidates are invalid: {error:?}."))?;
            for &(choice, _) in candidates.entries() {
                if let CrateChoice::Weapon(raw) = choice {
                    possible[usize::from(raw)] = true;
                }
            }
        }
    }
    Ok(possible)
}

fn append_profiles<const N: usize>(
    existing: &[MatchWeapon],
    possible: [bool; 49],
    settings: &GameWeaponSettings,
    inventories: [[u8; 49]; N],
    options: &OptionProjection,
) -> Result<Vec<MatchWeapon>, String> {
    let mut admitted = [false; 49];
    for profile in existing {
        let raw = profile.id.index();
        if raw == 0 {
            return Err("The crate health/sentinel grammar is not a weapon profile.".into());
        }
        if core::mem::replace(&mut admitted[raw], true) {
            return Err(format!("Duplicate prepared physical weapon {raw}."));
        }
    }
    let mut appended = Vec::new();
    for raw in 1..49 {
        if !possible[raw] || admitted[raw] {
            continue;
        }
        //45/46 prepare their actual common utility actor profiles through
        //weapon(), just as initial inventory does. Retain every real ticket.
        let profile = if (29..=32).contains(&raw) {
            tool_weapon(settings, raw as u32, inventories, options)
        } else {
            weapon(settings, raw as u32, inventories)
        }
        .map_err(|error| format!("Crate capability {raw}: {error}"))?;
        appended.push(profile);
    }
    Ok(appended)
}

impl CheckedHotseatSetup {
    /// Called after the same checked landscape is prepared, before any family
    /// resource loops or authoritative placement. Failure leaves this setup's
    /// profile vector unchanged. All raw initial stock bytes remain unchanged.
    pub(in crate::hotseat_match) fn prepare_crate_capabilities(
        &mut self,
        setup: &Shell,
        terrain_scalar: u32,
    ) -> Result<(), String> {
        let projection = setup
            .option_projection()
            .ok_or("Crate options are unavailable.")?;
        let settings = setup
            .weapon_configuration()
            .ok_or("Crate weapons are unavailable.")?
            .settings()
            .string_err()?;
        let inventories = self.initial_inventories;
        let catalog = CrateCatalog::prepare(settings);
        let possible = possible_contents(
            &catalog,
            WorldObjectOptions::prepare(projection.projection())?,
            &inventories[..self.teams.len()],
            terrain_scalar,
        )?;
        let appended = append_profiles(
            &self.weapons,
            possible,
            settings,
            inventories,
            projection.projection(),
        )?;
        self.weapons.extend(appended);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #95: `**supershopper**` deals crates from the special bag. With
    /// secret weapons on, every weapon it can deal must be prepared at Start
    /// even when the scheme drops no crates, or collecting it faults.
    #[test]
    fn secret_weapons_admit_the_forced_shower_bag_without_crate_drops() {
        let catalog = CrateCatalog::empty();
        let mut options = WorldObjectOptions::empty();
        assert_eq!(options.drop.chance, 0);
        for scalar in [0, 1] {
            let plain = possible_contents(&catalog, options, &[[0; 49]], scalar).unwrap();
            assert_eq!(plain, [false; 49], "{scalar}");
            options.drop.secrets_enabled = 1;
            let shower = possible_contents(&catalog, options, &[[0; 49]], scalar).unwrap();
            options.drop.secrets_enabled = 0;
            let dealt: Vec<_> = catalog
                .special_bag(scalar)
                .available()
                .iter()
                .filter_map(|choice| match choice {
                    CrateChoice::Weapon(raw) => Some(usize::from(*raw)),
                    CrateChoice::Sentinel => None,
                })
                .collect();
            assert!(!dealt.is_empty(), "{scalar}");
            assert!(dealt.iter().all(|&raw| shower[raw]), "{scalar}");
        }
    }
}
