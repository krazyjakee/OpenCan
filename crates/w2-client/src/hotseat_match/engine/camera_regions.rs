//!Original4383e0..438472 surviving ordinary projectile camera collector.
//!No body, timer, task, RNG or command is written here.
use w2_sim::ground_step::GroundPosition;
pub(super) mod actor;
pub(super) fn projectile(
    regions: &mut [[u32; 5]; 13],
    bounds: [i32; 3],
    position: GroundPosition,
    wet: bool,
) {
    let [left, right, top] = bounds;
    let group = if wet {
        10
    } else if position.x >= left && position.x <= right && position.y >= top {
        5
    } else {
        8
    };
    point(&mut regions[group], position);
}

///The45caa0 signed min/max fold; caller owns actual visit order and eligibility.
pub(super) fn point(region: &mut [u32; 5], position: GroundPosition) {
    if region[0] == 0 {
        *region = [
            1,
            position.x as u32,
            position.y as u32,
            position.x as u32,
            position.y as u32,
        ];
    } else {
        region[1] = (region[1] as i32).min(position.x) as u32;
        region[2] = (region[2] as i32).min(position.y) as u32;
        region[3] = (region[3] as i32).max(position.x) as u32;
        region[4] = (region[4] as i32).max(position.y) as u32;
    }
}

///418a80 at a real admitted actor callsite. Unknown local session context
///cannot fabricate a controlled subject; uncontrolled branches are independent.
pub(super) fn observe_actor(
    activity: &mut super::placed_host::RegistryActivity,
    configuration: &super::CheckedHotseatSetup,
    slot: usize,
    current: &w2_sim::worm_movement::PreparedControl,
    bounds: [i32; 3],
) {
    let words = current.words();
    let landing = words.body.contact.landing;
    let context = activity.camera_actor_context;
    if words.control.word_13c != 0 && context.is_none() {
        return;
    }
    let context = context.unwrap_or(super::placed_host::ActorCameraViewContext {
        raw_local_kind_9d44: 0,
        raw_replay_a788: 0,
    });
    let team = landing
        .entry
        .word_134
        .checked_sub(1)
        .and_then(|team| usize::try_from(team).ok());
    let Some(team) = team.filter(|team| *team < configuration.teams.len()) else {
        return;
    };
    let team_kind = configuration
        .cpu
        .as_ref()
        .map_or(0, |cpu| cpu.team_bytes[team] as u8);
    debug_assert_eq!(slot / 8, team);
    let input = actor::ActorCameraInput {
        controlled_13c: words.control.word_13c,
        team_kind,
        local_kind_9d44: context.raw_local_kind_9d44,
        replay_a788: context.raw_replay_a788 != 0,
        mode: landing.entry.word_8c,
        active_f0: !crate::hotseat_match::controls::ready(current),
        position: landing.position,
        bounds,
    };
    let group = actor::group(input);
    #[cfg(test)]
    let before = activity.camera_actor[group];
    activity.submit_actor_camera(group, landing.position);
    #[cfg(test)]
    capture::record(input, group, before, activity.camera_actor[group]);
}

#[cfg(test)]
pub(super) mod capture;
