//! Actual4561e0 destinations over the current borrowed match. Predictions
//! produce plans; only the later normal input/physics transaction applies them.
use super::world::{CombinedOccupancy, NavigationProbe, World};
use std::cell::Cell;
use w2_sim::ai::*;
use w2_sim::ground_step::GroundPosition;
use w2_sim::random::GameRandom;

fn retain(best: &mut Option<CpuPlan>, plan: CpuPlan, profile: CpuProfile) {
    if best.is_none_or(|previous| plan.preferred_to(previous, profile)) {
        *best = Some(plan);
    }
}

fn input(
    world: &World<'_, '_>,
    physical: u8,
    seed: u32,
    origin: [i32; 2],
    target: [i32; 2],
    radius: i32,
    power: i32,
) -> CpuFamilyInput {
    CpuFamilyInput {
        owner: (world.slot % 8 + 1) as u8,
        physical,
        seed,
        origin,
        target,
        radius,
        power,
    }
}

pub(super) fn weapon(
    world: &World<'_, '_>,
    physical: u8,
    profile: CpuProfile,
    seed: u32,
    random: &mut GameRandom,
    navigation: &mut CpuNavigation,
) -> Result<Option<CpuPlan>, String> {
    let Some(family) = CpuPlanFamily::for_physical(physical) else {
        return Ok(None);
    };
    if world.inventory()[usize::from(physical)] == 0 || navigation.candidates().is_empty() {
        return Ok(None);
    }
    let descriptor = world
        .configuration
        .cpu
        .as_ref()
        .and_then(|cpu| cpu.descriptor(physical))
        .ok_or("CPU evaluator has no checked current descriptor.")?;
    let plan = match family {
        CpuPlanFamily::Ballistic => ballistic(
            world, physical, descriptor, profile, seed, random, navigation,
        )?,
        CpuPlanFamily::Placed => placed(
            world, physical, descriptor, profile, seed, random, navigation,
        )?,
        CpuPlanFamily::Direct | CpuPlanFamily::Targeted => rays(
            world, physical, descriptor, profile, seed, random, navigation,
        )?,
        CpuPlanFamily::Melee => melee(world, physical, descriptor, profile, seed, navigation)?,
    };
    world.check_query()?;
    Ok(plan)
}

struct BallisticWorld<'a, 'b, 's> {
    world: &'a World<'b, 's>,
    profile: CpuProfile,
    origin: Cell<[i32; 2]>,
    occupancy: Option<&'a CombinedOccupancy<'b>>,
}
impl CpuShotSearchWorld for BallisticWorld<'_, '_, '_> {
    type Error = String;
    fn targets(&self) -> &[CpuBlastVictim] {
        &self.world.victims
    }
    fn can_occupy(&self, position: [i32; 2]) -> Result<bool, String> {
        let accepted = self.world.can_occupy(position)?;
        if accepted {
            self.origin.set(position);
        }
        Ok(accepted)
    }
    #[inline]
    fn occupied(&self, x: i32, y: i32) -> bool {
        match self.occupancy {
            Some(occupancy) => occupancy.occupied(x, y),
            None => self.world.occupied(x, y),
        }
    }
    #[inline]
    fn footprint_occupied(&self, pixels: [i32; 2]) -> bool {
        match self.occupancy {
            Some(occupancy) => occupancy.footprint_occupied(pixels),
            None => {
                const OFFSETS: [[i32; 2]; 9] = [
                    [-4, -4],
                    [0, -4],
                    [4, -4],
                    [-4, 0],
                    [0, 0],
                    [-4, 0],
                    [-4, 4],
                    [0, 4],
                    [4, 4],
                ];
                OFFSETS.iter().any(|&[dx, dy]| {
                    self.world
                        .occupied(pixels[0].wrapping_add(dx), pixels[1].wrapping_add(dy))
                })
            }
        }
    }
    fn score_blast(&self, hit: [i32; 2], radius: i32, power: i32) -> CpuDamageScore {
        self.world.radial(
            hit,
            radius,
            power,
            false,
            Some(self.origin.get()),
            self.profile,
        )
    }
}

