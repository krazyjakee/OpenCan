//!Family cells attach to the existing ordered MatchCore entries. This module
//!contains neither another entity container nor an actor/inventory mirror.
use super::{CrateCatalog, WorldFootprint};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::MAX_TEAMS;
use w2_sim::world_objects::{
    CrateBoobyBag, CrateDropState, CrateState, ForcedCrateState, OilDrumState,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum WorldObjectState {
    ///The same entry's existing MineState remains the sole mine-rule owner.
    ///This marker identifies the independent world producer, not weapon18.
    InitialMine,
    ///Anonymous Main8e5c projectile; no physical weapon or inventory alias.
    BreakupSheep,
    Crate(CrateState),
    OilDrum(OilDrumState),
}
impl WorldObjectState {
    pub const fn category(self) -> u8 {
        match self {
            Self::InitialMine => 13,
            Self::BreakupSheep => 20,
            Self::Crate(_) => WorldFootprint::Crate.category(),
            Self::OilDrum(_) => WorldFootprint::OilDrum.category(),
        }
    }
    pub const fn footprint_selector(self) -> u32 {
        match self {
            Self::InitialMine | Self::BreakupSheep => 3,
            Self::Crate(_) => WorldFootprint::Crate.selector(),
            Self::OilDrum(_) => WorldFootprint::OilDrum.selector(),
        }
    }
    ///Body/physical slot/order and the existing MineState are projected by
    ///the common registry. No duplicate health, mine fuse or position is kept.
    pub fn canonical_words(self) -> [u32; 10] {
        let mut words = [0; 10];
        match self {
            Self::InitialMine => words[0] = 1,
            Self::BreakupSheep => words[0] = 4,
            Self::Crate(state) => {
                words[0] = 2;
                words[1..].copy_from_slice(&state.canonical_words());
            }
            Self::OilDrum(state) => {
                words[0] = 3;
                words[1..6].copy_from_slice(&state.canonical_words());
            }
        }
        words
    }
}

///Shared controller/deal words, retained once beside the actual physical pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WorldRegistryState {
    pub live_crates: i32,
    pub drops: CrateDropState,
    pub forced: ForcedCrateState,
    pub booby: CrateBoobyBag,
    ///415790/4157b0 full team words; sentinel pickup sets bit0.
    pub team_flags: [u32; MAX_TEAMS],
    ///415fc0 adds one at the successful caller, not a boolean pickup latch.
    pub collected: [u32; MATCH_WORMS],
    ///Controller4ec: attempt once before choosing the next owner.
    pub drop_due: bool,
    pub direction: w2_sim::world_objects::CrateDirectionBag,
    ///Shared1144, set by428650 for typed word3 and read by43bf10/458680.
    ///Its canonical form is `MatchControls::cheat_shared` bit3.
    pub priority_1144: bool,
}
impl WorldRegistryState {
    pub fn new(
        catalog: &CrateCatalog,
        terrain_scalar: u32,
        random: &w2_sim::random::GameRandomStreams,
        booby_option: u8,
    ) -> Self {
        //4403e0 explicitly clears30dc. Cached438720 clears both52c(timer)
        //and530(remaining);4000 is installed only at a live due-drop visit.
        //438720 reads the current1138 state; it does not call45ca70.
        Self {
            live_crates: 0,
            drops: CrateDropState::initialized(random.states().state_1138),
            forced: ForcedCrateState {
                remaining: 0,
                delay_ms: 0,
                bag: catalog.special_bag(terrain_scalar),
            },
            booby: CrateBoobyBag::new(booby_option),
            team_flags: [0; MAX_TEAMS],
            collected: [0; MATCH_WORMS],
            drop_due: true,
            direction: Default::default(),
            priority_1144: false,
        }
    }
    pub fn removed_crate(&mut self) {
        self.live_crates = self.live_crates.wrapping_sub(1);
    }
    pub fn canonical_words(self) -> [u32; 95 + MAX_TEAMS + MATCH_WORMS] {
        let mut words = [0; 95 + MAX_TEAMS + MATCH_WORMS];
        words[0] = self.live_crates as u32;
        words[1..18].copy_from_slice(&self.drops.canonical_words());
        words[18..54].copy_from_slice(&self.forced.canonical_words());
        words[54..88].copy_from_slice(&self.booby.canonical_words());
        let flags_end = 88 + MAX_TEAMS;
        let collected_end = flags_end + MATCH_WORMS;
        words[88..flags_end].copy_from_slice(&self.team_flags);
        words[flags_end..collected_end].copy_from_slice(&self.collected);
        words[collected_end] = u32::from(self.drop_due);
        words[collected_end + 1..].copy_from_slice(&self.direction.canonical_words());
        words
    }
}
