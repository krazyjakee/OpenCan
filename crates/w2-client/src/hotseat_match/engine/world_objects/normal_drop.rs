//! Turn/forced crate production inside the existing match transaction.
//! Position queries and synchronous construction borrow the current registry;
//! all draws and team-health observations use its actual movement services.
use super::CrateCatalog;
use super::normal_registration::Registration;
use crate::hotseat_match::CheckedHotseatSetup;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::MAX_TEAMS;
use w2_sim::{
    ground_step::GroundPosition,
    hotseat_match::Roster,
    random::GameRandomStream,
    world_objects::{
        CrateCandidateError, CrateCandidateInputs, CrateCandidates, CrateChoice, CrateContents,
        CrateDropContext, CrateDropHost, CrateDropOutcome, CrateDropSettings, CrateDropState,
        ForcedCrateHost, ForcedCrateState, advance_forced_crates, drop_turn_crate,
    },
    worm_movement::MovementMatchServices,
};

///The controller supplies only its priority phase. The physical classifier
///comes from the recovered403bc0 switch, never from a guessed special flag.
pub(in crate::hotseat_match::engine) struct CratePriority {
    pub phase: bool,
}

pub(in crate::hotseat_match::engine) struct NormalCrateContext<'a, 'session, 'world> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub configuration: &'a CheckedHotseatSetup,
    ///Immutable GAME team inventory bytes used by43bf10 at945b+team*108.
    ///These are not the separately retained, mutable415540/415cc0 DWORDs.
    pub initial_stock: &'a [[u8; 49]; MAX_TEAMS],
    pub catalog: &'a CrateCatalog,
    pub terrain_scalar: u32,
    pub priority: CratePriority,
    pub world: &'a mut Registration<'world>,
}

///Consume the exact accepted GAME inventory prepared by the normal factory.
///OPT22 is applied once there: its retained merge supplies both live starting
///ammunition and43bf10's immutable candidate bytes. Recomputing Setup effects
///here could observe a different draft/baseline than the accepted match.
///The original scheduler has no second stockpile frequency multiplier.
pub(super) fn initial_candidate_stock(
    configuration: &CheckedHotseatSetup,
) -> [[u8; 49]; MAX_TEAMS] {
    core::array::from_fn(|team| {
        if configuration.roster.counts[team] == 0 {
            [0; 49]
        } else {
            configuration.initial_inventories[team]
        }
    })
}

impl CrateDropHost for NormalCrateContext<'_, '_, '_> {
    type Error = String;
    fn draw_1138(&mut self) -> Result<u32, String> {
        self.services
            .with_random(|random| Ok(random.next_u32(GameRandomStream::State1138)))
    }
    fn registered_teams(&self) -> u32 {
        self.configuration
            .roster
            .counts
            .iter()
            .take_while(|count| **count != 0)
            .count() as u32
    }
    fn team_health(&self, team: u32) -> i32 {
        //No cached roster is retained across a constructor/health callback.
        Roster::observe(self.services.actors(), self.configuration.roster.counts)
            .team_health(team as u8)
    }
    fn assisted_position(&mut self, team: u32) -> Result<Option<GroundPosition>, String> {
        self.world.assisted_position(self.services, team)
    }
    fn random_position(&mut self) -> Result<Option<GroundPosition>, String> {
        self.world.random_position(self.services, false)
    }
    fn ordinary_candidates(&self, team: u32) -> Result<CrateCandidates, CrateCandidateError> {
        //Registered-team admission is checked before this adapter. Do not
        //silently use team1's ammunition for an invalid controller identity.
        let Some(team) = team.checked_sub(1).filter(|team| {
            self.configuration
                .roster
                .counts
                .get(*team as usize)
                .is_some_and(|count| *count != 0)
        }) else {
            return Err(CrateCandidateError::InvalidTeam(team));
        };
        CrateCandidates::ordinary(CrateCandidateInputs {
            inventory: &self.initial_stock[team as usize],
            weights: &self.catalog.weights,
            priority_flags: &w2_sim::world_objects::CRATE_PRIORITY_FLAGS,
            priority_phase: self.priority.phase,
        })
    }
    fn special_candidates(&self) -> CrateCandidates {
        self.catalog.special_candidates(self.terrain_scalar)
    }
    fn is_special(&self, selector: i32) -> bool {
        w2_sim::special_weapons::is_special_category(selector)
    }
    fn quantity(&self, choice: CrateChoice) -> u32 {
        self.catalog.quantity(choice)
    }
    fn announce_weapon_crate(&mut self, team: u32, selector: i32) -> Result<(), String> {
        self.world
            .announce_weapon_crate(self.services, team, selector)
    }
    fn construct_crate(
        &mut self,
        position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Result<bool, String> {
        self.world
            .construct_crate(self.services, position, contents, forced)
    }
    fn finish_drop(&mut self) -> Result<(), String> {
        self.world.finish_drop()
    }
}
impl ForcedCrateHost for NormalCrateContext<'_, '_, '_> {
    fn forced_position(&mut self) -> Result<Option<GroundPosition>, String> {
        self.world.random_position(self.services, true)
    }
}

///Run at the actual settled-controller turn boundary. Live crate count and
///accepted counter come from this transaction, never a UI/HUD approximation.
pub(in crate::hotseat_match::engine) fn normal_turn_drop(
    context: &mut NormalCrateContext<'_, '_, '_>,
    state: &mut CrateDropState,
    live_crates: i32,
    settings: CrateDropSettings,
    team: u32,
    team_guard: i8,
    override_owner: [u32; 2],
) -> Result<CrateDropOutcome, String> {
    let inputs = CrateDropContext {
        team,
        live_crates,
        accepted_counter: context.services.accepted_counter(),
        team_guard,
        override_team: override_owner[0],
        override_worm: override_owner[1],
    };
    //Borrow only the drop cells. The enclosing world's constructor can still
    //update the SAME registry's live count during this synchronous call.
    drop_turn_crate(state, settings, inputs, context)
        .map_err(|error| format!("Turn crate production failed: {error:?}"))
}

///The forced scheduler uses the same constructor and movement RNG. The
///caller invokes it once in the common controller visit, not in a new loop.
pub(in crate::hotseat_match::engine) fn normal_forced_drop(
    context: &mut NormalCrateContext<'_, '_, '_>,
    state: &mut ForcedCrateState,
) -> Result<CrateDropOutcome, String> {
    advance_forced_crates(state, context)
}
