use super::{ContactError, KamikazeAction, MeleeId, MeleeProfile};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeleePhase {
    #[default]
    Aiming,
    Before,
    Actor,
    After,
    Finishing,
    Retired,
}

/// Continuation of the existing selected actor's action. No inventory, health,
/// movement or RNG is retained here. The common owner snapshots these fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeleeAction {
    pub phase: MeleePhase,
    pub actions_used: i32,
    /// Actor278 previous-value countdown, separate from provider animation.
    pub remaining: i32,
    pub kamikaze: KamikazeAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeleeControl {
    None,
    ///420830 appends7e after the initial7b animation, without firing yet.
    KamikazeLaunchPose,
    Fire,
    Finishing,
    Aiming,
    Retired,
}

impl MeleeAction {
    /// Common active/stock/ready guards run before this423490 transition.
    /// All five kind4 attacks enter69 on press, without a charged release.
    pub fn begin(&mut self, actions: i32) -> bool {
        if self.phase != MeleePhase::Aiming || self.actions_used >= actions {
            return false;
        }
        self.actions_used = self.actions_used.wrapping_add(1);
        self.remaining = 1;
        self.phase = MeleePhase::Before;
        true
    }

    pub fn control(
        &mut self,
        id: MeleeId,
        provider_resource: u32,
        provider_phase: i32,
        active: bool,
        actions: i32,
    ) -> MeleeControl {
        match self.phase {
            MeleePhase::Aiming | MeleePhase::Retired | MeleePhase::Actor => MeleeControl::None,
            MeleePhase::Before => {
                if id != MeleeId::BaseballBat && provider_phase < 0x10000 {
                    return MeleeControl::None;
                }
                if id == MeleeId::Kamikaze && provider_resource == 0x7b {
                    return MeleeControl::KamikazeLaunchPose;
                }
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    MeleeControl::Fire
                } else {
                    MeleeControl::None
                }
            }
            MeleePhase::After => {
                if matches!(id, MeleeId::FirePunch | MeleeId::DragonBall)
                    && provider_phase < 0x10000
                {
                    return MeleeControl::None;
                }
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    self.phase = MeleePhase::Finishing;
                    MeleeControl::Finishing
                } else {
                    MeleeControl::None
                }
            }
            MeleePhase::Finishing => {
                if active && self.actions_used < actions {
                    self.phase = MeleePhase::Aiming;
                    MeleeControl::Aiming
                } else {
                    self.phase = MeleePhase::Retired;
                    MeleeControl::Retired
                }
            }
        }
    }

    /// The synchronous factory can replace69 with6c/6d or an incoming hit's
    /// mode. Preserve that actual result before choosing the next continuation.
    pub fn dispatched(&mut self, profile: MeleeProfile, actual_mode: u32) {
        let id = profile.id();
        if (id == MeleeId::FirePunch && actual_mode == 0x6c)
            || (id == MeleeId::Kamikaze && actual_mode == 0x6d)
        {
            self.phase = MeleePhase::Actor;
            if let MeleeProfile::Kamikaze(profile) = profile {
                self.kamikaze = KamikazeAction::new(profile);
            }
        } else if actual_mode == 0x69 {
            self.actor_finished(id);
        } else {
            self.interrupt();
        }
    }

    /// Fire Punch's principal enters6a through the same actor/provider owner.
    /// This is called once at that transition, never as another actor tick.
    pub fn actor_finished(&mut self, id: MeleeId) {
        self.phase = MeleePhase::After;
        self.remaining = if id == MeleeId::BaseballBat { 25 } else { 0 };
    }

    pub fn interrupt(&mut self) {
        self.phase = MeleePhase::Retired;
        self.remaining = 0;
    }

    pub const fn can_change_weapon(self) -> bool {
        self.actions_used <= 0 && matches!(self.phase, MeleePhase::Aiming)
    }
}

impl MeleeId {
    ///424460 held aiming, using the same actor's1a8/1ac repeat gates.
    /// The ordinary common prefix decrements these timers once per visit.
    /// `up` increases220 (common1c4); `down` decreases it (common1c8).
    pub fn adjust_aim(
        self,
        aim: i32,
        up: bool,
        down: bool,
        common: &mut crate::movement_common::CommonControlWords,
    ) -> Result<i32, ContactError> {
        if !(0..=0x10000).contains(&aim) {
            return Err(ContactError::Aim);
        }
        if up == down {
            return Ok(aim);
        }
        let mut result = aim;
        match self {
            Self::Kamikaze => {
                if down && common.word_1ac == 0 {
                    common.word_1ac = 16;
                    result = result.wrapping_sub(0x4000);
                } else if up && common.word_1a8 == 0 {
                    common.word_1a8 = 16;
                    result = result.wrapping_add(0x4000);
                }
                // Original shifts LOW32 left2 then divides signed by4.
                result = (result.wrapping_add(0x2000) & !0x3fff).wrapping_mul(4) / 4;
            }
            Self::BaseballBat => {
                result = result
                    .wrapping_add(if up { 0x200 } else { -0x200 })
                    .clamp(0x8000, 0xd999);
            }
            //424460 returns directly for these non-aimable kind4 subkinds.
            Self::FirePunch | Self::DragonBall | Self::Prod => return Ok(aim),
        }
        result = ((result.wrapping_shl(7) >> 16).wrapping_mul(65536)) / 128;
        Ok(result.clamp(0, 0x10000))
    }

    pub const fn aim_resource(self) -> u32 {
        match self {
            Self::FirePunch | Self::DragonBall | Self::Kamikaze => 0x141,
            Self::BaseballBat => 0x9a,
            Self::Prod => 0x109,
        }
    }

    pub const fn draw_resource(self) -> Option<u32> {
        if matches!(self, Self::BaseballBat) {
            Some(0x97)
        } else {
            None
        }
    }

    /// None retains the Bat's aimed9a. Prod appends123 to its retained109;
    /// the other three clear the provider before installing this resource.
    pub const fn before_resource(self) -> Option<u32> {
        match self {
            Self::FirePunch => Some(0x14e),
            Self::DragonBall => Some(0x144),
            Self::Kamikaze => Some(0x7b),
            Self::Prod => Some(0x123),
            Self::BaseballBat => None,
        }
    }

    pub const fn before_clears(self) -> bool {
        matches!(self, Self::FirePunch | Self::DragonBall | Self::Kamikaze)
    }

    pub const fn before_bank_cue(self) -> Option<u32> {
        match self {
            Self::FirePunch => Some(10),
            Self::DragonBall => Some(15),
            Self::Kamikaze => Some(28),
            Self::Prod | Self::BaseballBat => None,
        }
    }

    pub const fn after_resource(self) -> Option<u32> {
        match self {
            Self::FirePunch => Some(0x153),
            Self::DragonBall => Some(0x147),
            Self::BaseballBat => Some(0x9d),
            Self::Prod | Self::Kamikaze => None,
        }
    }

    ///420060 initial aim policy, before the common512-unit quantization.
    pub fn prepared_aim(self, aim: i32) -> Result<i32, ContactError> {
        if !(0..=0x10000).contains(&aim) {
            return Err(ContactError::Aim);
        }
        let aim = match self {
            Self::BaseballBat => aim.clamp(0x8000, 0xd999),
            Self::Kamikaze => aim.wrapping_add(0x2000) & !0x3fff,
            _ => aim,
        };
        Ok((aim >> 9) << 9)
    }
}
