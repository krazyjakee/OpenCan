use super::{DigState, GirderPlacement, TerrainToolId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerrainToolPhase {
    #[default]
    Aiming,
    Before,
    Actor,
    After,
    Finishing,
    Retired,
}

///Continuation only: no private inventory, actor motion, health, RNG or tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerrainToolAction {
    pub phase: TerrainToolPhase,
    pub actions_used: i32,
    pub remaining: i32,
    pub dig: DigState,
    ///The accepted411 placement retained through the ordinary Before visits.
    ///A later cursor proposal cannot move an already admitted use.
    pub girder: Option<GirderPlacement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainToolControl {
    None,
    Fire,
    Finishing,
    Aiming,
    Retired,
}

impl TerrainToolAction {
    pub const fn canonical_words(self) -> [u32; 13] {
        let Self {
            phase,
            actions_used,
            remaining,
            dig:
                DigState {
                    remaining_ms,
                    torch_phase,
                    torch_whole,
                    torch_anchor_x,
                },
            girder,
        } = self;
        let phase = match phase {
            TerrainToolPhase::Aiming => 0,
            TerrainToolPhase::Before => 1,
            TerrainToolPhase::Actor => 2,
            TerrainToolPhase::After => 3,
            TerrainToolPhase::Finishing => 4,
            TerrainToolPhase::Retired => 5,
        };
        let placement = match girder {
            Some(value) => [
                1,
                value.variant.index() as u32,
                value.pixel[0] as u32,
                value.pixel[1] as u32,
                value.size[0] as u32,
                value.size[1] as u32,
            ],
            None => [0; 6],
        };
        [
            phase,
            actions_used as u32,
            remaining as u32,
            remaining_ms as u32,
            torch_phase as u32,
            torch_whole as u32,
            torch_anchor_x as u32,
            placement[0],
            placement[1],
            placement[2],
            placement[3],
            placement[4],
            placement[5],
        ]
    }
    ///423490: common stock/active/ready guards precede this call. Kind4 enters
    ///69 on press without charging or a charging-voice RNG draw.
    pub fn begin(&mut self, actions: i32) -> bool {
        if self.phase != TerrainToolPhase::Aiming || self.actions_used >= actions {
            return false;
        }
        self.actions_used = self.actions_used.wrapping_add(1);
        self.remaining = 1;
        self.phase = TerrainToolPhase::Before;
        true
    }

    ///420830/420c80/420df0. Subkinds7/11/16 have no pre/post animation gate.
    ///The original compares the OLD countdown with zero.
    pub fn control(&mut self, active: bool, actions: i32) -> TerrainToolControl {
        match self.phase {
            TerrainToolPhase::Before => {
                let old = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if old == 0 {
                    TerrainToolControl::Fire
                } else {
                    TerrainToolControl::None
                }
            }
            TerrainToolPhase::After => {
                let old = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if old == 0 {
                    self.phase = TerrainToolPhase::Finishing;
                    TerrainToolControl::Finishing
                } else {
                    TerrainToolControl::None
                }
            }
            TerrainToolPhase::Finishing => {
                if active && self.actions_used < actions {
                    self.phase = TerrainToolPhase::Aiming;
                    TerrainToolControl::Aiming
                } else {
                    self.phase = TerrainToolPhase::Retired;
                    TerrainToolControl::Retired
                }
            }
            _ => TerrainToolControl::None,
        }
    }

    pub fn dispatched(&mut self, id: TerrainToolId, actual_mode: u32) {
        if id.actor_mode() == Some(actual_mode) {
            self.phase = TerrainToolPhase::Actor;
        } else if actual_mode == 0x69 {
            self.actor_finished();
        } else {
            self.interrupt();
        }
    }

    pub fn actor_finished(&mut self) {
        self.phase = TerrainToolPhase::After;
        self.remaining = 0;
    }

    pub fn interrupt(&mut self) {
        self.phase = TerrainToolPhase::Retired;
        self.remaining = 0;
    }

    ///423490's second press in6e/71 exits to65 through the common mode owner.
    pub fn can_stop(self, actual_mode: u32, id: TerrainToolId) -> bool {
        self.phase == TerrainToolPhase::Actor && id.actor_mode() == Some(actual_mode)
    }

    pub const fn can_change_weapon(self) -> bool {
        self.actions_used <= 0 && matches!(self.phase, TerrainToolPhase::Aiming)
    }
}
