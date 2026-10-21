//! Additional retained actor426 cells. This is part of PreparedControl, not
//! another actor, damage owner or event clock. Reset158 only at41d3c0 prefix.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchCombatState {
    pub word_ec: u32,
    pub hit_latch_158: u32,
    pub damage_1ec: i32,
    pub word_204: i32,
    pub word_208: i32,
    pub last_voice_280: u32,
    pub repeated_hits_284: i32,
}

impl Default for MatchCombatState {
    fn default() -> Self {
        Self::new()
    }
}

impl MatchCombatState {
    pub const WORDS: usize = 7;
    pub const fn new() -> Self {
        Self {
            word_ec: 0,
            hit_latch_158: 0,
            damage_1ec: 0,
            word_204: 0,
            word_208: 0,
            last_voice_280: 0,
            repeated_hits_284: 0,
        }
    }
    pub const fn words(self) -> [u32; Self::WORDS] {
        [
            self.word_ec,
            self.hit_latch_158,
            self.damage_1ec as u32,
            self.word_204 as u32,
            self.word_208 as u32,
            self.last_voice_280,
            self.repeated_hits_284 as u32,
        ]
    }
}
