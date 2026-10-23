//! Shared9dd8 and312c for the admitted ordinary offline host profile.
//!
//! 442ef0's elapsed intervals and446a60's completed outer visits are distinct
//! from268 work and3ed scene events. The ordinary constructor profile has
//! divider1,24c=248=274=0 and5c90=1. Local pause retains that route; natural
//! result274=3 keeps completing it, while confirmed draw274=2 skips it.
//! Other profiles require their actual branch producers; an unavailable
//! observation never becomes a work alias.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OuterCounter {
    word: u32,
    fade: i32,
    pending: u64,
    unavailable: Option<&'static str>,
    replay_entry: ReplayEntry,
    replay_prepared: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ReplayEntry {
    #[default]
    Ordinary,
    FadeOut,
    AwaitRestore,
    FadeIn,
}

impl Default for OuterCounter {
    fn default() -> Self {
        Self {
            word: 0,
            //4403e0's shared constructor initializes312c at441d4e.
            fade: 0x10000,
            pending: 0,
            unavailable: None,
            replay_entry: ReplayEntry::Ordinary,
            replay_prepared: false,
        }
    }
}

impl OuterCounter {
    ///Only the existing host's admitted20ms intervals supply these tokens.
    ///Replayed scene events and repeated work/draw calls supply none.
    pub(super) fn admit(&mut self, intervals: u32) {
        self.pending = self.pending.saturating_add(u64::from(intervals));
    }

    ///The ordinary profile completes one446a60 per admitted outer interval.
    ///Confirmed Force Draw sets274=2, so its parent skips446a60 while still
    ///dispatching3ed. Natural results set274=3 and retain this completion.
    ///The caller stages this alongside the before-work scene transaction, so
    ///failed ordinary work restores BOTH the word and the still-owed token.
    ///Returns true exactly when the admitted entry visit resumes445bf0 and
    ///sets shareda788. Its copy264..30b3 never restores this outer word.
    pub(super) fn complete_ordinary(&mut self, forced_draw: bool) -> bool {
        if self.pending != 0 {
            self.pending -= 1;
            if !forced_draw && self.unavailable.is_none() {
                match self.replay_entry {
                    ReplayEntry::FadeOut => {
                        //445fa5's24c=-1 targets black.446abf clears24c
                        //only at10000, then248 owns the restore and returns.
                        self.fade = (self.fade + 0x7ae).min(0x10000);
                        if self.fade == 0x10000 {
                            self.replay_entry = ReplayEntry::AwaitRestore;
                            return self.resume_restore();
                        }
                    }
                    ReplayEntry::AwaitRestore => {}
                    ReplayEntry::FadeIn => {
                        self.fade = (self.fade - 0x7ae).max(0);
                        if self.fade == 0 {
                            self.replay_entry = ReplayEntry::Ordinary;
                            //446adf clears positive24c at zero; this SAME
                            //visit then reaches446db2, not one visit later.
                            self.word = self.word.wrapping_add(1);
                        }
                    }
                    ReplayEntry::Ordinary => {
                        self.fade = (self.fade - 0x7ae).max(0);
                        self.word = self.word.wrapping_add(1);
                    }
                }
            }
        }
        false
    }

    ///The entry fade is still approaching445bf0's restore at full black.
    ///A forced draw or unavailable counter never completes it, so neither waits.
    pub(super) fn replay_entry_waiting(self, forced_draw: bool) -> bool {
        !forced_draw
            && self.unavailable.is_none()
            && matches!(
                self.replay_entry,
                ReplayEntry::FadeOut | ReplayEntry::AwaitRestore
            )
    }

    pub(super) fn has_pending(self) -> bool {
        self.pending != 0
    }

    ///After the proved finite entry/envelope approach, finish only an exact
    ///fixed point. This is a count of already admitted host visits, not time
    ///inferred from replay work. Unknown states retain their pending tokens.
    pub(super) fn complete_settled(&mut self, forced_draw: bool) -> bool {
        if forced_draw {
            self.pending = 0;
            return true;
        }
        if self.unavailable.is_some() {
            return false;
        }
        match self.replay_entry {
            ReplayEntry::Ordinary if self.fade == 0 => {
                self.word = self.word.wrapping_add(self.pending as u32);
            }
            ReplayEntry::AwaitRestore if self.fade == 0x10000 && !self.replay_prepared => {}
            _ => return false,
        }
        self.pending = 0;
        true
    }

    pub(super) fn pending(self) -> u64 {
        self.pending
    }

    pub(super) fn begin_replay(&mut self) -> Result<(), String> {
        self.word()?;
        self.replay_entry = ReplayEntry::FadeOut;
        self.replay_prepared = false;
        Ok(())
    }

    ///Async origin preparation resumes the already-admitted restore call;
    ///finishing it is not another host interval or a new counter increment.
    pub(super) fn replay_prepared(&mut self) -> bool {
        self.replay_prepared = true;
        self.resume_restore()
    }

    fn resume_restore(&mut self) -> bool {
        if self.replay_entry == ReplayEntry::AwaitRestore && self.replay_prepared {
            self.fade = 0x10000;
            self.replay_entry = ReplayEntry::FadeIn;
            true
        } else {
            false
        }
    }

    ///Published66 Cancel remains immediate. No unproved negative exit flag is
    ///invented. A positively established entry fade-in retains its24c=+1;
    ///cancelling before restore abandons that port's asynchronous entry.
    pub(super) fn finish_replay(&mut self) {
        if self.replay_entry != ReplayEntry::FadeIn {
            self.replay_entry = ReplayEntry::Ordinary;
        }
        self.replay_prepared = false;
    }

    ///Once an unbound host branch may have changed9dd8, its old value cannot
    ///become authoritative merely by closing a modal or returning to live.
    pub(super) fn unavailable(&mut self, reason: &'static str) {
        self.unavailable.get_or_insert(reason);
    }

    pub(super) fn word(self) -> Result<u32, String> {
        self.unavailable.map_or(Ok(self.word), |reason| {
            Err(format!(
                "Original outer presentation counter unavailable: {reason}"
            ))
        })
    }

    ///Shared312c for the proved ordinary palette producer. Its normal5c84
    ///floor is0; replay transition targets and floors require their producers.
    pub(super) fn ordinary_fade(self) -> Result<i32, String> {
        self.unavailable.map_or(Ok(self.fade), |reason| {
            Err(format!(
                "Original outer presentation fade unavailable: {reason}"
            ))
        })
    }
}

pub(super) const REPLAY: &str = "recorded playback has no retained host presentation handoff";
pub(super) const NETWORK: &str =
    "the network controller's outer-visit admission is outside the ordinary offline profile";

//Each bounded fade covers65536 in ceil(65536/1966)=34 visits. Replay entry
//can have two such approaches. Inactive10c needs ceil((65536-6553)/3276)
//subtracts plus its final snap (20). Their sum bounds both owners before any
//bulk fixed-point completion, without a new elapsed/work policy.
pub(super) const MAX_REPLAY_UNSETTLED_VISITS: usize =
    2 * 0x10000_usize.div_ceil(0x7ae) + (0x10000_usize - 0x1999).div_ceil(0xccc) + 1;
pub(super) const UNSETTLED: &str =
    "the admitted replay host or envelope did not reach its proved catch-up fixed point";
