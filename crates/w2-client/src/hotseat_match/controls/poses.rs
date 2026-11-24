//! Recovered selected, aimed and prefire actor pose projection.

use super::super::{MatchWeapon, PreparedMatchResources};
use super::{animal_aim_resource, inventory};
use w2_sim::hotseat_match::ShotPhase;
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError};

pub(super) fn prefire_pose(
    services: &mut MovementMatchServices<'_, 48>,
    slot: usize,
    resources: &PreparedMatchResources,
    weapon: u32,
    aim: i32,
) -> Result<(), MovementSessionError> {
    let pose = aim_resources(weapon).1;
    if services.actor(slot)?.words().provider.current.resource_8 == pose {
        services.enter_match_pose(slot, 0x69, false, &[])?;
        services.set_match_phase(slot, aim as u32)
    } else {
        services.enter_match_pose(
            slot,
            0x69,
            true,
            &[resources
                .pose(pose, aim as u32)
                .map_err(|_| MovementSessionError::Bounds("weapon prefire sprite"))?],
        )
    }
}

pub(super) fn phase_mode(phase: ShotPhase) -> u32 {
    match phase {
        ShotPhase::Aiming => 0x67,
        ShotPhase::Charging => 0x68,
        ShotPhase::BeforeLaunch => 0x69,
        ShotPhase::AfterLaunch => 0x6a,
        ShotPhase::Finishing => 0x6b,
    }
}

pub(super) fn aim_pose(
    services: &mut MovementMatchServices<'_, 48>,
    slot: usize,
    resources: &PreparedMatchResources,
    weapon: u32,
    draw: bool,
) -> Result<(), MovementSessionError> {
    if weapon == 32 {
        //4238f0 kind4/subkind10 is135.420060 uses non-aimed phase0.
        return services.enter_match_pose(
            slot,
            0x67,
            true,
            &[resources
                .pose(0x135, 0)
                .map_err(|_| MovementSessionError::Bounds("Teleport selected pose135"))?],
        );
    }
    if let Some(action) = inventory::utility_action::UtilityAction::from_physical(weapon) {
        let mut poses = Vec::with_capacity(2);
        if draw {
            poses.push(
                resources
                    .pose(action.draw_resource(), 0)
                    .map_err(|_| MovementSessionError::Bounds("utility draw sprite"))?,
            );
        }
        poses.push(
            resources
                .pose(action.aim_resource(), 0)
                .map_err(|_| MovementSessionError::Bounds("utility selected sprite"))?,
        );
        return services.enter_match_pose(slot, 0x67, true, &poses);
    }
    if weapon == 47 {
        //4238f0 kind4/subkind15 returns decimal100, not0x100.
        return services.enter_match_pose(
            slot,
            0x67,
            true,
            &[resources
                .pose(100, 0)
                .map_err(|_| MovementSessionError::Bounds("Nuclear selected pose100"))?],
        );
    }
    if let Some(id) = w2_sim::terrain_tools::TerrainToolId::from_raw(weapon) {
        let mut poses = Vec::with_capacity(2);
        if draw && id == w2_sim::terrain_tools::TerrainToolId::BlowTorch {
            poses.push(
                resources
                    .pose(0x6a, 0)
                    .map_err(|_| MovementSessionError::Bounds("Torch draw sprite"))?,
            );
        }
        poses.push(
            resources
                .pose(
                    id.aim_resource(),
                    if id == w2_sim::terrain_tools::TerrainToolId::BlowTorch {
                        0x8000
                    } else {
                        0
                    },
                )
                .map_err(|_| MovementSessionError::Bounds("terrain-tool aiming sprite"))?,
        );
        return services.enter_match_pose(slot, 0x67, true, &poses);
    }
    if let Some(id) = w2_sim::melee::MeleeId::from_raw(weapon) {
        let mut poses = Vec::with_capacity(2);
        if draw && let Some(resource) = id.draw_resource() {
            poses.push(
                resources
                    .pose(resource, 0)
                    .map_err(|_| MovementSessionError::Bounds("melee draw sprite"))?,
            );
        }
        poses.push(
            resources
                .pose(id.aim_resource(), 0x8000)
                .map_err(|_| MovementSessionError::Bounds("melee aim sprite"))?,
        );
        return services.enter_match_pose(slot, 0x67, true, &poses);
    }
    if w2_sim::air_strikes::StrikeId::from_physical(weapon).is_some() {
        return services.enter_match_pose(
            slot,
            0x67,
            true,
            &[resources
                .pose(300, 0x8000)
                .map_err(|_| MovementSessionError::Bounds("strike selected pose"))?],
        );
    }
    if let Some(pose) = animal_aim_resource(weapon) {
        return services.enter_match_pose(
            slot,
            0x67,
            true,
            &[resources
                .pose(pose, 0x8000)
                .map_err(|_| MovementSessionError::Bounds("animal selected pose"))?],
        );
    }
    let (link, pose) = aim_resources(weapon);
    let mut poses = Vec::with_capacity(2);
    if draw {
        poses.push(
            resources
                .pose(link, 0)
                .map_err(|_| MovementSessionError::Bounds("weapon draw sprite"))?,
        );
    }
    poses.push(
        resources
            .pose(pose, 0x8000)
            .map_err(|_| MovementSessionError::Bounds("weapon aim sprite"))?,
    );
    services.enter_match_pose(slot, 0x67, true, &poses)
}

/// Original4238f0 kind3/kind7 and420060 link selection, retained independently
/// of the prepared Rust list's indices. Mortar shares the kind3 pose.
pub(super) fn aim_resources(weapon: u32) -> (u32, u32) {
    match weapon {
        1 | 3 => (0x159, 0x15c),
        2 | 4 | 48 => (0x162, 0x165),
        6 => (0xaf, 0xac),
        8 => (0xb8, 0xb5),
        7 | 33 => (0xc1, 0xbe),
        34 => (0xd3, 0xd0),
        17 => (0xd9, 0xd9),
        18 => (0xe5, 0xe5),
        38 => (0xdf, 0xdf),
        37 => (
            super::super::engine::fire_hazards::resources::PETROL_DRAW_POSE,
            super::super::engine::fire_hazards::resources::PETROL_AIM_POSE,
        ),
        9 => (0x186, 0x189),
        10 => (0x195, 0x198),
        11 => (0x17a, 0x17d),
        12 => (0x1a1, 0x1a4),
        _ => (0xa6, 0x8d),
    }
}

pub(super) fn selected_aim(weapon: MatchWeapon, aim: i32) -> i32 {
    if let Some(tool) = weapon.terrain_tool {
        tool.behavior
            .id()
            .prepared_aim(aim, tool.behavior.id().raw())
            .expect("checked terrain-tool aim domain")
    } else if let Some(id) = w2_sim::melee::MeleeId::from_raw(weapon.id.value()) {
        id.prepared_aim(aim).expect("checked common aim domain")
    } else {
        w2_sim::homing_weapons::quantized_aim(aim, weapon.id.value() == 3)
    }
}
