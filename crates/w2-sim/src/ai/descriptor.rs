use super::{CpuBallisticSearch, CpuProfile};
use crate::fixed_word::fixed_mul;

///Only descriptor cells actually read by the recovered CPU evaluators. The
///normal Setup owner joins checked initializer facts with GAME overrides.
pub const CPU_DESCRIPTOR_OFFSETS: [u16; 20] = [
    0x64, 0x68, 0x6c, 0x78, 0x7c, 0x88, 0x90, 0x98, 0x9c, 0xb0, 0xb8, 0xc0, 0x114, 0x11c, 0x124,
    0x12c, 0x13c, 0x14c, 0x1d8, 0x1dc,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuWeaponDescriptor {
    pub cells: [i32; 20],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuBallisticContext {
    pub physical: u8,
    pub own_team: u8,
    pub profile: CpuProfile,
    pub fuse: bool,
    pub environment_force: [i32; 2],
    pub ceiling: bool,
    pub solid_borders: bool,
}

impl CpuWeaponDescriptor {
    pub fn word(self, offset: u16) -> Option<i32> {
        CPU_DESCRIPTOR_OFFSETS
            .iter()
            .position(|&cell| cell == offset)
            .map(|index| self.cells[index])
    }

    ///456f30 is called with descriptor70 for ballistic/placed and80 for
    ///targeted weapons. Child contribution is a prediction weight, never a
    ///replacement for real child creation or damage.
    pub fn blast(self, secondary: bool) -> (i32, i32) {
        let (damage, flag, count, child) = if secondary {
            (0x98, 0x124, 0x12c, 0x14c)
        } else {
            (0x88, 0x114, 0x11c, 0x13c)
        };
        let mut power = self.word(damage).expect("CPU damage cell");
        let mut radius = power.wrapping_mul(2).wrapping_add(16);
        if self.word(flag) == Some(1) {
            power = power.wrapping_add(
                self.word(count)
                    .expect("CPU count cell")
                    .wrapping_mul(self.word(child).expect("CPU child damage cell")),
            );
            radius = radius.wrapping_mul(2);
        }
        (radius, power)
    }

    ///453bb0 uses the checked403db0 fuse flag first, then the actual7c bit,
    ///otherwise the descriptorc0 milliseconds. No physical-ID shortcut is
    ///substituted for a synthetic supported descriptor's inputs.
    pub fn ballistic_search(self, context: CpuBallisticContext) -> CpuBallisticSearch {
        let CpuBallisticContext {
            physical,
            own_team,
            profile,
            fuse,
            environment_force,
            ceiling,
            solid_borders,
        } = context;
        let (minimum_time, maximum_time, time_step, require_time_match) = if fuse {
            (0x10000, 0x50000, 0x10000, true)
        } else if self.word(0x7c).expect("CPU7c") & 0x40000 != 0 {
            (0x1999, 0x30000, 0x6666, false)
        } else {
            let time = self.word(0xc0).expect("CPUc0").wrapping_shl(16) / 1000;
            (time, time, 0x10000, true)
        };
        let percent = |value: i32, offset| {
            fixed_mul(
                value,
                self.word(offset).expect("CPU force cell").wrapping_shl(16) / 100,
            )
        };
        let (radius, power) = self.blast(false);
        let subtype = self.word(0x68).expect("CPU68");
        let aim_profile = self.word(0x114).expect("CPU114");
        CpuBallisticSearch {
            own_team,
            physical,
            profile,
            radius,
            power,
            force: [
                percent(environment_force[0], 0xb0),
                percent(environment_force[1], 0xb8),
            ],
            minimum_time,
            maximum_time,
            time_step,
            require_time_match,
            offset_launch: matches!(subtype, 3 | 7),
            //453660 forwards its timed-search flag as453150's final word:
            //a timed trial may finish without contact at its fuse deadline.
            air_detonation: require_time_match,
            ceiling,
            solid_borders,
            target_y_offset: if aim_profile == 1 { -0x280000 } else { 0x80000 },
            descending_checks: aim_profile == 2,
            allow_distant_impact: self.word(0x1dc).expect("CPU1dc") != 0,
        }
    }
}
