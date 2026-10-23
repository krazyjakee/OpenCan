//! Consuming adapter inside the normal owner's one accepted transaction.
//! The host lends existing actor/registry/terrain/request/RNG services. This
//! child advances no clock, provider prefix, collision physics or second tick.

use super::super::melee_host::NormalMeleeContext;
use super::{
    ActorVisit, MeleeActorView, enter_actor, fire_instant, visit_actor, visit_dragon_ball,
};
use w2_sim::melee::{
    ContactCandidate, ContactHit, DragonBallTask, MeleeContacts, MeleeControl, MeleeId, MeleePhase,
    MeleeProfile, MeleeTrail,
};

mod adapter;
mod control;

pub(in crate::hotseat_match::engine) use control::{
    normal_actor_control, normal_airborne_kamikaze, normal_task_visit,
};

/// ROOT invokes this after the one physical actor prefix and runs its common
/// suffix only when permitted. `finished` is a transition, not a repeated
/// completion signal; the host owns signed descriptor58 and turn settlement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct MeleeControlOutcome {
    pub finished: bool,
    pub continues_suffix: bool,
}

impl MeleeControlOutcome {
    const CONTINUING: Self = Self {
        finished: false,
        continues_suffix: true,
    };
}
