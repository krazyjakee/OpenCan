//! Independent427070 placement, including its30c8 draw before empty-pool exit.
use crate::ground_step::GroundPosition;
use crate::hotseat_match::{PlacementError, PlacementPool};
use crate::placed_explosives::{MineProfile, MineState};
use crate::random::{GameRandomStream, GameRandomStreams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialHazardKind {
    Mine,
    OilDrum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialHazardOptions {
    /// Actual low-byte GAMEc45. Zero consumes no placement or timer draws.
    pub count: u8,
    /// Full stored byte GAMEc44 is interpreted as signed before the branch.
    /// Every negative byte requests one30c8 draw modulo3000, not only255.
    pub delay_byte: u8,
    /// GAMEc46/live9d2e zero is a mine; every nonzero value is an oil drum.
    pub oil_drums: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialHazard {
    pub kind: InitialHazardKind,
    pub position: GroundPosition,
    ///427070 draws the signed/random fuse before choosing either constructor.
    ///Oil drums retain the draw chronology even though they do not use a fuse.
    pub fuse_ms: i32,
}
impl InitialHazard {
    pub const fn mine_profile(self) -> MineProfile {
        MineProfile {
            trigger_radius: 48,
            arming_ms: 0,
            proximity_mask: 0x1600,
            fuse_ms: self.fuse_ms,
            retained_y_bias: 0,
            retained_impulse: 100,
            blast_power: 50,
            retained_variation: 0,
        }
    }
    pub fn mine_state(self) -> Option<MineState> {
        (self.kind == InitialHazardKind::Mine).then(|| MineState::new(self.mine_profile(), 0))
    }
    pub const fn packet(self) -> [u32; 11] {
        [
            0,
            0,
            self.position.x as u32,
            self.position.y as u32,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ]
    }
}

///The caller owns the actual remaining placement pool, shared random streams
///and authoritative registry. A false allocation outcome still consumes the
///key and fuse draw; an error is handled by the surrounding Start transaction.
pub trait InitialHazardHost {
    type Error;
    fn construct_initial(&mut self, hazard: InitialHazard) -> Result<bool, Self::Error>;
}

pub fn spawn_initial_hazards<H: InitialHazardHost>(
    options: InitialHazardOptions,
    pool: &mut PlacementPool,
    random: &mut GameRandomStreams,
    host: &mut H,
) -> Result<u32, H::Error> {
    let mut allocated = 0;
    for _ in 0..options.count {
        let draw = random.next_u32(GameRandomStream::State30c8);
        let key = match pool.take(draw >> 8) {
            Ok(key) => key,
            Err(PlacementError::Empty) => break,
            Err(_) => unreachable!("checked placement pool cannot change its invariants"),
        };
        let fuse_ms = if (options.delay_byte as i8) < 0 {
            (random.next_u32(GameRandomStream::State30c8) % 3000) as i32
        } else {
            i32::from(options.delay_byte) * 1000
        };
        let hazard = InitialHazard {
            kind: if options.oil_drums == 0 {
                InitialHazardKind::Mine
            } else {
                InitialHazardKind::OilDrum
            },
            position: GroundPosition::new((key & 0xffff_0000) as i32, key.wrapping_shl(16) as i32),
            fuse_ms,
        };
        allocated += u32::from(host.construct_initial(hazard)?);
    }
    Ok(allocated)
}
