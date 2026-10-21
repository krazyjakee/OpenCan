//! Read-only actor camera decisions from418a80 and41d3c0.
//!
//! The caller supplies values at the actual admitted actor visit. In particular,
//! this module neither creates nor consumes the early camera refresh word30c.

use w2_sim::ground_step::GroundPosition;

/// Actual418a80 inputs, borrowed from their existing staged owners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct ActorCameraInput {
    /// Raw actor13c: every nonzero word takes the controlled branch.
    pub controlled_13c: u32,
    /// Raw shared9448 byte for this actor's team, including negative CPU bytes.
    pub team_kind: u8,
    pub local_kind_9d44: u8,
    pub replay_a788: bool,
    /// Current virtual7c output, sampled after any synchronous mode changes.
    pub mode: u32,
    /// Exact virtualf0 output, not provider progress or roster activity.
    pub active_f0: bool,
    /// Current virtual5c outputs, not the separate virtual60 outputs.
    pub position: GroundPosition,
    /// Signed shared9dc0/9dc4/9dc8: inclusive left, right and top.
    pub bounds: [i32; 3],
}

/// Zero-based secondary group for the actual418a80 submission.
/// This does not establish whether the caller reaches that submission.
pub(in crate::hotseat_match::engine) fn group(input: ActorCameraInput) -> usize {
    if input.controlled_13c != 0 {
        return if input.team_kind == input.local_kind_9d44 && !input.replay_a788 {
            1
        } else {
            11
        };
    }
    if input.mode == 0x83 {
        return 9;
    }
    if input.active_f0 {
        return 2;
    }
    let [left, right, top] = input.bounds;
    if input.position.x >= left && input.position.x <= right && input.position.y >= top {
        4
    } else {
        3
    }
}

/// Camera admission at41ac1e, before the main41a9a0 event dispatch.
///
/// The supplied input260 is the actor's actual word at that point. Input
/// handling can change mode/position later, so the caller observes418a80 here
/// rather than deriving this submission from the eventual input result.
pub(in crate::hotseat_match::engine) fn input_admitted(event: u32, input_260: u32) -> bool {
    match event {
        0x3ff | 0x400 | 0x403..=0x406 => true,
        0x401 | 0x402 => input_260 != 0,
        _ => false,
    }
}

/// Actual411 target-setter gates at41b85c..41b883.
///
/// Call only for a delivered411 packet. The native comparison is raw actor138
/// against packet[1]; enclosing team dispatch owns delivery. On admission,
/// the real target owner writes2b0/2b4/2b8/2bc before418a80 at41b8b7. This
/// predicate neither writes those words nor adds another team/phase gate.
pub(in crate::hotseat_match::engine) fn target_admitted(
    controlled_13c: u32,
    word_2a0: u32,
    actor_worm_138: u32,
    packet_worm: u32,
) -> bool {
    actor_worm_138 == packet_worm && controlled_13c != 0 && word_2a0 == 0
}

/// Camera ordering at the late41d3c0 stage, relative to45cce0 activity.
///
/// `NoCamera` says nothing about activity admission or count. Modes68..71
/// still reach their original activity calls. `EarlyReturn` identifies the
/// earlier81/82 death principals, which never reach this late stage at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) enum LateCameraAdmission {
    EarlyReturn,
    NoCamera,
    BeforeActivity,
    AfterActivity,
}

/// Exact41e674/41e688 mode table plus the signed default comparisons.
///
/// This only selects the late camera call. The early30c submission has its
/// own producer and can occur even for an actor taking `EarlyReturn` later.
pub(in crate::hotseat_match::engine) fn late_admission(
    mode: u32,
    active_f0: bool,
) -> LateCameraAdmission {
    use LateCameraAdmission::{AfterActivity, BeforeActivity, EarlyReturn, NoCamera};
    match mode {
        //41daa8..41daba branches before the late mode table.
        0x81 | 0x82 => EarlyReturn,
        //Table targets41e280, bypassing both local camera/activity arms.
        0x65..=0x67 | 0x73 => NoCamera,
        //Table target41e266: testf0, then45cce0, then418a80.
        0x78 | 0x79 | 0x7f | 0x80 => {
            if active_f0 {
                AfterActivity
            } else {
                NoCamera
            }
        }
        //Table target41e243 and all unsigned out-of-table modes share this
        //SIGNED retest. Do not cast the entire mode domain to an unsigned
        //range before these comparisons: negative native words take JL.
        _ => {
            let signed_mode = mode as i32;
            if signed_mode < 0x68 || (signed_mode > 0x71 && signed_mode != 0x73) {
                BeforeActivity
            } else {
                NoCamera
            }
        }
    }
}
