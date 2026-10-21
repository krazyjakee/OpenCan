/// The two independently clamped inputs of original CPU constructor `454e10`.
///
/// Only `skill` is derived from the team's negative CPU byte. The second input
/// comes from the team's retained `b4` word; it is not another difficulty name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuProfile {
    skill: u8,
    secondary: u8,
}

///The original team's independentB4/90 profile history. It belongs to the
///team across turns; a manual actor416/413 must not recreate or retire it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CpuTeamMemory {
    pub secondary: i32,
    pub no_begin_fire: bool,
}

impl CpuTeamMemory {
    ///40882f passes the oldB4 to454e10, then subtracts15 and floors at0.
    pub fn begin_turn(&mut self, cpu_byte: i8) -> Option<CpuProfile> {
        let profile = CpuProfile::from_team(cpu_byte, self.secondary)?;
        self.secondary = self.secondary.wrapping_sub(15).max(0);
        self.no_begin_fire = true;
        Some(profile)
    }

    ///407fc9 clears90 on the actual admitted TEAM407 prefix, before the
    ///actor's weapon-specific admission. A failed shot does not restore it.
    pub fn begin_fire(&mut self) {
        self.no_begin_fire = false;
    }

    ///408b80..408baf is TEAM416, not each manual actor-only416. An idle CPU
    ///turn adds40 toB4 capped100; it does not change the saved difficulty byte.
    pub fn finish_turn(&mut self, cpu_byte: i8) {
        if cpu_byte < 0 && self.no_begin_fire {
            self.secondary = self.secondary.wrapping_add(40).min(100);
        }
    }
}

impl CpuProfile {
    pub fn new(skill: i32, secondary: i32) -> Self {
        Self {
            skill: skill.clamp(0, 100) as u8,
            secondary: secondary.clamp(0, 100) as u8,
        }
    }

    /// Original team event `413` creates a task only for a negative CPU byte.
    pub fn from_team(cpu_byte: i8, secondary: i32) -> Option<Self> {
        (cpu_byte < 0).then(|| Self::new(-i32::from(cpu_byte), secondary))
    }

    pub const fn skill(self) -> u8 {
        self.skill
    }

    pub const fn secondary(self) -> u8 {
        self.secondary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_signed_cpu_admission_and_independent_constructor_clamps() {
        assert_eq!(CpuProfile::from_team(0, 0), None);
        assert_eq!(CpuProfile::from_team(1, 0), None);
        assert_eq!(CpuProfile::from_team(127, 0), None);
        assert_eq!(
            CpuProfile::from_team(-128, -1),
            Some(CpuProfile::new(100, 0))
        );
        assert_eq!(
            CpuProfile::from_team(-1, 150),
            Some(CpuProfile::new(1, 100))
        );
        assert_eq!(CpuProfile::new(-4, 73).skill(), 0);
        assert_eq!(CpuProfile::new(137, 73).secondary(), 73);
    }

    #[test]
    fn idle_turn_history_is_passed_before_decay_and_real_begin_fire_prevents_the_bonus() {
        let mut memory = CpuTeamMemory::default();
        assert_eq!(memory.begin_turn(-75), Some(CpuProfile::new(75, 0)));
        memory.finish_turn(-75);
        assert_eq!(memory.secondary, 40);
        assert_eq!(memory.begin_turn(-75), Some(CpuProfile::new(75, 40)));
        assert_eq!(memory.secondary, 25);
        memory.begin_fire();
        memory.finish_turn(-75);
        assert_eq!(memory.secondary, 25);
        assert_eq!(memory.begin_turn(-75), Some(CpuProfile::new(75, 25)));
        assert_eq!(memory.secondary, 10);
        memory.finish_turn(-75);
        assert_eq!(memory.secondary, 50);
    }
}
