use super::{StrikePayload, StrikeSettings};
use w2_sim::air_strikes::{CarrierHost, CarrierState, CarrierVisit, payload_packet};
use w2_sim::cluster_weapons::{ChildConstruction, FragmentHost};
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::MovementMatchServices;

/// Borrow the actual transaction and its constructor/journal capabilities.
/// The construct callback is bound to this carrier's checked payload, performs
/// the shared constructor immediately, and refreshes the SAME staged terrain.
/// No child packets are accumulated by this adapter.
pub(in crate::hotseat_match::engine) struct NormalStrikeWorld<'a, 'session, C, E, F, A> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub construct: C,
    pub effect: E,
    pub focus: F,
    pub activity: A,
}

impl<'session, C, E, F, A> FragmentHost for NormalStrikeWorld<'_, 'session, C, E, F, A>
where
    C: FnMut(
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

/// The retained state is the existing class14 registry entry. Profiles are
/// immutable checked match configuration; only state belongs in the replay.
pub(in crate::hotseat_match::engine) struct NormalStrikeCarrier<'a> {
    pub settings: &'a StrikeSettings,
    pub state: &'a mut CarrierState,
}

struct PayloadHost<'a, 'profile, W> {
    settings: &'profile StrikeSettings,
    world: &'a mut W,
}

/// Extra outputs are explicit borrowed common services, separate from the
/// payload allocation capability used by the57/59 owning constructors.
pub(in crate::hotseat_match::engine) trait StrikeTaskWorld:
    FragmentHost<Error = String>
{
    fn effect(&mut self, words: [u32; 5]) -> Result<(), String>;
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), String>;
    fn activity(&mut self) -> Result<(), String>;
}

impl<'session, C, E, F, A> StrikeTaskWorld for NormalStrikeWorld<'_, 'session, C, E, F, A>
where
    C: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        [u32; 11],
    ) -> Result<ChildConstruction, String>,
    E: FnMut(&mut MovementMatchServices<'session, MATCH_WORMS>, [u32; 5]) -> Result<(), String>,
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        u32,
        GroundPosition,
    ) -> Result<(), String>,
    A: FnMut(&mut MovementMatchServices<'session, MATCH_WORMS>) -> Result<(), String>,
{
    fn effect(&mut self, words: [u32; 5]) -> Result<(), String> {
        (self.effect)(self.services, words)
    }
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), String> {
        (self.focus)(self.services, kind, position)
    }
    fn activity(&mut self) -> Result<(), String> {
        (self.activity)(self.services)
    }
}

impl<W: StrikeTaskWorld> CarrierHost for PayloadHost<'_, '_, W> {
    type Error = String;
    fn emit_payload(
        &mut self,
        parent: [u32; 11],
        position: GroundPosition,
        horizontal_percent: i32,
    ) -> Result<(), String> {
        match self.settings.payload {
            //Consume the actual57 producer, including its packet8==0 and
            //absence of preallocation RNG, rather than a walking Sheep alias.
            StrikePayload::Sheep(profile) => {
                profile.emit_from_carrier(parent, position, horizontal_percent, self.world)?;
            }
            StrikePayload::Ordinary(_) | StrikePayload::Special(_) => {
                self.world
                    .construct_child(payload_packet(parent, position, horizontal_percent))?;
            }
        }
        Ok(())
    }
    fn cue(
        &mut self,
        effect: u32,
        kind: u32,
        scale: u32,
        frequency: u32,
        trailing: u32,
    ) -> Result<(), String> {
        self.world
            .effect([effect, kind, scale, frequency, trailing])
    }
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), String> {
        self.world.focus(kind, position)
    }
    fn activity(&mut self) -> Result<(), String> {
        self.world.activity()
    }
}

impl NormalStrikeCarrier<'_> {
    pub fn construct<W: StrikeTaskWorld>(&mut self, world: &mut W) -> Result<CarrierVisit, String> {
        self.state.construct(
            self.settings.carrier,
            &mut PayloadHost {
                settings: self.settings,
                world,
            },
        )
    }
    pub fn advance<W: StrikeTaskWorld>(&mut self, world: &mut W) -> Result<CarrierVisit, String> {
        self.state.advance(
            self.settings.carrier,
            &mut PayloadHost {
                settings: self.settings,
                world,
            },
        )
    }
}
