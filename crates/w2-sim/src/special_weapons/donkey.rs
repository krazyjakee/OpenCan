use crate::ground_step::GroundPosition;
use crate::random::GameRandomStreams;

/// Mode3's NONTERMINAL436589..4365ed contact suffix. The accepted common
/// contact owner runs reversal/countdown and414600 BEFORE this callback.
/// Donkey's strike payload record starts at descriptor80, not ordinary70.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DonkeyContactProfile {
    pub edge_mask: u32,
    pub impulse_percent: i32,
    pub power: i32,
    pub variation_percent: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DonkeyContactBlast {
    pub position: GroundPosition,
    pub power: i32,
    pub impulse_percent: i32,
}

impl DonkeyContactProfile {
    /// The position is read AFTER base414600. Complete terrain3fd/health/chain
    /// effects immediately before the next sweep/candidate/physical owner.
    /// This does not disable/destroy the source or replace its terminal fuse.
    pub fn after_base_contact(
        self,
        edge: u32,
        position: GroundPosition,
        random: &mut GameRandomStreams,
    ) -> Option<DonkeyContactBlast> {
        if self.edge_mask & 1_u32.wrapping_shl(edge & 31) == 0 || self.power == 0 {
            return None;
        }
        Some(DonkeyContactBlast {
            position,
            power: random.percentage_variation(self.power, self.variation_percent),
            impulse_percent: self.impulse_percent,
        })
    }
}
