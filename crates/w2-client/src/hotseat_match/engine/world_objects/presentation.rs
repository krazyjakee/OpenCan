//! Readonly458b70/40b08e draw submissions from committed inputs.
use w2_sim::{ground_step::GroundPosition, world_objects::CrateContents};

///The world mine has the independent427070 producer/protection/fuse, while
///its SAME452480 draw branch is shared with a deployed mine. Supplying only
///that pure draw profile admits no weapon, actor action or stock entry.
///The normal compositor supplies the SAME retained common registry rank
///used by principal actors and every other physical family. Resource/body
///selection remains in this sole world producer; no copied body is needed.
pub(in crate::hotseat_match) fn world_render_words_at_rank(
    entry: &super::super::MatchProjectile,
    counter: u32,
    actual_rank: u32,
) -> Result<Option<[i32; 6]>, String> {
    use super::{
        super::placed_explosives::{PlacedBodyProfile, PlacedSettings, placed_render_words},
        WorldObjectState,
    };
    Ok(match entry.world {
        None => None,
        Some(WorldObjectState::BreakupSheep) => Some(
            super::super::animals::animal_presentation(
                &super::anonymous::settings(),
                entry
                    .animal
                    .as_ref()
                    .ok_or("Anonymous world projectile has no animal state.")?,
                &entry.body,
                counter,
            )?
            .render_words(crate::hotseat_match::resources::animal_static_resource)?,
        ),
        Some(WorldObjectState::InitialMine) => {
            let mine = entry
                .mine
                .as_ref()
                .ok_or("The initial mine has no retained mine state.")?;
            let settings = PlacedSettings {
                family: w2_sim::placed_explosives::PlacedFamily::DeployableMine,
                body: PlacedBodyProfile::Mine(mine.profile),
                manual_actions: 0,
                retire_ms: 0,
                shared_fixed_power_percent: None,
            };
            Some(placed_render_words(
                &settings,
                &entry.body,
                Some(mine),
                0,
                actual_rank,
                crate::hotseat_match::resources::placed_static_resource,
            )?)
        }
        Some(WorldObjectState::Crate(state)) => Some(crate_render_words(
            state.into(),
            entry.body.position,
            actual_rank,
        )?),
        Some(WorldObjectState::OilDrum(state)) => Some(oil_drum_render_words(
            state.damage,
            entry.body.position,
            entry.body.wet_word != 0,
            counter,
            actual_rank,
        )?),
    })
}

///Ephemeral view of the retained crate, not another mutable state owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct CrateDrawState {
    pub contents: CrateContents,
    pub mode: u32,
    pub opening: i32,
    pub animation_phase: u32,
}
impl From<w2_sim::world_objects::CrateState> for CrateDrawState {
    fn from(state: w2_sim::world_objects::CrateState) -> Self {
        Self {
            contents: state.contents,
            mode: state.mode,
            opening: state.opening,
            animation_phase: state.animation_phase as u32,
        }
    }
}

pub(in crate::hotseat_match) fn crate_render_words(
    state: CrateDrawState,
    position: GroundPosition,
    physical_rank: u32,
) -> Result<[i32; 6], String> {
    let health = state.contents.selector == 0;
    let mut resource = if health { 449 } else { 446 };
    let phase = match state.mode {
        0x64 => {
            resource += 2;
            0x10000_i32.wrapping_sub(state.opening) as u32
        }
        0x65 => {
            resource += 1;
            state.animation_phase
        }
        0x66 => {
            resource = world_static_resource(resource)?;
            state.animation_phase
        }
        _ => state.animation_phase,
    };
    Ok([
        physical_rank.wrapping_mul(2).wrapping_add(0x90001) as i32,
        position.x,
        position.y,
        0,
        resource as i32,
        (phase & 0xffff) as i32,
    ])
}

pub(in crate::hotseat_match) fn oil_drum_render_words(
    damage: i32,
    position: GroundPosition,
    wet: bool,
    frame_clock: u32,
    physical_rank: u32,
) -> Result<[i32; 6], String> {
    //40a3c0 initializes threshold140=50. Preserve signed wrapped SHL2
    //before division and only the original upper clamp, rather than a percent.
    let stage = (damage.wrapping_shl(2) / 50).min(3);
    let mut resource = 452_u32.wrapping_add(stage as u32);
    if wet {
        resource = world_static_resource(resource)?;
    }
    let phase = (frame_clock.wrapping_shl(16) as i32) / 50;
    Ok([
        physical_rank.wrapping_add(0xd0001) as i32,
        position.x,
        position.y,
        0,
        resource as i32,
        phase,
    ])
}

///Cached complete404130 plus its exact jump/byte tables.44d990/query232
///registers these group2 Water entries as wcrate1/mcrate1/oildrum, respectively.
///High flags are retained; unrelated IDs are not silently aliased.
pub(in crate::hotseat_match) fn world_static_resource(resource: u32) -> Result<u32, String> {
    let low = match resource & 0xffff {
        446 => 532,
        449 => 533,
        452..=455 => 513,
        _ => {
            return Err(format!(
                "No verified static world-object resource for {resource}."
            ));
        }
    };
    Ok((resource & 0xffff0000) | low)
}
