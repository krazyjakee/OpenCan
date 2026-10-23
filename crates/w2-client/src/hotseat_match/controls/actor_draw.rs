//! Retained class2 display cells, consumed at their actual actor queue visits.
//! 41a9a0/3ed smooths fractions before idle recovery; 41d3c0/3ea advances the
//! independent idle counter and424330 aim blend. No presentation clock or RNG.

use w2_sim::fixed_word::fixed_mul;

const ONE: i32 = 0x1_0000;
const FRACTION_RATE: i32 = 0x0ccc;
const MINIMUM_STEP: i32 = 0x020c;

///The actual41a540 feedback operands, captured at the producing actor visit.
///Text/fonts and45bd70's per-view stock visibility belong to the existing
///caption consumer. This never reads newer inventory or presentation clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorStatus {
    pub physical: u32,
    pub selected_stock: i32,
    pub fuse_seconds: Option<i32>,
    pub high_bounce: Option<bool>,
    pub quantity: Option<i32>,
}

impl ActorStatus {
    ///403db0 outputs1/2/8 select independent suffixes. The first/eighth
    ///priority used by the numeric input producer is absent from41a540.
    pub(in crate::hotseat_match) const fn from_retained(
        physical: u32,
        selected_stock: i32,
        raw_fuse: i32,
        raw_bounce: u32,
        quantity: i32,
        flags: [bool; 3],
    ) -> Self {
        Self {
            physical,
            selected_stock,
            fuse_seconds: if flags[0] {
                Some(raw_fuse.wrapping_add(1))
            } else {
                None
            },
            high_bounce: if flags[1] {
                Some(raw_bounce != 0)
            } else {
                None
            },
            quantity: if flags[2] { Some(quantity) } else { None },
        }
    }

    ///Only the positive selected16c suffix is private.45bd70 never hides
    ///the weapon name, timer, bounce or selected298 quantity suffixes.
    pub(in crate::hotseat_match) const fn stock_for_view(self, visible: bool) -> Option<i32> {
        if self.selected_stock > 0 && visible {
            Some(self.selected_stock)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct ActorDrawState {
    pub(in crate::hotseat_match) label_304: i32,
    pub(in crate::hotseat_match) cursor_2fc: i32,
    pub(in crate::hotseat_match) target_label_308: i32,
    pub(in crate::hotseat_match) target_cursor_300: i32,
    pub(in crate::hotseat_match) idle_15c: i32,
    pub(in crate::hotseat_match) aim_244: i32,
    ///Actor+288, the 0x41d150 standing-fidget countdown; constructor zero.
    pub(in crate::hotseat_match) fidget_288: i32,
    ///Actor+2da as its403ca0 unsigned decimal source: the415bf0 pending
    ///damage that41a7a8 formats when the hit is acknowledged.41a460 draws it.
    pub(in crate::hotseat_match) notice_2da: u32,
}

impl Default for ActorDrawState {
    fn default() -> Self {
        Self::new()
    }
}

impl ActorDrawState {
    ///418880 creates the two endpoint pairs;417ea0 initializes244 to8000
    ///and the allocated idle counter is zero. Raw words remain independent.
    pub(in crate::hotseat_match) const fn new() -> Self {
        Self {
            label_304: ONE,
            cursor_2fc: 0,
            target_label_308: ONE,
            target_cursor_300: 0,
            idle_15c: 0,
            aim_244: 0x8000,
            fidget_288: 0,
            notice_2da: 0,
        }
    }

    ///Only the admitted original input prefix calls this. It does not snap
    ///the currently displayed fractions or change the separately blended aim.
    pub(in crate::hotseat_match) fn input_prefix(&mut self) {
        self.target_label_308 = 0;
        self.target_cursor_300 = 0;
        self.idle_15c = 0;
    }

    pub(in crate::hotseat_match) fn activate(&mut self) {
        self.target_label_308 = ONE;
        self.target_cursor_300 = ONE;
    }

    pub(in crate::hotseat_match) fn retire(&mut self) {
        self.target_label_308 = ONE;
        self.target_cursor_300 = 0;
    }

    ///Actual3ed only. The caller supplies controlled13c!=0, tool140==0,
    ///the full415ed0 roster result==0 and the exact virtualF0 result==0.
    ///Normal label mode is the retained immutable0 profile. Restore targets
    ///AFTER both fractions have moved; newly restored targets wait until3ed.
    pub(in crate::hotseat_match) fn base_event(&mut self, idle_eligible: bool) -> bool {
        self.label_304 = approach(self.label_304, self.target_label_308);
        self.cursor_2fc = approach(self.cursor_2fc, self.target_cursor_300);
        if idle_eligible && self.idle_15c >= 250 && (self.cursor_2fc == 0 || self.label_304 == 0) {
            self.activate();
            return true;
        }
        false
    }

    ///Actual3ea only. The same eligibility predicate gates15c's wrapping
    ///increment. This visit never advances either displayed fraction.
    pub(in crate::hotseat_match) fn advance_actor(&mut self, idle_eligible: bool) {
        if idle_eligible {
            self.idle_15c = self.idle_15c.wrapping_add(1);
        }
    }

    ///424330's244 branch at3ea: enabled is23c!=0 && selected168!=0.
    ///The rope owner separately advances240; neither update substitutes for
    ///the other. Each signed multiplication floors before the wrapping sum.
    pub(in crate::hotseat_match) fn advance_aim(&mut self, aim_220: i32, enabled: bool) -> i32 {
        if enabled {
            self.aim_244 = fixed_mul(aim_220, 0x3333).wrapping_add(fixed_mul(self.aim_244, 0xcccc));
        }
        self.aim_244
    }

    ///Stable raw-word order for the existing authoritative canonical owner:
    ///label,current cursor,label target,cursor target,idle,display aim,
    ///fidget countdown, damage notice.
    pub(in crate::hotseat_match) const fn canonical_words(&self) -> [u32; 8] {
        [
            self.label_304 as u32,
            self.cursor_2fc as u32,
            self.target_label_308 as u32,
            self.target_cursor_300 as u32,
            self.idle_15c as u32,
            self.aim_244 as u32,
            self.fidget_288 as u32,
            self.notice_2da,
        ]
    }
}

fn approach(current: i32, target: i32) -> i32 {
    let delta = target.wrapping_sub(current);
    let mut step = fixed_mul(delta, FRACTION_RATE);
    //CDQ/XOR/SUB followed by signed JLE keeps MIN negative. Using unsigned
    //abs or a saturating difference would change the original endpoint branch.
    if delta.wrapping_abs() <= MINIMUM_STEP {
        return target;
    }
    if step.wrapping_abs() < MINIMUM_STEP {
        step = if step < 0 {
            -MINIMUM_STEP
        } else {
            MINIMUM_STEP
        };
    }
    current.wrapping_add(step)
}
