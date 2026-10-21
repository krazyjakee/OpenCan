use w2_sim::{ninja_rope::RopeWords, worm_movement::PreparedControl};

///Only additional rope cells. Existing224/228/22c remain authoritative in the
///actual movement actor and are read fresh even after a hit/landing/selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RopeState {
    pub word_230: i32,
    pub word_234: i32,
    pub word_238: i32,
    pub word_23c: i32,
    pub word_240: u32,
}
impl Default for RopeState {
    fn default() -> Self {
        Self {
            word_230: 0,
            word_234: 420,
            word_238: 0,
            word_23c: 0,
            word_240: 0,
        }
    }
}
impl RopeState {
    pub fn snapshot(self, actor: &PreparedControl) -> RopeWords {
        let landing = actor.words().body.contact.landing;
        RopeWords {
            word_224: landing.word_224 as i32,
            word_228: landing.word_228 as i32,
            word_22c: landing.entry.word_22c as i32,
            word_230: self.word_230,
            word_234: self.word_234,
            word_238: self.word_238,
            word_23c: self.word_23c,
        }
    }
    pub const fn canonical_words(self) -> [u32; 5] {
        [
            self.word_230 as u32,
            self.word_234 as u32,
            self.word_238 as u32,
            self.word_23c as u32,
            self.word_240,
        ]
    }
}