fn ballistic(
    world: &World<'_, '_>,
    physical: u8,
    descriptor: CpuWeaponDescriptor,
    profile: CpuProfile,
    seed: u32,
    random: &mut GameRandom,
    navigation: &CpuNavigation,
) -> Result<Option<CpuPlan>, String> {
    let environment = world.services.environment();
    let search = descriptor.ballistic_search(CpuBallisticContext {
        physical,
        own_team: (world.slot / 8 + 1) as u8,
        profile,
        fuse: world.fuse_selectable(u32::from(physical)),
        environment_force: [environment.force_x, environment.force_y],
        ceiling: world.configuration.force_borders || world.resources.terrain.opaque_scalar() != 0,
        solid_borders: world.configuration.force_borders,
    });
    let projection = BallisticWorld {
        world,
        profile,
        origin: Cell::new(world.actor_position()),
        occupancy: world.combined_occupancy(),
    };
    Ok(
        search_ballistic_weapon(&projection, navigation.candidates(), random, search)?.map(
            |choice| {
                CpuPlan::ballistic(
                    (world.slot % 8 + 1) as u8,
                    seed,
                    search.radius,
                    search.power,
                    choice,
                )
            },
        ),
    )
}

fn placed(
    world: &World<'_, '_>,
    physical: u8,
    descriptor: CpuWeaponDescriptor,
    profile: CpuProfile,
    seed: u32,
    random: &mut GameRandom,
    navigation: &mut CpuNavigation,
) -> Result<Option<CpuPlan>, String> {
    let (radius, power) = match descriptor.word(0x6c) {
        Some(1) => {
            let power = descriptor.word(0x88).expect("checked CPU88");
            (power.wrapping_mul(2).wrapping_add(16), power)
        }
        Some(2) => descriptor.blast(false),
        _ => return Ok(None),
    };
    let stride = (navigation.candidates().len() / 10).max(1);
    let mut best = None;
    for victim in &world.victims {
        if victim.owner[0] == (world.slot / 8 + 1) as u8 {
            continue;
        }
        let offset = (random.next_u32() >> 16) as usize % stride;
        for index in (offset..navigation.candidates().len()).step_by(stride) {
            let origin = navigation.candidates()[index]
                .position
                .map(|v| i32::from(v) << 16);
            if let Some(mut plan) = cpu_placed_trial(
                input(
                    world,
                    physical,
                    seed,
                    origin,
                    victim.position,
                    radius,
                    power,
                ),
                |hit, radius, power, skip| {
                    world.radial(hit, radius, power, skip, Some(origin), profile)
                },
            ) {
                plan.details[5] = index as i32;
                retain(&mut best, plan, profile);
            }
        }
    }
    let Some(mut plan) = best else {
        return Ok(None);
    };
    //41ed20 tests only the winning placed candidate, then appends its escape
    //paths. It does not retry a lower scoring blast if this escape fails.
    let origin = [plan.details[2], plan.details[3]];
    if !world.can_occupy(origin)? {
        return Ok(None);
    }
    let probe = NavigationProbe { world, origin };
    let actor = world
        .context()
        .ok_or("CPU placed evaluator lost its owner.")?;
    if !navigation.search_append(
        &probe,
        actor.actor.observation.mode,
        GroundPosition::new(origin[0], origin[1]),
        actor.actor.facing,
        actor.artillery,
    )? {
        return Ok(None);
    }
    let Some(index) = world.choose_from(navigation.escape_candidates(), origin, origin, 2)? else {
        return Ok(None);
    };
    let escape = navigation.escape_candidates()[index]
        .position
        .map(|v| i32::from(v) << 16);
    if world.blocked_from(GroundPosition::new(escape[0], escape[1]), Some(origin))? {
        return Ok(None);
    }
    plan.damage = world.radial(origin, radius, power, false, Some(escape), profile);
    plan.details[6] = index as i32;
    Ok(Some(plan))
}

