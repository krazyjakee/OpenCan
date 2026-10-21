//! Cached426e10/428650: root crowd words, separate from gameplay and devices.
const ONE: i32 = 0x10000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Crowd {
    gain_114: i32,
    target_118: i32,
    terminal_7c: bool,
}

impl Crowd {
    pub(super) fn terminal_3f8(&mut self) {
        self.terminal_7c = true;
    }

    ///The caller supplies actual a788. The supported immediate replay return
    ///clears it; no unimplemented pending a78c-stop interval is manufactured.
    pub(super) fn base_3ed(&mut self, replay_a788: bool) {
        if replay_a788 || self.terminal_7c {
            if self.target_118 < 0x7333 {
                self.target_118 = self.target_118.wrapping_add(0x666);
            } else if self.target_118 > 0x7333 {
                self.target_118 = self.target_118.wrapping_sub(0xc4);
            }
            self.target_118 = self.target_118.clamp(0, ONE);
        } else {
            self.target_118 = 0;
        }
        if self.gain_114 < self.target_118 {
            self.gain_114 = self.gain_114.wrapping_add(0x28f);
        } else if self.gain_114 > self.target_118 {
            self.gain_114 = self.gain_114.wrapping_sub(0xc4);
        }
        self.gain_114 = self.gain_114.clamp(0, ONE);
    }

    ///4288bb shifts the actual423 amount with x86 wrapping, then signed /30.
    pub(super) fn damage_423(&mut self, amount: i32, replay_a788: bool) {
        if replay_a788 {
            self.target_118 = self
                .target_118
                .wrapping_add(amount.wrapping_shl(16) / 30)
                .clamp(0, ONE);
        }
    }

    ///After the host's entry settles, all remaining admitted visits have the
    ///same branch inputs. Skip only an observed exact cycle (Brent, constant
    ///storage), including the original asymmetric oscillation around7333.
    pub(super) fn base_many(&mut self, mut visits: u64, replay_a788: bool) {
        let mut checkpoint = *self;
        let mut power = 1_u64;
        let mut period = 0_u64;
        while visits != 0 {
            self.base_3ed(replay_a788);
            visits -= 1;
            period += 1;
            if *self == checkpoint {
                visits %= period;
                for _ in 0..visits {
                    self.base_3ed(replay_a788);
                }
                return;
            }
            if power == period {
                checkpoint = *self;
                power = power.saturating_mul(2);
                period = 0;
            }
        }
    }

    pub(super) fn gain(self) -> i32 {
        self.gain_114
    }

    pub(super) fn target(self) -> i32 {
        self.target_118
    }

    pub(super) fn adopt_replay_target(&mut self, target: i32) {
        self.target_118 = target.clamp(0, ONE);
    }
}
