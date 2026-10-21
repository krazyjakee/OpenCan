use super::{FirearmId, FirearmProfile};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FirearmPhase {
    #[default]
    Aiming,
    Before,
    After,
    Finishing,
    Retired,
}

/// Per-physical-actor continuation only. Inventory and selected weapon remain
/// the existing MatchControls owner's cells. Snapshot every field for replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirearmAction {
    pub phase: FirearmPhase,
    /// Actor258: manual triggers, retained between shotgun's two actions.
    pub actions_used: i32,
    /// Actor264/268: ordinal and configured total within one automatic burst.
    pub shot: i32,
    pub shots: i32,
    /// Actor278 and26c respectively; both are signed previous-value counters.
    pub remaining: i32,
    pub repeat_remaining_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirearmControl {
    None,
    /// Replace only provider resource/phase; still actor state69.
    Reloaded,
    Fire,
    Before,
    Aiming,
    Finishing,
    Retired,
}

impl FirearmAction {
    /// Called only after the common active/ready/stock/state guards. A firearm
    /// enters69 immediately and consumes no class1/mode2 charging-voice draw.
    pub fn begin(&mut self, profile: FirearmProfile) -> bool {
        if self.phase != FirearmPhase::Aiming || self.actions_used >= profile.actions {
            return false;
        }
        self.actions_used += 1;
        self.shot = 1;
        self.shots = profile.shots;
        self.before(profile);
        true
    }

    fn before(&mut self, profile: FirearmProfile) {
        self.phase = FirearmPhase::Before;
        self.remaining = if profile.id == FirearmId::Shotgun {
            20
        } else {
            1
        };
        self.repeat_remaining_ms = profile.repeat_delay_ms;
    }

    /// Actor-control visit420830/420c80/420df0. Fire remains synchronous:
    /// dispatch its complete shot before calling shot_dispatched and before
    /// advancing another physical actor. Errors roll back the enclosing tick.
    pub fn control(
        &mut self,
        profile: FirearmProfile,
        provider_resource: u32,
        active: bool,
    ) -> FirearmControl {
        match self.phase {
            FirearmPhase::Aiming | FirearmPhase::Retired => FirearmControl::None,
            FirearmPhase::Before => {
                let mut reloaded = false;
                if profile.id == FirearmId::Shotgun && provider_resource == 0x18c {
                    let previous = self.remaining;
                    self.remaining = self.remaining.wrapping_sub(1);
                    if previous != 0 {
                        return FirearmControl::None;
                    }
                    self.remaining = 25;
                    reloaded = true;
                }
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    FirearmControl::Fire
                } else if reloaded {
                    FirearmControl::Reloaded
                } else {
                    FirearmControl::None
                }
            }
            FirearmPhase::After => {
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    self.phase = FirearmPhase::Finishing;
                    FirearmControl::Finishing
                } else {
                    FirearmControl::None
                }
            }
            FirearmPhase::Finishing => {
                if self.shot < self.shots {
                    self.repeat_remaining_ms = self.repeat_remaining_ms.wrapping_sub(20);
                    if self.repeat_remaining_ms < 1 {
                        self.shot += 1;
                        self.before(profile);
                        return FirearmControl::Before;
                    }
                } else if active && self.actions_used < profile.actions {
                    self.phase = FirearmPhase::Aiming;
                    return FirearmControl::Aiming;
                } else {
                    self.phase = FirearmPhase::Retired;
                    return FirearmControl::Retired;
                }
                FirearmControl::None
            }
        }
    }

    /// Original420830 checks that the actor is STILL69 after synchronous
    /// dispatch. Self-hit/interruption must not overwrite the receiver's mode.
    pub fn shot_dispatched(&mut self, profile: FirearmProfile, still_prefire: bool) {
        if still_prefire {
            self.phase = FirearmPhase::After;
            self.remaining = profile.after_visits();
        } else {
            self.interrupt();
        }
    }

    /// The common owner flushes its armed424/425 ammo acknowledgement once.
    /// No unvisited burst shot, spread draw or delayed damage survives removal.
    pub fn interrupt(&mut self) {
        self.phase = FirearmPhase::Retired;
        self.remaining = 0;
        self.repeat_remaining_ms = 0;
    }

    pub const fn can_change_weapon(self) -> bool {
        self.actions_used <= 0 && matches!(self.phase, FirearmPhase::Aiming)
    }
}
