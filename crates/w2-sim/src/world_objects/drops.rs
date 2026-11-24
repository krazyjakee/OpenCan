//!43bf10 turn-crate chronology. Position and constructor callbacks borrow the
//!normal owner's terrain/registry; this producer owns no second random stream.
use super::{CrateCandidateError, CrateCandidates, CrateChoice};
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateContents {
    ///0 is the health payload; -1 remains the separate special sentinel.
    pub selector: i32,
    pub quantity: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateDropSettings {
    pub chance: u8,
    pub intelligence_chance: u8,
    pub health_difference: u8,
    pub secrets_enabled: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateDropContext {
    pub team: u32,
    ///Retained signed Main30dc; the original compares it with signed5.
    pub live_crates: i32,
    pub accepted_counter: u32,
    ///Signed team9448 byte used AFTER the first chance draw.
    pub team_guard: i8,
    ///Controller4a4||4a8: sudden death is pending or under way. 43c1fd then
    ///skips the health bag, so only a chosen weapon crate drops.
    pub sudden_death: bool,
}

///Separate available/dealt lists atf18, never the mine's shared dud deck.
///4403e0 initializes five0 tickets and one1;43bf10 draws with low16 moduloN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateHealthBag {
    deck: crate::random::DealDeck<u32, 6>,
}
impl Default for CrateHealthBag {
    fn default() -> Self {
        Self {
            deck: crate::random::DealDeck::new([0, 0, 0, 0, 0, 1], 6, 0),
        }
    }
}
impl CrateHealthBag {
    pub fn draw(&mut self, draw: u32) -> u32 {
        self.deck.deal(draw & 0xffff)
    }
    pub fn words(self) -> [u32; 14] {
        let mut words = [0; 14];
        self.deck.write_words(&mut words);
        words
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateDropState {
    pub ordinary_count: i32,
    pub special_count: i32,
    pub last_special_counter: u32,
    pub health_bag: CrateHealthBag,
}
impl CrateDropState {
    ///438720 reads the EXISTING shared1138 word, masks low16, takes modulo
    ///9000 and complements it. This constructor consumes NO random draw.
    pub fn initialized(shared_random_state: u32) -> Self {
        Self {
            ordinary_count: 0,
            special_count: 0,
            last_special_counter: !((shared_random_state & 0xffff) % 9000),
            health_bag: CrateHealthBag::default(),
        }
    }
    pub fn canonical_words(self) -> [u32; 17] {
        let mut words = [0; 17];
        words[..3].copy_from_slice(&[
            self.ordinary_count as u32,
            self.special_count as u32,
            self.last_special_counter,
        ]);
        words[3..].copy_from_slice(&self.health_bag.words());
        words
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateDropOutcome {
    None,
    Attempted {
        position: GroundPosition,
        contents: CrateContents,
        allocated: bool,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrateDropError<E> {
    Host(E),
    InvalidTeamCount,
    InvalidTeam,
    HealthOverflow,
    Candidates(CrateCandidateError),
}
impl<E> From<E> for CrateDropError<E> {
    fn from(error: E) -> Self {
        Self::Host(error)
    }
}

///All callbacks use the same staged match state. Allocation failure remains an
///attempted drop; fallible callbacks reject through the enclosing transaction.
pub trait CrateDropHost {
    type Error;
    fn draw_1138(&mut self) -> Result<u32, Self::Error>;
    fn registered_teams(&self) -> u32;
    fn team_health(&self, team: u32) -> i32;
    fn assisted_position(&mut self, team: u32) -> Result<Option<GroundPosition>, Self::Error>;
    fn random_position(&mut self) -> Result<Option<GroundPosition>, Self::Error>;
    ///Same43be10 random placement with param3=1, not ordinary0.
    fn forced_position(&mut self) -> Result<Option<GroundPosition>, Self::Error>;
    fn ordinary_candidates(&self, team: u32) -> Result<CrateCandidates, CrateCandidateError>;
    fn special_candidates(&self) -> CrateCandidates;
    fn is_special(&self, selector: i32) -> bool;
    ///Sentinel-1 uses the actual preceding quantity word, which aliases
    ///Maina648/weight48; never index a Rust49-entry array with-1.
    fn quantity(&self, choice: CrateChoice) -> u32;
    fn announce_weapon_crate(&mut self, team: u32, selector: i32) -> Result<(), Self::Error>;
    fn construct_crate(
        &mut self,
        position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Result<bool, Self::Error>;
    fn finish_drop(&mut self) -> Result<(), Self::Error>;
}

pub fn drop_turn_crate<H: CrateDropHost>(
    state: &mut CrateDropState,
    settings: CrateDropSettings,
    context: CrateDropContext,
    host: &mut H,
) -> Result<CrateDropOutcome, CrateDropError<H::Error>> {
    if context.team == 0 || context.live_crates >= 5 {
        return Ok(CrateDropOutcome::None);
    }
    let intelligence = host.draw_1138()?;
    let mut assisted = false;
    if (intelligence & 0x3ff) % 100 < u32::from(settings.intelligence_chance)
        && context.team_guard >= 0
    {
        let count = host.registered_teams();
        if !(2..=6).contains(&count) {
            return Err(CrateDropError::InvalidTeamCount);
        }
        if context.team > count {
            return Err(CrateDropError::InvalidTeam);
        }
        let own = host.team_health(context.team);
        let mut others = 0_i32;
        for team in 1..=count {
            if team != context.team {
                others = others
                    .checked_add(host.team_health(team))
                    .ok_or(CrateDropError::HealthOverflow)?;
            }
        }
        let deficit = (others / (count as i32 - 1))
            .checked_sub(own)
            .ok_or(CrateDropError::HealthOverflow)?;
        assisted = deficit >= i32::from(settings.health_difference) * 3;
    }
    let threshold = u32::from(settings.chance) * if assisted { 2 } else { 1 };
    if (host.draw_1138()? & 0x3ff) % 100 >= threshold {
        return Ok(CrateDropOutcome::None);
    }
    let position = if assisted {
        match host.assisted_position(context.team)? {
            Some(position) => Some(position),
            None => host.random_position()?,
        }
    } else {
        host.random_position()?
    };
    let Some(position) = position else {
        return Ok(CrateDropOutcome::None);
    };
    let secrets = settings.secrets_enabled != 0
        && context
            .accepted_counter
            .wrapping_sub(state.last_special_counter)
            > 9000
        && state.special_count < state.ordinary_count / 5;
    let special_pool = secrets && host.draw_1138()? & 0x70000 == 0;
    let candidates = if special_pool {
        host.special_candidates()
    } else {
        host.ordinary_candidates(context.team)
            .map_err(CrateDropError::Candidates)?
    };
    //Even an empty candidate list consumes the selection draw.
    let choice = candidates
        .select(host.draw_1138()? >> 8)
        .map_err(CrateDropError::Candidates)?;
    let mut contents = choice.map_or(
        CrateContents {
            selector: 0,
            quantity: 1,
        },
        |choice| CrateContents {
            selector: match choice {
                CrateChoice::Sentinel => -1,
                CrateChoice::Weapon(raw) => i32::from(raw),
            },
            quantity: host.quantity(choice),
        },
    );
    if !context.sudden_death {
        let ticket = state.health_bag.draw(host.draw_1138()?);
        if !host.is_special(contents.selector) && (ticket != 0 || assisted) {
            contents = CrateContents {
                selector: 0,
                quantity: 1,
            };
        }
    } else if contents.selector == 0 {
        return Ok(CrateDropOutcome::None);
    }
    if contents.selector != 0 {
        if host.is_special(contents.selector) {
            state.special_count = state.special_count.wrapping_add(1);
            state.last_special_counter = context.accepted_counter;
        } else {
            state.ordinary_count = state.ordinary_count.wrapping_add(1);
        }
        host.announce_weapon_crate(context.team, contents.selector)?;
    }
    let allocated = host.construct_crate(position, contents, false)?;
    host.finish_drop()?;
    Ok(CrateDropOutcome::Attempted {
        position,
        contents,
        allocated,
    })
}
