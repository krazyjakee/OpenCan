//!43c3d0's separate4000ms forced-special drop path and retained deal order.
use super::{CrateChoice, CrateContents, CrateDropHost, CrateDropOutcome};
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecialCrateBag {
    deck: crate::random::DealDeck<CrateChoice, 16>,
}
impl SpecialCrateBag {
    pub fn new(mut eligible: impl FnMut(u32) -> bool) -> Self {
        let mut bag = Self {
            deck: crate::random::DealDeck::new(
                [CrateChoice::Sentinel; 16],
                1,
                CrateChoice::Sentinel,
            ),
        };
        //4403e0 inserts sentinel first, then scoped special entries. Its
        //capacity test is count+1<16, not count<16; retain that exact bound.
        for raw in 1..=48 {
            if eligible(raw) && bag.deck.available_len + 1 < 16 {
                bag.deck.available[usize::from(bag.deck.available_len)] =
                    CrateChoice::Weapon(raw as u8);
                bag.deck.available_len += 1;
            }
        }
        bag
    }
    pub fn available(&self) -> &[CrateChoice] {
        &self.deck.available[..usize::from(self.deck.available_len)]
    }
    pub fn dealt(&self) -> &[CrateChoice] {
        &self.deck.dealt[..usize::from(self.deck.dealt_len)]
    }
    pub fn canonical_words(self) -> [u32; 34] {
        let raw = |choice: CrateChoice| match choice {
            CrateChoice::Sentinel => u32::MAX,
            CrateChoice::Weapon(id) => u32::from(id),
        };
        let mut words = [0; 34];
        words[0] = u32::from(self.deck.available_len);
        words[1] = u32::from(self.deck.dealt_len);
        for (dst, choice) in words[2..18].iter_mut().zip(self.deck.available) {
            *dst = raw(choice);
        }
        for (dst, choice) in words[18..].iter_mut().zip(self.deck.dealt) {
            *dst = raw(choice);
        }
        words
    }
    pub fn draw(&mut self, draw: u32) -> Option<CrateChoice> {
        if self.deck.available_len == 0 {
            return None;
        }
        Some(self.deck.deal((draw >> 8) & 0xffff))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForcedCrateState {
    pub remaining: i32,
    pub delay_ms: i32,
    pub bag: SpecialCrateBag,
}
impl ForcedCrateState {
    pub fn canonical_words(self) -> [u32; 36] {
        let mut words = [0; 36];
        words[0] = self.remaining as u32;
        words[1] = self.delay_ms as u32;
        words[2..].copy_from_slice(&self.bag.canonical_words());
        words
    }
}
pub trait ForcedCrateHost: CrateDropHost {
    ///Same43be10 random placement with param3=1, not ordinary0.
    fn forced_position(&mut self) -> Result<Option<GroundPosition>, Self::Error>;
}
pub fn advance_forced_crates<H: ForcedCrateHost>(
    state: &mut ForcedCrateState,
    host: &mut H,
) -> Result<CrateDropOutcome, H::Error> {
    if state.remaining == 0 {
        return Ok(CrateDropOutcome::None);
    }
    host.finish_drop()?;
    state.delay_ms = state.delay_ms.wrapping_sub(20);
    if state.delay_ms > 0 {
        return Ok(CrateDropOutcome::None);
    }
    state.delay_ms = 4000;
    let draw = host.draw_1138()?;
    let Some(choice) = state.bag.draw(draw) else {
        state.remaining = 0;
        return Ok(CrateDropOutcome::None);
    };
    let Some(position) = host.forced_position()? else {
        state.remaining = 0;
        return Ok(CrateDropOutcome::None);
    };
    let contents = CrateContents {
        selector: match choice {
            CrateChoice::Sentinel => -1,
            CrateChoice::Weapon(raw) => i32::from(raw),
        },
        quantity: host.quantity(choice),
    };
    let allocated = host.construct_crate(position, contents, true)?;
    host.finish_drop()?;
    state.remaining = state.remaining.wrapping_sub(1);
    Ok(CrateDropOutcome::Attempted {
        position,
        contents,
        allocated,
    })
}