fn rays(
    world: &World<'_, '_>,
    physical: u8,
    descriptor: CpuWeaponDescriptor,
    profile: CpuProfile,
    seed: u32,
    random: &mut GameRandom,
    navigation: &CpuNavigation,
) -> Result<Option<CpuPlan>, String> {
    let family = CpuPlanFamily::for_physical(physical).expect("checked ray evaluator family");
    let (radius, power) = if family == CpuPlanFamily::Direct {
        let damage = descriptor.word(0x90).expect("checked CPU90");
        (
            damage.wrapping_mul(2).wrapping_add(8),
            damage.wrapping_mul(descriptor.word(0x7c).expect("checked CPU7c")),
        )
    } else {
        descriptor.blast(true)
    };
    let own_team = (world.slot / 8 + 1) as u8;
    let occupancy = world.combined_occupancy();
    let direct_range = if family == CpuPlanFamily::Direct {
        descriptor.word(0x9c).expect("checked CPU9c")
    } else {
        0
    };
    let targeted_slope = if family == CpuPlanFamily::Targeted {
        world
            .services
            .environment()
            .force_x
            .wrapping_mul(descriptor.word(0x68).expect("checked CPU68"))
            / 100
    } else {
        0
    };
    let targeted_direction = if world.registry_counter & 1 == 0 {
        1
    } else {
        -1
    };
    let stride = (navigation.candidates().len() / 10).max(1);
    let mut best = None;
    for victim in &world.victims {
        if victim.owner[0] == own_team {
            continue;
        }
        let mut target = victim.position;
        if family == CpuPlanFamily::Direct {
            target[1] = target[1].wrapping_add(0x80000);
        }
        let offset = (random.next_u32() >> 16) as usize % stride;
        // `cpu_targeted_trial`'s incoming ray depends only on `target`, `slope`,
        // `lower_limit`, and world occupancy (never `origin`), so trace it at
        // most once per enemy target and rescore per valid candidate `origin`.
        let mut cached_targeted: Option<Option<CpuPlan>> = None;
        for index in (offset..navigation.candidates().len()).step_by(stride) {
            let origin = navigation.candidates()[index]
                .position
                .map(|v| i32::from(v) << 16);
            if physical == 44 && (origin[0].wrapping_sub(target[0]).wrapping_abs() >> 16) < 256 {
                continue;
            }
            if !world.can_occupy(origin)? {
                continue;
            }
            let input = input(world, physical, seed, origin, target, radius, power);
            let score = |hit, radius, power, skip| {
                world.radial(hit, radius, power, skip, Some(origin), profile)
            };
            let plan = if family == CpuPlanFamily::Direct {
                let trial = if let Some(occ) = occupancy {
                    cpu_direct_trial(input, direct_range, |x, y| occ.occupied(x, y), score)
                } else {
                    cpu_direct_trial(input, direct_range, |x, y| world.occupied(x, y), score)
                };
                match trial {
                    Ok(plan) => plan,
                    Err(CpuDirectAmbiguity::UninitializedAngle) => {
                        world.undefined_direct_aim.set(true);
                        return Err("CPU direct-ray constructor reported a reconstruction ambiguity; no decision was committed.".into());
                    }
                }
            } else {
                match cached_targeted {
                    Some(None) => None,
                    Some(Some(mut template)) => {
                        let hit = [template.details[6], template.details[7]];
                        template.details[2] = origin[0];
                        template.details[3] = origin[1];
                        template.damage = score(hit, radius, power, false);
                        Some(template)
                    }
                    None => {
                        let plan = if let Some(occ) = occupancy {
                            cpu_targeted_trial(
                                input,
                                targeted_slope,
                                world.lower_limit,
                                targeted_direction,
                                |x, y| occ.occupied(x, y),
                                score,
                            )
                        } else {
                            cpu_targeted_trial(
                                input,
                                targeted_slope,
                                world.lower_limit,
                                targeted_direction,
                                |x, y| world.occupied(x, y),
                                score,
                            )
                        };
                        cached_targeted = Some(plan);
                        plan
                    }
                }
            };
            if let Some(mut plan) = plan {
                plan.details[11] = index as i32;
                retain(&mut best, plan, profile);
            }
        }
    }
    Ok(best)
}

