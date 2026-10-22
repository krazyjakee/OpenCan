//! Original idle65 provider owner: entry helper41fd10's table rows and the
//! 41d3c0 mode65 principal41fe40. Every idle worm runs the SAME principal; a
//! surrendered team only changes its target. It returns a finished weapon,
//! walk or landing pose to breathing instead of leaving that provider in place.
use super::{CheckedHotseatSetup, MatchControls, PreparedMatchResources};
use w2_sim::{
    fixed_word::fixed_mul,
    provider_phase::ProviderPhaseEntry,
    worm_movement::{MovementSessionError, PreparedControl, base_idle_resource},
};

//Complete478ad0 rows in original physical order, without the zero sentinel.
//The third word selects41fe40's aim recovery; zero rows are41fd10 entry rows.
pub(super) const TRANSITIONS: [(u32, u32, bool); 41] = [
    (0x109, 0x129, false),
    (0x123, 0x126, false),
    (0x93, 0x94, false),
    (0x11d, 0x120, false),
    (0x10f, 0x112, false),
    (0x12f, 0x132, false),
    (0x147, 0x156, false),
    (0x153, 0x156, false),
    (0x141, 0x156, false),
    (0x14b, 0x156, false),
    (0x12c, 0x132, false),
    (0x13e, 0x13b, false),
    (0x135, 0x13b, false),
    (0xd9, 0xdc, false),
    (0xe5, 0xe8, false),
    (0xeb, 0xee, false),
    (0xf1, 0xf4, false),
    (0xf7, 0xfa, false),
    (0xfd, 0x100, false),
    (0x90, 0x94, false),
    (0xdf, 0xe2, false),
    (0x5e, 0x61, false),
    (0x64, 0x67, false),
    (0x17d, 0x183, true),
    (0x15c, 0x15f, true),
    (0x165, 0x168, true),
    (0x189, 0x192, true),
    (0x198, 0x19e, true),
    (0x1a4, 0x1aa, true),
    (0x87, 0x8a, true),
    (0x9d, 0xa0, true),
    (0x9a, 0xa3, true),
    (0x16e, 0x177, true),
    (0x171, 0x174, true),
    (0x8d, 0xa9, true),
    (0xac, 0xb2, true),
    (0xb5, 0xbb, true),
    (0xbe, 0xc4, true),
    (0xc7, 0xcd, true),
    (0xd0, 0xd6, true),
    (0x70, 0x6d, true),
];

///The aimed sprites: rows whose frame is the aim angle, which 41fe40 eases
///back to horizontal before the follow-through.
pub(super) fn aimed(resource: u32) -> bool {
    TRANSITIONS
        .iter()
        .any(|&(source, _, recover)| recover && source == resource)
}

//4496e0 registration paths of every distinct table target. These are lookup
//facts; the original follow-through artwork remains external.
pub(in crate::hotseat_match) const TARGET_SPRITES: [(u32, &str); 35] = [
    (0x129, r"data\spr\wprdbak.spr"),
    (0x126, r"data\spr\wprdbk2.spr"),
    (0x94, r"data\spr\wdrlbak.spr"),
    (0x120, r"data\spr\wskpbak.spr"),
    (0x112, r"data\spr\wsurbak.spr"),
    (0x132, r"data\spr\wairbak.spr"),
    (0x156, r"data\spr\wbndbak.spr"),
    (0x13b, r"data\spr\wtelbak.spr"),
    (0xdc, r"data\spr\wdynbak.spr"),
    (0xe8, r"data\spr\wminbak.spr"),
    (0xee, r"data\spr\wcowbak.spr"),
    (0xf4, r"data\spr\wshpbak.spr"),
    (0xfa, r"data\spr\wclnbak.spr"),
    (0x100, r"data\spr\wwmnbak.spr"),
    (0xe2, r"data\spr\wvasbak.spr"),
    (0x61, r"data\spr\whatbak.spr"),
    (0x67, r"data\spr\wnukebk.spr"),
    (0x183, r"data\spr\wuzibak.spr"),
    (0x15f, r"data\spr\wbazbak.spr"),
    (0x168, r"data\spr\wbz2bak.spr"),
    (0x192, r"data\spr\wshgbak.spr"),
    (0x19e, r"data\spr\whgnbak.spr"),
    (0x1aa, r"data\spr\wmgnbak.spr"),
    (0x8a, r"data\spr\wthrbak.spr"),
    (0xa0, r"data\spr\wbsbbk2.spr"),
    (0xa3, r"data\spr\wbsbbak.spr"),
    (0x177, r"data\spr\wbatbak.spr"),
    (0x174, r"data\spr\wbatbk2.spr"),
    (0xa9, r"data\spr\wgrnbak.spr"),
    (0xb2, r"data\spr\wclsbak.spr"),
    (0xbb, r"data\spr\whclbak.spr"),
    (0xc4, r"data\spr\wbanbak.spr"),
    (0xcd, r"data\spr\wpbmbak.spr"),
    (0xd6, r"data\spr\whgrbak.spr"),
    (0x6d, r"data\spr\wblowbk.spr"),
];

