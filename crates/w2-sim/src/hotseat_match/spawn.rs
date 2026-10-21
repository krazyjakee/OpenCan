//! Ordinary two-to-six-human-team spawn projection from417ea0/4194f0/41fe40.

use super::roster::MATCH_WORMS;
use super::{MatchWorm, Roster};

#[cfg(test)]
mod tests;
use crate::TickIndex;
use crate::body_contact::BodyContactParameters;
use crate::control_reconcile::ReconcileWords;
use crate::dry_motion_update::DryMotionWords;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::movement_common::CommonControlWords;
use crate::provider_phase::{ProviderPhaseEntry, ProviderPhaseState, provider_phase_enqueue};
use crate::random::GameRandomStreams;
use crate::worm_contact::WormContactWords;
use crate::worm_landing::WormLandingWords;
use crate::worm_movement::{
    MovementEnvironment, MovementHealth, MovementResources, MovementTerrain, MovementTerrainBody,
    PreparedControl, PreparedMovement, PreparedMovementSession, WormControlContext,
    WormControlWords, WormMovementWords,
};
use crate::worm_state_entry::WormStateEntryWords;

#[derive(Clone, Copy, Debug)]
pub struct SpawnProfile {
    pub resources: MovementResources,
    pub friction_byte: u8,
    pub environment: MovementEnvironment,
    pub control: WormControlContext,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnError {
    InvalidProfile,
    BlockedPlacement(usize),
    Terrain,
    Resource,
    Session,
}

/// Placement draws have already run in original team/worm order. Settle each
/// explicit key downward one pixel at a time, committing only clear positions.
/// The selected normal landscape profile has no overlapping initial worms;
/// reject a blocked initial key instead of installing the base body's sentinel.
pub fn initialize_movement(
    roster: &Roster,
    random: GameRandomStreams,
    terrain: MovementTerrain<'_>,
    profile: SpawnProfile,
) -> Result<PreparedMovementSession<MATCH_WORMS>, SpawnError> {
    if profile.environment.waterline != 696 {
        return Err(SpawnError::InvalidProfile);
    }
    let mut actors = [None; MATCH_WORMS];
    for (slot, worm) in roster.worms().iter().enumerate() {
        let Some(worm) = worm else { continue };
        let mut position = worm.position;
        if terrain.contact(position).map_err(|_| SpawnError::Terrain)? {
            return Err(SpawnError::BlockedPlacement(slot));
        }
        let mut candidate = position;
        while candidate.y >> 16 < profile.environment.waterline {
            if terrain
                .contact(candidate)
                .map_err(|_| SpawnError::Terrain)?
            {
                break;
            }
            position = candidate;
            candidate.y = candidate.y.wrapping_add(65536);
        }
        actors[slot] = Some(actor(*worm, position, profile)?);
    }
    PreparedMovementSession::new(
        actors,
        random,
        TickIndex(0),
        0,
        0,
        MovementTerrainBody {
            category: 18,
            class_word_50: 18,
            velocity: MotionVelocity { x: 0, y: 0 },
        },
        profile.environment,
    )
    .map_err(|_| SpawnError::Session)
}

fn actor(
    worm: MatchWorm,
    position: GroundPosition,
    profile: SpawnProfile,
) -> Result<PreparedControl, SpawnError> {
    let zero = ProviderPhaseEntry {
        resource_8: 0,
        phase_c: 0,
        rate_10: 0,
        loop_14: 0,
        divisor_18: 0,
    };
    let mut provider = ProviderPhaseState {
        current: zero,
        pending_tail_1c: 0,
        cursor_20: 0,
        entries: [zero; 16],
    };
    // Human team gate415dd0 is zero. 41fe40 chooses breath2 only below30HP.
    let initial = if worm.health < 30 { 0x2b } else { 0x28 };
    let metadata = profile
        .resources
        .lookup(initial)
        .map_err(|_| SpawnError::Resource)?;
    provider_phase_enqueue(&mut provider, metadata).map_err(|_| SpawnError::Resource)?;
    let words = WormMovementWords {
        body: DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 9,
                        word_8c: 0x65,
                        word_a0: 65536,
                        word_104: 0,
                        word_130: 0,
                        word_134: u32::from(worm.team),
                        word_138: u32::from(worm.worm),
                        word_154: 0,
                        word_18c: 1,
                        word_210: 0,
                        word_22c: 0,
                        word_2a0: 0,
                        velocity_y: 0,
                    },
                    position,
                    velocity_x: 0,
                    angle_d4: 0,
                    angular_velocity_e0: 0,
                    wake_f4: 0,
                    word_224: 0,
                    word_228: 0,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: 0x9999,
                    vertical_scale: 0,
                    tangent_scale: i32::from(profile.friction_byte) * 65536 / 100,
                },
                response_word_88: 1,
                contact_velocity: MotionVelocity { x: 0, y: 0 },
                word_19c: 0,
                word_1a0: worm.facing as u32,
            },
            word_84: 1,
            word_90: 0,
            word_98: 0x10_0000,
            word_a4: 0,
            word_a8: 65536,
            word_7c: 0xe46200,
            word_128: 1,
            word_f8: 0,
            word_fc: 0,
            word_100: 0,
        },
        control: WormControlWords {
            word_94: 65536,
            word_13c: 0,
            word_144: 0,
            word_14c: 0,
            word_1cc: 0,
            word_1dc: 0,
            word_1e0: 0,
            word_1e4: position.x,
            word_214: 0,
            word_218: 0,
            word_270: 1,
            word_274: 0,
        },
        provider,
    };
    Ok(PreparedControl::new(
        PreparedMovement::new(
            words,
            profile.resources,
            profile.control,
            profile.environment.context,
            0,
            0,
        ),
        CommonControlWords {
            word_1a8: 0,
            word_1ac: 0,
            word_1c4: 0,
            word_1c8: 0,
            word_1d0: 0,
        },
        ReconcileWords {
            word_188: 0,
            word_1a4: 0,
        },
    )
    .with_health(MovementHealth {
        current: worm.health,
        pending: worm.pending_damage,
        word_178: 0,
        word_17c: 0,
        word_190: 0,
        word_1fc: 0,
        word_200: 0,
        context_1150: 0,
        context_1154: 0,
    }))
}