fn melee(
    world: &World<'_, '_>,
    physical: u8,
    descriptor: CpuWeaponDescriptor,
    profile: CpuProfile,
    seed: u32,
    navigation: &CpuNavigation,
) -> Result<Option<CpuPlan>, String> {
    let top = cpu_melee_top(
        descriptor.word(0x78).expect("checked CPU78"),
        world.services.environment().force_y,
    )
    .ok_or("CPU melee predictor has an unsupported gravity input.")?;
    let terrain = world.terrain()?;
    let own_team = (world.slot / 8 + 1) as u8;
    // 44f110 repeats this candidate/direction order for each enemy registry
    // worm without using the target coordinate and with no RNG draws; since
    // `retain` only replaces strictly better plans, running once whenever at
    // least one enemy exists is bit-identical and avoids O(enemies) work.
    if !world
        .victims
        .iter()
        .any(|victim| victim.owner[0] != own_team)
    {
        return Ok(None);
    }
    let power = descriptor.word(0x6c).expect("checked CPU6c");
    let mut safety_cache: Vec<([i32; 2], i32, i32)> = Vec::new();
    let mut best = None;
    for (index, candidate) in navigation.candidates().iter().enumerate() {
        let origin = candidate.position.map(|v| i32::from(v) << 16);
        if !world.can_occupy(origin)? {
            continue;
        }
        for direction in [-1, 1] {
            let bounds = [
                if direction < 0 { -20 } else { 0 },
                top,
                if direction < 0 { 0 } else { 20 },
                15,
            ];
            let damage = cpu_rectangle_score(
                world.victims.iter().copied(),
                CpuRectangleInput {
                    own_team,
                    focus: world.focus,
                    profile,
                    origin,
                    bounds_pixels: bounds,
                    power,
                    direction,
                    skip_current: true,
                },
                |p, d| {
                    if let Some(&(_, _, value)) = safety_cache
                        .iter()
                        .find(|&&(cached_p, cached_d, _)| cached_p == p && cached_d == d)
                    {
                        return value;
                    }
                    let value = terrain.safety(p.map(|v| v as i16), d as i8);
                    safety_cache.push((p, d, value));
                    value
                },
            );
            if damage.enemy == 0 {
                continue;
            }
            let mut details = [0; 17];
            details[..9].copy_from_slice(&[
                bounds[0],
                bounds[1],
                bounds[2],
                bounds[3],
                0,
                origin[0],
                origin[1],
                direction,
                index as i32,
            ]);
            retain(
                &mut best,
                CpuPlan {
                    owner: (world.slot % 8 + 1) as u8,
                    physical,
                    saved_seed: seed,
                    family: CpuPlanFamily::Melee,
                    damage,
                    details,
                },
                profile,
            );
        }
    }
    Ok(best)
}

///45a590: exactly fifty pairs of low-word draws, not a modern random
///walk.45a440 drops each candidate in8px then1px steps against the same holder.
pub(super) fn teleport(
    world: &World<'_, '_>,
    random: &mut GameRandom,
) -> Result<Option<[i32; 2]>, String> {
    if world.inventory()[32] == 0 {
        return Ok(None);
    }
    let origin = world.actor_position();
    let limit = (world.lower_limit - 64).wrapping_shl(16);
    let terrain = world.terrain()?;
    let mut best: Option<([i32; 2], i32)> = None;
    for _ in 0..CPU_TELEPORT_ATTEMPTS {
        let mut target = [
            (((random.next_u32() & 0xffff) % 1920) as i32) << 16,
            (((random.next_u32() & 0xffff) % 1920) as i32) << 16,
        ];
        if world.footprint_blocked(target)? {
            continue;
        }
        while !world.footprint_blocked([target[0], target[1].wrapping_add(0x80000)])?
            && target[1] < limit
        {
            target[1] = target[1].wrapping_add(0x80000);
        }
        if !world.footprint_blocked([target[0], target[1].wrapping_add(0x80000)])? {
            continue;
        }
        while !world.footprint_blocked([target[0], target[1].wrapping_add(0x10000)])?
            && target[1] < limit
        {
            target[1] = target[1].wrapping_add(0x10000);
        }
        let pixel = target.map(|v| (v >> 16) as i16);
        if terrain
            .safety(pixel, -1)
            .wrapping_add(terrain.safety(pixel, 1))
            > 0x9999
        {
            continue;
        }
        if world
            .nearest(target, 0x6200)
            .is_some_and(|distance| distance < 0x400000)
        {
            continue;
        }
        let distance = origin[0]
            .wrapping_sub(target[0])
            .wrapping_abs()
            .wrapping_add(origin[1].wrapping_sub(target[1]).wrapping_abs());
        if distance < 0x1000000 {
            continue;
        }
        let score = distance.wrapping_sub(target[1].wrapping_mul(40));
        if best.is_none_or(|(_, previous)| score > previous) {
            best = Some((target, score));
        }
    }
    Ok(best.map(|(target, _)| target))
}
