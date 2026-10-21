use w2_sim::mobility_tools::{BungeeState, MobilityId, TeleportBefore, TeleportState};

///Retained once per physical actor in the existing MatchControls owner.
///Only newly admitted family cells live here; pose/provider/health/target and
///RNG stay in their original owners. Every word participates in canonical state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MobilityAction {
    pub phase: MobilityPhase,
    pub before: TeleportBefore,
    pub teleport: TeleportState,
    pub bungee: BungeeState,
    pub uses_258: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub(in crate::hotseat_match) enum MobilityPhase {
    #[default]
    Idle = 0,
    TeleportBefore = 1,
    Teleporting = 2,
    Bungee = 3,
    Parachute = 4,
}

impl Default for MobilityAction {
    fn default() -> Self {
        Self {
            phase: MobilityPhase::Idle,
            before: TeleportBefore::default(),
            teleport: TeleportState::default(),
            bungee: BungeeState::default(),
            uses_258: 0,
        }
    }
}

impl MobilityAction {
    pub const WORDS: usize = 6;
    pub const fn words(self) -> [u32; Self::WORDS] {
        [
            self.phase as u32,
            self.before.word_278 as u32,
            self.teleport.clock_180 as u32,
            self.bungee.rest_1d4 as u32,
            self.bungee.spring_1d8 as u32,
            self.uses_258 as u32,
        ]
    }
    pub fn can_change_weapon(self) -> bool {
        !matches!(
            self.phase,
            MobilityPhase::TeleportBefore | MobilityPhase::Teleporting
        )
    }
    ///The actual actor mode has priority over this logical action and over a
    ///newly selected descriptor. A preceding collision or turn rearm must not
    ///turn a stale family tag into a second authority over movement.
    pub const fn active_tool(self, actual_mode: u32) -> Option<MobilityId> {
        match actual_mode {
            0x6f => Some(MobilityId::Teleport),
            0x69 if matches!(self.phase, MobilityPhase::TeleportBefore) => {
                Some(MobilityId::Teleport)
            }
            0x79 => Some(MobilityId::Bungee),
            0x7a => Some(MobilityId::Parachute),
            _ => None,
        }
    }
    ///Rearm the logical action at the same common turn/selection boundary.
    ///The actor's retained spring/constraint and teleport clocks survive;
    ///a new physical actor alone receives constructor initialization.
    pub fn reset_turn(&mut self) {
        self.phase = MobilityPhase::Idle;
        self.before = TeleportBefore::default();
        self.uses_258 = 0;
    }
}
