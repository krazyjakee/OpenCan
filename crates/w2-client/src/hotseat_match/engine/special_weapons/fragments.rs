use w2_sim::cluster_weapons::{
    ChildConstruction, FragmentHost, Fragmentation, FragmentationOutcome,
};
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::MovementMatchServices;

/// The common explosion visit lends its CURRENT services and existing child
/// constructor. The callback completes constructor failure effects before it
/// returns. No packet/RNG/registry/terrain state is copied to another owner.
struct NormalMingFragments<'a, 'session, F> {
    services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    construct: F,
}

impl<'session, F> FragmentHost for NormalMingFragments<'_, 'session, F>
where
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<ChildConstruction, String>,
{
    type Error = String;
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, String>,
    ) -> Result<R, String> {
        self.services.with_random(consume)
    }
    fn construct_child(&mut self, packet: [u32; 11]) -> Result<ChildConstruction, String> {
        (self.construct)(self.services, packet)
    }
}

/// Invoke after the actual primary blast has already mutated the staged world.
/// Shared436bb0 enforces secondary non-recursion and exact draw/constructor
/// interleaving. An error rejects the containing normal tick transaction.
pub(in crate::hotseat_match::engine) fn emit_ming_fragments<'session, F>(
    services: &mut MovementMatchServices<'session, MATCH_WORMS>,
    fragmentation: Fragmentation,
    packet: [u32; 11],
    impact: GroundPosition,
    incoming: MotionVelocity,
    construct: F,
) -> Result<FragmentationOutcome, String>
where
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<ChildConstruction, String>,
{
    fragmentation.emit(
        packet,
        impact,
        incoming,
        &mut NormalMingFragments {
            services,
            construct,
        },
    )
}
