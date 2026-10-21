//! 437cc0/3eb calls 436660 for dry common projectiles after their body draw.
//! The indicator borrows committed positions and the physical registry rank.
use super::*;
use w2_sim::{
    hotseat_match::{normalize_vector, vector_phase},
    motion_step::MotionVelocity,
};

pub(super) fn append(
    core: &MatchCore,
    identity: RegistryEntity,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    let RegistryEntity::Projectile { slot, order } = identity else {
        return Ok(());
    };
    let entry = core
        .projectiles()
        .get(usize::from(slot))
        .and_then(Option::as_ref)
        .filter(|entry| entry.order == order)
        .ok_or("The projectile indicator has a stale task identity.")?;
    // These have their own event recipients, not the 435b40 common body.
    if entry.world.is_some()
        || entry.mine.is_some()
        || entry.flame.is_some()
        || entry.fire_spark.is_some()
        || entry.dragon_ball.is_some()
        || entry.common_debris.is_some()
        || entry.strike_carrier.is_some()
        || entry.body.wet_word != 0
    {
        return Ok(());
    }
    let bounds = EnvironmentScene::world_bounds(core);
    if inside(entry.body.position, bounds) {
        return Ok(());
    }
    let rank = core
        .common_registry()
        .rank(identity)
        .ok_or("The projectile indicator has no physical registry rank.")?;
    let team = entry.packet[0]; // 435b40 copies packet[0] to the same 168 cell.
    if team > core.configuration.teams.len() as u32 {
        return Err("The projectile indicator has an invalid owning team.".into());
    }
    packets(
        entry.body.position,
        entry.body.velocity,
        team,
        rank,
        bounds,
        |order, draw| {
            submissions.push(Submission {
                owner: Some(identity),
                order,
                draw,
            });
        },
    )
}

fn inside(position: GroundPosition, [left, right, top]: [i32; 3]) -> bool {
    position.x >= left && position.x <= right && position.y >= top
}

fn packets(
    position: GroundPosition,
    velocity: MotionVelocity,
    team: u32,
    rank: u32,
    [left, right, top]: [i32; 3],
    mut emit: impl FnMut(u32, Draw),
) -> Result<(), String> {
    let indicator = GroundPosition {
        x: position
            .x
            .max(left.wrapping_add(48 << 16))
            .min(right.wrapping_sub(48 << 16)),
        y: position.y.max(top.wrapping_add(48 << 16)),
    };
    if team != 0 {
        let phase = vector_phase(velocity.x, velocity.y.wrapping_neg())
            .map(|phase| 0x8000_i32.wrapping_sub(i32::from(phase)) as u32)
            .ok_or("Original stationary owned-projectile off-world arrow is undefined.")?;
        emit(
            0x50001_u32.wrapping_add(rank.wrapping_mul(4)),
            Draw::Sprite {
                position: indicator,
                resource: 0x267_u32.wrapping_add(team),
                phase,
            },
        );
    }
    let distance = normalize_vector(MotionVelocity::new(
        position.x.wrapping_sub(indicator.x),
        position.y.wrapping_sub(indicator.y),
    ))
    .map_or(0, |vector| (vector.magnitude as i32 >> 16) / 10);
    let direction =
        normalize_vector(velocity).map_or(MotionVelocity { x: 0, y: 0 }, |v| v.direction);
    emit(
        0xb0000_u32.wrapping_add(rank.wrapping_mul(4)),
        Draw::Text {
            position: GroundPosition::new(
                indicator.x.wrapping_sub(direction.x.wrapping_mul(32)),
                indicator.y.wrapping_sub(direction.y.wrapping_mul(32)),
            ),
            selector: 15,
            bytes: distance.to_string().into_bytes(),
        },
    );
    Ok(())
}