///Targets of table rows whose source the match has already prepared. The
///caller admits these at Start, never while a tick reads the provider.
pub(in crate::hotseat_match) fn reachable_targets(
    prepared: impl Fn(u32) -> bool,
) -> Vec<(u32, &'static str)> {
    TARGET_SPRITES
        .into_iter()
        .filter(|&(target, _)| {
            !prepared(target)
                && TRANSITIONS
                    .iter()
                    .any(|&(source, row, _)| row == target && prepared(source))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    Keep,
    Append(u32),
    Phase(u32),
    Replace(u32),
}

///41fe40's target before its table scan: the same41fdb0 base idle resource
///the fidget owner appends. The supported owner never produces nonzero148.
pub(super) fn target(
    actor: &PreparedControl,
    surrendered: &[u32; 6],
) -> Result<u32, MovementSessionError> {
    let team = actor.words().body.contact.landing.entry.word_134;
    let flag = team
        .checked_sub(1)
        .and_then(|team| surrendered.get(team as usize))
        .ok_or(MovementSessionError::Bounds("idle team identity"))?;
    Ok(base_idle_resource(
        0,
        *flag,
        actor.health().map_or(i32::MAX, |health| health.current),
    ))
}

pub(super) fn plan(resource: u32, phase: u32, target: u32) -> Plan {
    if resource == target || (target == 0x10f && resource == 0x10c) {
        return Plan::Keep;
    }
    if TRANSITIONS.iter().any(|&(_, row, _)| row == resource) {
        return if ((phase & 0xffff0000) as i32) < 0x10000 {
            Plan::Keep
        } else {
            Plan::Append(target)
        };
    }
    if let Some(&(_, row, _)) = TRANSITIONS
        .iter()
        .find(|&&(source, _, recover)| source == resource && recover)
    {
        if phase == 0x8000 {
            return Plan::Append(row);
        }
        let delta = (phase as i32).wrapping_sub(0x8000);
        let next = if delta.wrapping_abs() < 0x71c {
            0x8000
        } else {
            fixed_mul(phase as i32, 0xb333).wrapping_add(fixed_mul(0x8000, 0x4ccc)) as u32
        };
        return Plan::Phase(next);
    }
    if TRANSITIONS.iter().any(|&(source, _, _)| source == resource) {
        return Plan::Keep;
    }
    //41d0b0 subtract30 then an unsigned2a bound and complete byte/pointer
    //tables. Exactly15 resources return1, even for imported high-word aliases.
    let relative = resource.wrapping_sub(0x30);
    if relative <= 0x2a && relative.is_multiple_of(3) {
        return Plan::Keep;
    }
    Plan::Replace(target)
}

///41d7a0..41d80f, straight after the controlled actor's15c increment.
///`eligible` is the same13c/140/415ed0/f0 predicate that gates15c (41d7e7
///repeats415ed0 with no write between). From the25th such visit in65 a
///retained168 weapon comes back out through virtual80(67); no input, clock
///or RNG takes part. Descriptor kind4 subkinds6/c (Bungee, Parachute) stay
///holstered. Retirement (surrender included) clears13c/168/260 first.
fn takes_weapon_out(
    eligible: bool,
    idle_15c: i32,
    mode: u32,
    selected_168: u32,
    input_260: u32,
    descriptor: [u32; 3],
) -> bool {
    eligible
        && idle_15c >= 0x19
        && selected_168 != 0
        && input_260 != 0
        && mode == 0x65
        && !(descriptor[0] == 4 && matches!(descriptor[1], 6 | 0xc))
}

///The prepared profile standing in for2f8 when41d80b fires this visit.
pub(super) fn weapon_out(
    controls: &MatchControls,
    configuration: &CheckedHotseatSetup,
    slot: usize,
    mode: u32,
    eligible: bool,
) -> Option<usize> {
    if !controls.selection_present[slot] {
        return None;
    }
    let index = controls.selected_weapons[slot];
    let weapon = configuration.weapons.get(index)?;
    let cells = controls.animal_actor[slot];
    takes_weapon_out(
        eligible,
        controls.actor_draw[slot].idle_15c,
        mode,
        cells.selected_168,
        cells.input_260,
        configuration.weapon_discriminators[weapon.id.index()],
    )
    .then_some(index)
}

///Call only after the actual serialized41d/death receiver has consumed its
///visit and before the common suffix. Other modes keep their own principal.
pub(super) fn control(
    slot: usize,
    actor: &mut PreparedControl,
    controls: &MatchControls,
    resources: &PreparedMatchResources,
) -> Result<(), MovementSessionError> {
    if actor.words().body.contact.landing.entry.word_8c != 0x65 {
        return Ok(());
    }
    let target = target(actor, &controls.surrendered)?;
    let provider = actor.words().provider.current;
    let map = |error| MovementSessionError::Actor { slot, error };
    match plan(provider.resource_8, provider.phase_c, target) {
        Plan::Keep => Ok(()),
        Plan::Phase(phase) => {
            actor.set_match_phase(phase);
            Ok(())
        }
        Plan::Append(resource) if resource != target => match follow_through(resources, resource) {
            Some(pose) => actor.set_match_provider(false, &[pose]).map_err(map),
            None => actor
                .set_match_provider(true, &base_poses(resources, target)?)
                .map_err(map),
        },
        Plan::Append(resource) => actor
            .set_match_provider(false, &[base_pose(resources, resource)?])
            .map_err(map),
        Plan::Replace(resource) => actor
            .set_match_provider(true, &base_poses(resources, resource)?)
            .map_err(map),
    }
}

///Start admits every reachable row target the archive contains. A row whose
///optional artwork is absent goes straight to the base idle pose instead of
///stopping the match; complete original data never takes this branch.
fn follow_through(resources: &PreparedMatchResources, resource: u32) -> Option<ProviderPhaseEntry> {
    resources.pose(resource, 0).ok()
}

fn base_pose(
    resources: &PreparedMatchResources,
    resource: u32,
) -> Result<ProviderPhaseEntry, MovementSessionError> {
    resources
        .pose(resource, 0)
        .map_err(|_| MovementSessionError::Bounds("idle base resource"))
}

///The fallback clear then10c,10f for a surrendered team, else one breath.
fn base_poses(
    resources: &PreparedMatchResources,
    target: u32,
) -> Result<Vec<ProviderPhaseEntry>, MovementSessionError> {
    if target == 0x10f {
        Ok(vec![
            base_pose(resources, 0x10c)?,
            base_pose(resources, 0x10f)?,
        ])
    } else {
        Ok(vec![base_pose(resources, target)?])
    }
}

///41fd10's provider effect for an ordinary4194f0 entry into65: a matching
///zero-third row clears and queues its target at phase0. A nonzero415dd0
///gate with prior10f/10c skips the scan. Returns the enter_match_pose list.
pub(in crate::hotseat_match) fn entry(
    actor: &PreparedControl,
    surrendered: &[u32; 6],
    resources: &PreparedMatchResources,
) -> Result<(bool, Vec<ProviderPhaseEntry>), MovementSessionError> {
    let resource = actor.words().provider.current.resource_8;
    let target = target(actor, surrendered)?;
    if target == 0x10f && matches!(resource, 0x10f | 0x10c) {
        return Ok((false, Vec::new()));
    }
    match TRANSITIONS
        .iter()
        .find(|&&(source, _, recover)| source == resource && !recover)
    {
        Some(&(_, row, _)) => Ok((
            true,
            match follow_through(resources, row) {
                Some(pose) => vec![pose],
                None => base_poses(resources, target)?,
            },
        )),
        None => Ok((false, Vec::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::takes_weapon_out;
    use crate::hotseat_match::controls::actor_draw::ActorDrawState;
    use w2_formats::game_weapon_dispatch::GameWeaponId;

    fn descriptor(physical: u32) -> [u32; 3] {
        let metadata = GameWeaponId::new(physical)
            .expect("physical weapon")
            .metadata();
        [metadata.kind, metadata.subkind, metadata.mode]
    }

    ///Visits after the worm stops (the input prefix zeroed15c) until41d80b
    ///fires, or None within `limit`.
    fn visits_until_draw(
        eligible: impl Fn(usize) -> bool,
        selected_168: u32,
        input_260: u32,
        limit: usize,
    ) -> Option<usize> {
        let mut draw = ActorDrawState::new();
        draw.idle_15c = 0x1234;
        draw.input_prefix();
        (1..=limit).find(|&visit| {
            draw.advance_actor(eligible(visit));
            takes_weapon_out(
                eligible(visit),
                draw.idle_15c,
                0x65,
                selected_168,
                input_260,
                descriptor(selected_168.max(1)),
            )
        })
    }

    #[test]
    fn standing_controlled_worm_takes_its_weapon_out_on_the_25th_visit() {
        assert_eq!(visits_until_draw(|_| true, 1, 1, 200), Some(25));
        //Deterministic: no clock or RNG, so a replay reaches the same visit.
        assert_eq!(visits_until_draw(|_| true, 1, 1, 200), Some(25));
        //Airborne/moving visits (f0 nonzero) neither count nor draw.
        assert_eq!(visits_until_draw(|visit| visit > 10, 1, 1, 200), Some(35));
    }

    #[test]
    fn only_a_retained_controllable_weapon_in_idle65_comes_out() {
        assert_eq!(visits_until_draw(|_| true, 0, 1, 200), None);
        assert_eq!(visits_until_draw(|_| true, 1, 0, 200), None);
        for mode in [0x66, 0x67, 0x68, 0x6b, 0x78] {
            assert!(!takes_weapon_out(true, 0x19, mode, 1, 1, descriptor(1)));
        }
        assert!(!takes_weapon_out(false, 0x19, 0x65, 1, 1, descriptor(1)));
        assert!(!takes_weapon_out(true, 0x18, 0x65, 1, 1, descriptor(1)));
        assert!(!takes_weapon_out(true, i32::MIN, 0x65, 1, 1, descriptor(1)));
    }

    #[test]
    fn bungee_and_parachute_stay_holstered_but_other_kind4_tools_draw() {
        assert_eq!(descriptor(30)[..2], [4, 6]);
        assert_eq!(descriptor(31)[..2], [4, 12]);
        assert!(!takes_weapon_out(true, 0x19, 0x65, 30, 1, descriptor(30)));
        assert!(!takes_weapon_out(true, 0x19, 0x65, 31, 1, descriptor(31)));
        for physical in [29, 32, 25, 28] {
            assert!(takes_weapon_out(
                true,
                0x19,
                0x65,
                physical,
                1,
                descriptor(physical)
            ));
        }
    }

    #[test]
    fn a_surrendered_teams_retired_worm_never_takes_a_weapon_out() {
        //41bba0 retirement (surrender's416) clears168 and260, and drops13c,
        //so the eligibility that advances15c is false as well.
        assert_eq!(visits_until_draw(|_| false, 0, 0, 500), None);
        assert!(!takes_weapon_out(
            false,
            0x7fff_ffff,
            0x65,
            0,
            0,
            descriptor(1)
        ));
        //Even a stale selection cannot draw once13c is gone.
        assert!(!takes_weapon_out(
            false,
            0x7fff_ffff,
            0x65,
            1,
            1,
            descriptor(1)
        ));
    }
}
