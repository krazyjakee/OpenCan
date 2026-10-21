//!4151a0's ordered crate query and collection. The host borrows the actual
//!registry, roster, full-word stock and shared1138 stream. Call-site admission
//!and range are inputs; neither is inferred from a sprite or held input.
use super::CrateContents;
use crate::ground_step::GroundPosition;

///4403e0's separate Mainfa0/fe0 booby bag. It is independent of the health,
///mine dud, special-content and crate-breakup direction bags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateBoobyBag {
    deck: crate::random::DealDeck<u32, 16>,
}
impl CrateBoobyBag {
    pub fn new(option: u8) -> Self {
        let ones = ((u32::from(option) * 5 + 45) * 2) / 100;
        let zeros = 10_i32 - ones as i32;
        let mut bag = Self {
            deck: crate::random::DealDeck::new([0; 16], 0, 0),
        };
        //The original has two separate signed-count/capacity guards. It does
        //not clamp unusual option bytes into a ten-ticket probability.
        if (0..16).contains(&zeros) {
            bag.deck.available_len = zeros as u8;
        }
        if ones < 16 && u32::from(bag.deck.available_len) + ones < 16 {
            let start = usize::from(bag.deck.available_len);
            bag.deck.available[start..start + ones as usize].fill(1);
            bag.deck.available_len += ones as u8;
        }
        bag
    }
    ///The caller ALWAYS draws1138 first, including an empty bag. An empty
    ///original bag leaves an uninitialized local, so there is no invented
    ///zero-ticket result for that unsupported option profile.
    pub fn deal(&mut self, draw: u32) -> Option<u32> {
        if self.deck.available_len == 0 {
            return None;
        }
        Some(self.deck.deal(draw & 0xffff))
    }
    pub fn canonical_words(self) -> [u32; 34] {
        let mut words = [0; 34];
        self.deck.write_words(&mut words);
        words
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CratePickupCandidate<K> {
    pub identity: K,
    pub category: u32,
    pub is_collector: bool,
    pub position: GroundPosition,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CratePickupNotice {
    Health(u8),
    Weapon { physical: i32, quantity: u32 },
    Sentinel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CratePickupOutcome<K> {
    None,
    Collected(K),
    BoobyTrapped(K),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CratePickupError<E> {
    Host(E),
    UndefinedEmptyBoobyBag,
}

pub trait CratePickupHost {
    type Error;
    type Identity: Copy;
    fn collector_position(&self) -> GroundPosition;
    ///Actual415780(team,worm) observation happens even with no objects.
    fn observe_collector(&mut self, team: u32, worm: u32) -> Result<(), Self::Error>;
    fn first_object(&mut self)
    -> Result<Option<CratePickupCandidate<Self::Identity>>, Self::Error>;
    fn next_object(&mut self) -> Result<Option<CratePickupCandidate<Self::Identity>>, Self::Error>;
    ///The original virtual0c receives7d8/24 only after BOTH strict ranges.
    fn query_contents(
        &mut self,
        identity: Self::Identity,
    ) -> Result<Option<CrateContents>, Self::Error>;
    fn health(&mut self, team: u32, worm: u32) -> Result<i32, Self::Error>;
    fn set_health(&mut self, team: u32, worm: u32, value: i32) -> Result<(), Self::Error>;
    fn draw_1138(&mut self) -> Result<u32, Self::Error>;
    fn stock(&mut self, team: u32, physical: i32) -> Result<i32, Self::Error>;
    ///Calls the same415cc0 full-word producer. This consumer never narrows.
    fn add_stock(&mut self, team: u32, physical: i32, quantity: u32) -> Result<(), Self::Error>;
    fn team_flags(&mut self, team: u32) -> Result<u32, Self::Error>;
    fn set_team_flags(&mut self, team: u32, flags: u32) -> Result<(), Self::Error>;
    fn notify(&mut self, team: u32, notice: CratePickupNotice) -> Result<(), Self::Error>;
    ///Team speech ordinal7 via45bec0 and virtual48, scales65536/65536, final0.
    fn pickup_cue(&mut self, team: u32) -> Result<(), Self::Error>;
    fn booby_event_432(&mut self, identity: Self::Identity) -> Result<(), Self::Error>;
    fn queue_collected_3ef(&mut self) -> Result<(), Self::Error>;
    fn remove(&mut self, identity: Self::Identity) -> Result<(), Self::Error>;
}

///Search registry order and stop at the FIRST eligible collection/booby. A
///capped health crate is skipped, permitting a later eligible crate. All
///callbacks are inside the enclosing match transaction for full rollback.
pub fn collect_crate<H: CratePickupHost>(
    host: &mut H,
    bag: &mut CrateBoobyBag,
    team: u32,
    worm: u32,
    range: i32,
    health_amount: u8,
) -> Result<CratePickupOutcome<H::Identity>, CratePickupError<H::Error>> {
    use CratePickupError::Host;
    let position = host.collector_position();
    host.observe_collector(team, worm).map_err(Host)?;
    let mut candidate = host.first_object().map_err(Host)?;
    while let Some(object) = candidate {
        //X86 SHL uses low5 category bits. The comparisons use signed wrapped
        //absolute differences, including the original INT_MIN behavior.
        let near = position.x.wrapping_sub(object.position.x).wrapping_abs() < range
            && position.y.wrapping_sub(object.position.y).wrapping_abs() < range;
        if 1_u32.wrapping_shl(object.category) & 0x4000 != 0
            && !object.is_collector
            && near
            && let Some(contents) = host.query_contents(object.identity).map_err(Host)?
        {
            if contents.selector == 0 {
                if host.health(team, worm).map_err(Host)? != 9999 {
                    let health = host
                        .health(team, worm)
                        .map_err(Host)?
                        .wrapping_add(i32::from(health_amount))
                        .min(9999);
                    host.set_health(team, worm, health).map_err(Host)?;
                    host.notify(team, CratePickupNotice::Health(health_amount))
                        .map_err(Host)?;
                    host.pickup_cue(team).map_err(Host)?;
                    return collected(host, object.identity);
                }
            } else {
                let draw = host.draw_1138().map_err(Host)?;
                let ticket = bag
                    .deal(draw)
                    .ok_or(CratePickupError::UndefinedEmptyBoobyBag)?;
                if ticket != 0 {
                    host.booby_event_432(object.identity).map_err(Host)?;
                    return Ok(CratePickupOutcome::BoobyTrapped(object.identity));
                }
                let notice = if contents.selector < 0 {
                    let flags = host.team_flags(team).map_err(Host)?;
                    host.set_team_flags(team, flags | 1).map_err(Host)?;
                    CratePickupNotice::Sentinel
                } else {
                    if host.stock(team, contents.selector).map_err(Host)? >= 0 {
                        host.add_stock(team, contents.selector, contents.quantity)
                            .map_err(Host)?;
                    }
                    CratePickupNotice::Weapon {
                        physical: contents.selector,
                        quantity: contents.quantity,
                    }
                };
                host.notify(team, notice).map_err(Host)?;
                host.pickup_cue(team).map_err(Host)?;
                return collected(host, object.identity);
            }
        }
        candidate = host.next_object().map_err(Host)?;
    }
    Ok(CratePickupOutcome::None)
}
fn collected<H: CratePickupHost>(
    host: &mut H,
    identity: H::Identity,
) -> Result<CratePickupOutcome<H::Identity>, CratePickupError<H::Error>> {
    host.queue_collected_3ef().map_err(CratePickupError::Host)?;
    host.remove(identity).map_err(CratePickupError::Host)?;
    Ok(CratePickupOutcome::Collected(identity))
}
