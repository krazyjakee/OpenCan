//! Deterministic435b40/436210/437cc0 animation words for strike payloads.
//! Retained per task; no render call, clock, preference or RNG is consulted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeSpriteState {
    pub phase: i32,
    pub rate: i32,
}

impl StrikeSpriteState {
    pub const fn new(packet: [u32; 11]) -> Self {
        let sum = (packet[2] as i32).wrapping_add(packet[3] as i32);
        Self {
            phase: (packet[5] as i32)
                .wrapping_add(sum / 25)
                .wrapping_add(packet[4] as i32)
                & 0xffff,
            rate: (((sum / 256) as u32 & 0xffff) / 20 + 0x10000) as i32,
        }
    }

    ///437cc0 before random perturbation/fuses. Selected kind5 Mail/MB and
    ///kind6 Carpet advance here even when all rendering/effects are disabled.
    ///Kinds1/2 derive their draw phase from existing angular/velocity state.
    pub fn advance(&mut self, kind: u32) {
        let divisor = match kind {
            4 => 100,
            5 => 50,
            6 => 25,
            _ => return,
        };
        self.phase = self.phase.wrapping_add(self.rate / divisor);
    }

    pub const fn canonical_words(self) -> [u32; 2] {
        [self.phase as u32, self.rate as u32]
    }
}
