//! Recovered original CPU task rules.
//!
//! Planning borrows the same world as the match. The local random word is a
//! retained task cell initialized from the shared `1138` word without a draw;
//! it does not replace the shared stream on branches that consume that stream.

mod aim;
mod candidate;
mod descriptor;
mod execution;
mod families;
mod navigation;
mod output;
mod path;
mod plan;
mod policy;
mod profile;
mod scoring;
mod search;
mod shot;
mod task;
mod terrain;
mod weapons;

pub use aim::{AimPreparation, CpuAim};
pub use candidate::{
    CpuMovementEntity, CpuMovementInput, cpu_movement_score, select_cpu_candidate,
};
pub use descriptor::{CPU_DESCRIPTOR_OFFSETS, CpuBallisticContext, CpuWeaponDescriptor};
pub use execution::{
    CPU_DECIDING_DELAY, CPU_PHASE_DELAY, CPU_THINKING_DELAY, CpuActorObservation, CpuExecution,
    CpuPhase, CpuVisit,
};
pub use families::{
    CpuDirectAmbiguity, CpuFamilyInput, cpu_direct_trial, cpu_melee_top, cpu_placed_trial,
    cpu_targeted_trial,
};
pub use navigation::{CpuNavigation, CpuNavigationWorld, NavigationCandidate, NavigationPoint};
pub use output::{CpuAction, CpuPacket, CpuPackets};
pub use path::{CpuPathError, CpuPathFollower, CpuPathState, CpuPathVisit};
pub use plan::{CpuPlan, CpuPlanFamily};
pub use profile::{CpuProfile, CpuTeamMemory};
pub use scoring::{
    CpuBlastInput, CpuBlastVictim, CpuDamageScore, CpuRectangleInput, cpu_blast_score,
    cpu_rectangle_score, cpu_trial_score,
};
pub use search::{
    CpuBallisticChoice, CpuBallisticSearch, CpuShotSearchWorld, search_ballistic_weapon,
};
pub use shot::{CpuShotInput, CpuShotTrial, cpu_shot_trial};
pub use task::{CpuTask, CpuTaskActor, CpuTaskContext, CpuTaskError, CpuTaskOutput, CpuTaskWorld};
pub use terrain::{CpuTerrain, CpuTerrainStep};
pub use weapons::CpuWeaponPool;

pub use policy::{
    CPU_ACTIVE_TRAILS, CPU_GROUP_ATTEMPTS, CPU_NAVIGATION_CANDIDATES, CPU_PATH_BYTES,
    CPU_TELEPORT_ATTEMPTS, CPU_VISITED_POINTS, CpuSearchPolicy,
};
