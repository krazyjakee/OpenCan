//! Independent world constructors over the shared physical body. These do
//!not introduce projectile fuses, a second sweep, or weapon-derived aliases.
use super::{InitialHazard, InitialHazardKind};
use crate::{
    ground_step::GroundPosition,
    hotseat_match::{BallisticBody, BallisticProfile},
    placed_explosives::{MineBodyInit, mine_body},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldPhysicalInit {
    pub body: BallisticBody,
    pub category: u8,
    pub footprint_selector: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldBodyError<E> {
    Query(E),
    PositionOverflow,
}
impl<E> From<E> for WorldBodyError<E> {
    fn from(error: E) -> Self {
        Self::Query(error)
    }
}
impl<E: core::fmt::Display> core::fmt::Display for WorldBodyError<E> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Query(error) => write!(f, "World-object construction query failed: {error}"),
            Self::PositionOverflow => {
                f.write_str("World-object ground search exceeds signed coordinates.")
            }
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for WorldBodyError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Query(error) => Some(error),
            Self::PositionOverflow => None,
        }
    }
}

///Queries borrow the authoritative masks/registry at the constructor visit.
///The mine's final angle is the414810/42c750 composition at the FINAL probe,
///not an approximate angle of the last committed clear position.
pub trait WorldConstructionGeometry {
    type Error;
    fn blocked(&mut self, position: GroundPosition, mask: u32) -> Result<bool, Self::Error>;
    fn ground_slope(
        &mut self,
        position: GroundPosition,
        search_limit: i32,
    ) -> Result<Option<i32>, Self::Error>;
}

///4580f0: initial terrain-only query, then retained444600 mask. Mode entry,
///registry rank, activity and falling cue are separate ordered constructor
///effects, performed by the normal world adapter before returning success.
pub fn crate_body<E>(
    position: GroundPosition,
    friction: u8,
    mut blocked: impl FnMut(GroundPosition, u32) -> Result<bool, E>,
) -> Result<WorldPhysicalInit, E> {
    let clear = !blocked(position, 0x40000)?;
    Ok(solid_body(position, friction, clear, 14, 4))
}

///40a3c0 seeks from the requested Y itself, even if its initial terrain-only
///query was blocked. Later probes use444600. A blocked origin is not allocation
///failure, and a later clear full-mask position can replace the base pose.
pub fn oil_drum_body<H: WorldConstructionGeometry>(
    position: GroundPosition,
    friction: u8,
    waterline: i32,
    host: &mut H,
) -> Result<WorldPhysicalInit, WorldBodyError<H::Error>> {
    let clear = !host.blocked(position, 0x40000)?;
    let mut init = solid_body(position, friction, clear, 23, 6);
    let mut probe = position;
    while probe.y >> 16 < waterline {
        if host.blocked(probe, 0x444600)? {
            break;
        }
        init.body.position = probe;
        init.body.sleeping = 0;
        probe.y = probe
            .y
            .checked_add(65536)
            .ok_or(WorldBodyError::PositionOverflow)?;
    }
    Ok(init)
}

///427070 passes independent451cb0 seek1/protection0. Reuse the deployable
///mine's PROVED body initialization, then add only its distinct ground search.
///The first probe is requestedY+one pixel; its final blocked/waterline probe
///is passed unchanged to the angle query with search limit4.
pub fn initial_mine_body<H: WorldConstructionGeometry>(
    hazard: InitialHazard,
    friction: u8,
    waterline: i32,
    host: &mut H,
) -> Result<MineBodyInit, WorldBodyError<H::Error>> {
    debug_assert_eq!(hazard.kind, InitialHazardKind::Mine);
    let clear = !host.blocked(hazard.position, 0x40000)?;
    let mut init = mine_body(hazard.mine_profile(), hazard.packet(), friction, clear);
    let mut probe = GroundPosition {
        x: hazard.position.x,
        y: hazard
            .position
            .y
            .checked_add(65536)
            .ok_or(WorldBodyError::PositionOverflow)?,
    };
    while probe.y >> 16 < waterline {
        if host.blocked(probe, 0xe44200)? {
            break;
        }
        init.body.position = probe;
        init.body.sleeping = 0;
        probe.y = probe
            .y
            .checked_add(65536)
            .ok_or(WorldBodyError::PositionOverflow)?;
    }
    if let Some(slope) = host.ground_slope(probe, 4)? {
        init.body.angular_phase = i32::from(slope_phase(slope));
    }
    Ok(init)
}

///42c750 is atan(signed16.16 slope), the same accepted42c710 vector phase
///with positive unit Y. Its original binary64 coefficients are shared with
///the retained vector helper; reuse its numeric implementation unchanged.
pub fn slope_phase(slope: i32) -> u16 {
    crate::hotseat_match::vector_phase(slope, 65536)
        .expect("positive unit Y always defines a direction")
}

fn solid_body(
    position: GroundPosition,
    friction: u8,
    clear: bool,
    category: u8,
    footprint_selector: u32,
) -> WorldPhysicalInit {
    let profile = BallisticProfile {
        force_velocity_percent: 100,
        force_wind_percent: 0,
        force_random_percent: 0,
        force_gravity_percent: 100,
        bounce_percent: 0,
        friction_percent: 0,
        collision_mask: 0x444600,
        impact_detonation_mask: 0,
        primary_fuse_ms: 0,
        secondary_fuse_ms: 0,
        late_fuse_notice: false,
    };
    let packet = [
        0,
        0,
        position.x as u32,
        position.y as u32,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    //Base4138d0 supplies mode0; this is not435b40 contact-mode3.
    let mut body = BallisticBody::new_with_mode(packet, profile, friction, 0);
    if !clear {
        body.position = GroundPosition::new(0, -0x4000000);
    }
    body.motion.contact_b4 = 0;
    body.motion.contact_b8 = 0x8000;
    body.motion.force_a4 = 0;
    WorldPhysicalInit {
        body,
        category,
        footprint_selector,
    }
}
