//! Recovered4157d0 accounting and43a930/445d40 replay predicates.
//! Derived observations only: no simulation, RNG, roster, stock or turn writes.
use w2_formats::option_projection::OptionProjection;
use w2_sim::worm_damage::WormDamageNotification;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReplaySettings {
    pub enabled: bool,
    pub kills: u8,
    pub damage: u16,
}
impl ReplaySettings {
    pub fn from_projection(projection: &OptionProjection) -> Self {
        // The existing checked projection owns these proved GAME file spans.
        // No new codec, editable defaults or alternate source-word mapping.
        let general = projection
            .game_spans()
            .into_iter()
            .find(|(offset, _)| *offset == 0xc34)
            .expect("fixed checked GAME general span")
            .1;
        Self {
            enabled: projection.auto_replay_flag(),
            kills: general[8],
            damage: u16::from_le_bytes([general[6], general[7]]),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActionMetrics {
    pub kills: i32,
    pub damage: i32,
}
impl ActionMetrics {
    pub fn observe(&mut self, previous_actor: [u32; 2], notice: WormDamageNotification) {
        //439c80's guard precedes4157d0. Full DWORD comparisons, not byte casts.
        if previous_actor[0] == 0 || previous_actor[1] == 0 || notice.payload_words()[3] == 0 {
            return;
        }
        //4157d0 increments the GLOBAL counters before its team/self attribution
        //branches. There is no enemy-only filter or requested-damage substitute.
        self.damage = self.damage.wrapping_add(notice.payload_words()[2] as i32);
        if notice.health_after() == 0 {
            self.kills = self.kills.wrapping_add(1);
        }
    }

    pub fn admits_action(self, settings: ReplaySettings, manual: bool, living_teams: u8) -> bool {
        //43a930 signed comparisons against zero-extended source byte/ushort.
        let below =
            self.kills < i32::from(settings.kills) && self.damage < i32::from(settings.damage);
        if below && (self.damage < 1 || !manual) && (self.damage < 1 || living_teams > 1) {
            return false;
        }
        true
    }
    pub fn requests_replay(self, settings: ReplaySettings, manual: bool, living_teams: u8) -> bool {
        //445d40 consumes the admitted request but restores only when9d21 is nonzero.
        settings.enabled && self.admits_action(settings, manual, living_teams)
    }
}

///445d40: counter268 is the accepted-work counter used by the retained session,
///not wall milliseconds. The strict unsigned boundary and wrap are preserved.
pub(crate) fn recording_expired(current: u32, saved: u32) -> bool {
    current.wrapping_sub(saved) > 1_000
}
