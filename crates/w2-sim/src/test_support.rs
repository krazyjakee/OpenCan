//! Shared synthetic fixtures for in-crate tests; values are not native
//! defaults.
mod trace;

pub(crate) use trace::Trace;

use crate::body_contact::BodyContactParameters;
use crate::control_reconcile::ReconcileWords;
use crate::dry_motion_update::DryMotionWords;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::provider_phase::{ProviderPhaseEntry, ProviderPhaseState};
use crate::terrain::{MaskLayout, MonoMask};
use crate::worm_contact::WormContactWords;
use crate::worm_landing::WormLandingWords;
use crate::worm_movement::{
    MovementCommand, WormControlContext, WormControlWords, WormMovementWords,
};
use crate::worm_state_entry::WormStateEntryWords;

const ONE: i32 = 0x10000;

/// An all-zero provider row.
pub(crate) const ZERO_ROW: ProviderPhaseEntry = ProviderPhaseEntry {
    phase_c: 0,
    resource_8: 0,
    rate_10: 0,
    loop_14: 0,
    divisor_18: 0,
};
pub(crate) const ZERO_RECONCILE: ReconcileWords = ReconcileWords {
    word_188: 0,
    word_1a4: 0,
};
pub(crate) const ZERO_CONTEXT: WormControlContext = WormControlContext {
    input_gate_9d3a: 0,
    boost_1148: 0,
};

/// Unit 16.16 contact scales on every edge.
pub(crate) const UNIT_CONTACT: BodyContactParameters = BodyContactParameters {
    horizontal_scale: 0x10000,
    vertical_scale: 0x10000,
    tangent_scale: 0x10000,
};

/// A single set 1x1 pixel mask.
pub(crate) fn pixel_mask() -> MonoMask<'static> {
    MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap()
}

pub(crate) const fn cmd(actor_slot: usize, tag: u32) -> MovementCommand {
    MovementCommand { actor_slot, tag }
}

/// Opaque provider row shared by the movement state-machine fixtures.
pub(crate) const MOVEMENT_ROW: ProviderPhaseEntry = ProviderPhaseEntry {
    phase_c: 99,
    resource_8: 0x2e,
    rate_10: -123,
    loop_14: u32::MAX,
    divisor_18: -7,
};

/// Distinct opaque words for the movement common/idle/entry/contact fixtures.
pub(crate) fn movement_words(mode: u32) -> WormMovementWords {
    WormMovementWords {
        body: DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 9,
                        word_8c: mode,
                        word_a0: 7,
                        word_104: 0,
                        word_130: 0xdeadbeef,
                        word_134: 0x80000001,
                        word_138: u32::MAX,
                        word_154: 9,
                        word_18c: 17,
                        word_210: 11,
                        word_22c: 0,
                        word_2a0: 0,
                        velocity_y: -0x60000,
                    },
                    position: GroundPosition::new(32 << 16, 33 << 16),
                    velocity_x: -7,
                    angle_d4: u32::MAX,
                    angular_velocity_e0: 99,
                    wake_f4: 33,
                    word_224: 55,
                    word_228: 66,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: 1,
                    vertical_scale: 2,
                    tangent_scale: 3,
                },
                response_word_88: 0xabcdef01,
                contact_velocity: MotionVelocity { x: -3, y: 4 },
                word_19c: 77,
                word_1a0: u32::MAX,
            },
            word_84: 1,
            word_90: 0,
            word_98: -1,
            word_a4: 1,
            word_a8: 2,
            word_7c: 0xe46200,
            word_128: 4,
            word_f8: 0,
            word_fc: 5,
            word_100: 6,
        },
        control: WormControlWords {
            word_94: 0x10000,
            word_13c: 0,
            word_144: 1,
            word_14c: 0xabcdef01,
            word_1cc: 0,
            word_1dc: -1,
            word_1e0: u32::MAX,
            word_1e4: -3,
            word_214: i32::MIN,
            word_218: i32::MAX,
            word_270: 1,
            word_274: 0,
        },
        provider: ProviderPhaseState {
            current: MOVEMENT_ROW,
            pending_tail_1c: 7,
            cursor_20: 3,
            entries: [MOVEMENT_ROW; 16],
        },
    }
}

/// Baseline actor for worm-movement composition and prepared-session tests.
pub(crate) fn worm_words() -> WormMovementWords {
    WormMovementWords {
        body: DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 9,
                        word_8c: 0x65,
                        word_a0: ONE as u32,
                        word_104: 0,
                        word_130: 0,
                        word_134: 2,
                        word_138: 3,
                        word_154: 0x85,
                        word_18c: 0,
                        word_210: 0xdeadbeef,
                        word_22c: 0,
                        word_2a0: 0,
                        velocity_y: 0x222,
                    },
                    position: GroundPosition { x: ONE, y: 4 * ONE },
                    velocity_x: 0x111,
                    angle_d4: 0x12340000,
                    angular_velocity_e0: 0x333,
                    wake_f4: 0x44556677,
                    word_224: 0,
                    word_228: 0,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: ONE,
                    vertical_scale: 0,
                    tangent_scale: ONE,
                },
                response_word_88: 1,
                contact_velocity: MotionVelocity { x: 0, y: 0 },
                word_19c: 7,
                word_1a0: 1,
            },
            word_84: 1,
            word_90: 0,
            word_98: 0xf333,
            word_a4: 0,
            word_a8: ONE,
            word_7c: 0xe46200,
            word_128: 1,
            word_f8: 0,
            word_fc: 0,
            word_100: 0,
        },
        control: WormControlWords {
            word_94: ONE,
            word_13c: 0,
            word_144: 0,
            word_14c: 0,
            word_1cc: 0,
            word_1dc: 0,
            word_1e0: 0,
            word_1e4: ONE,
            word_214: 0,
            word_218: 0,
            word_270: 7,
            word_274: 9,
        },
        provider: ProviderPhaseState {
            current: ProviderPhaseEntry {
                resource_8: 0x25,
                rate_10: ONE,
                loop_14: 1,
                divisor_18: 1,
                ..ZERO_ROW
            },
            pending_tail_1c: 0,
            cursor_20: 0,
            entries: [ZERO_ROW; 16],
        },
    }
}
