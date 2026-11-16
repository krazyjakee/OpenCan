use super::super::placed_host::MineWorld;
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    fire_hazards::FireParticle,
    ground_step::GroundPosition,
    hotseat_match::{
        BallisticBody, BallisticError, BallisticReport, ProjectileContacts, ProjectileForces,
    },
    placed_explosives::{
        MineDudDeck, MineEnvironment, MineEvent, MineHost, MineState, mine_proximity,
    },
    random::GameRandomStreams,
    worm_movement::MovementMatchServices,
};

///The body and MineState belong to the same ordered normal physical entry.
///The one shared deck and existing movement RNG are lent for this visit only.
pub(in crate::hotseat_match::engine) struct NormalMineContext<'a, 'session, 'world> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub body: &'a mut BallisticBody,
    pub deck: &'a mut MineDudDeck,
    pub world: &'a mut MineWorld<'world>,
    pub source: u32,
    pub friction_byte: u8,
    pub deletion_boundary: i32,
    pub duds_enabled: bool,
}

impl MineHost for NormalMineContext<'_, '_, '_> {
    type Error = String;
    fn proximity(&mut self, radius: i32, mask: u32) -> Result<bool, String> {
        let origin = self.body.position;
        let mut cursor = 0;
        mine_proximity(origin, radius, mask, || {
            self.world.next_candidate(self.services, &mut cursor)
        })
        .map(|hit| hit.is_some())
    }
    fn dud_ticket(&mut self) -> Result<u32, String> {
        let deck = &mut *self.deck;
        self.services
            .with_random(|random| Ok::<_, String>(deck.draw(random)))
    }
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, String>,
    ) -> Result<R, String> {
        self.services.with_random(consume)
    }
    fn finish_arming(&mut self) {
        let friction = (i32::from(self.friction_byte) << 16) / 100;
        self.world.coefficient_94(self.body, friction);
        self.world.setter_58(self.body, 1);
    }
    fn physically_active(&self) -> bool {
        self.world.physically_active_f0(self.body)
    }
    fn refresh_physical_order(&mut self, wet: bool) {
        self.world.refresh_physical_order(self.source, wet);
    }
    fn set_collision_mask(&mut self, mask: u32) {
        self.body.collision_mask = mask;
    }
    fn request_turn_busy(&mut self) {
        self.world.request_turn_busy_45bf10();
    }
    fn sound(&mut self, words: [u32; 5]) -> Result<(), String> {
        self.world.sound(self.source, words)
    }
    fn particle(&mut self, particle: FireParticle) -> Result<(), String> {
        self.world.spark(self.services, particle)
    }
    fn blast(
        &mut self,
        position: GroundPosition,
        power: i32,
        impulse_percent: i32,
    ) -> Result<(), String> {
        self.world
            .blast(self.services, self.source, position, power, impulse_percent)
    }
}

///The mine's ONE ordinary physics visit. Only its selected contact response
///differs:88 is read from this same registry entry's family state. No shared
///437cc0 event, private RNG, second sweep or extra event visit runs here.
pub(in crate::hotseat_match::engine) fn normal_mine_physics<
    C: ProjectileContacts<Error = String>,
>(
    body: &mut BallisticBody,
    state: &MineState,
    forces: ProjectileForces,
    contacts: &mut C,
    mut replace_sound: impl FnMut([u32; 4]) -> Result<(), String>,
) -> Result<BallisticReport, BallisticError<String>> {
    body.advance_physics_with_contact(forces, contacts, |body, contacts, hit, edge| {
        //452320: virtual48 MineImpact49 at the contact velocity, then414600.
        replace_sound(super::super::world_objects::contact_sound(
            0x49,
            body.velocity,
        ))?;
        body.base_contact_with_position(hit, edge, state.response_88, contacts)
            .string_err()?;
        Ok(true)
    })
}

///Replace the mine's event branch after the ONE shared physical-body visit.
///Do not also call437cc0 or add a shared427 lifetime pending count. Current
///arming/triggered/physical activity decides busy/order through this event.
pub(in crate::hotseat_match::engine) fn normal_mine_event(
    context: &mut NormalMineContext<'_, '_, '_>,
    state: &mut MineState,
) -> Result<MineEvent, String> {
    let observation = MineEnvironment {
        position: context.body.position,
        velocity: context.body.velocity,
        wet: context.world.wet_f4(context.body),
        touching: context.world.touching_e8(context.body),
        detonation_requested: context.body.detonation_requested,
        registry_counter: context.services.accepted_counter(),
        deletion_boundary: context.deletion_boundary,
        duds_enabled: context.duds_enabled,
    };
    let result = state.advance_event(observation, context)?;
    context.body.removed = state.removed;
    Ok(result)
}
