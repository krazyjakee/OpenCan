///420060 restricted to actual descriptor4/5/0. Provider resources are original
///IDs, not guessed filenames, and still require the real prepared resource map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeAimPlan {
    pub aim_220: i32,
    pub preceding_resource: Option<u32>,
    pub resource: u32,
    pub provider_phase: u32,
}

fn quantize(value: i32) -> i32 {
    let units = value.wrapping_shl(7) >> 16;
    let expanded = units.wrapping_mul(0x10000);
    expanded.wrapping_add((expanded >> 31) & 0x7f) >> 7
}

///Charge21c is cleared by the normal caller even for old6b's early return.
///Other entries reset240 and set23c=1. Only old65 adds16b and its3333..10000
///clamp/quantization. The raw selected168==3 clamp remains separate, then the
///same signed common quantization occurs. No WEP length/difficulty defaults.
pub fn prepare_aim(old_mode: u32, aim: i32, selected_168: u32) -> Option<RopeAimPlan> {
    if old_mode == 0x6b {
        return None;
    }
    let mut aim = if old_mode == 0x65 {
        quantize(aim.clamp(0x3333, 0x10000))
    } else {
        aim
    };
    if selected_168 == 3 {
        aim = aim.clamp(0, 0xfc00);
    }
    Some(RopeAimPlan {
        aim_220: quantize(aim),
        preceding_resource: (old_mode == 0x65).then_some(0x16b),
        resource: 0x16e,
        provider_phase: 0x8000,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walking_entry_queues_the_real_resource_pair_and_clamps_before_quantization() {
        for (aim, expected) in [
            (i32::MIN, 0x3200),
            (-1, 0x3200),
            (0, 0x3200),
            (0x3333, 0x3200),
            (0x33ff, 0x3200),
            (0x3400, 0x3400),
            (0xffff, 0xfe00),
            (0x10000, 0x10000),
            (i32::MAX, 0x10000),
        ] {
            assert_eq!(
                prepare_aim(0x65, aim, 29),
                Some(RopeAimPlan {
                    aim_220: expected,
                    preceding_resource: Some(0x16b),
                    resource: 0x16e,
                    provider_phase: 0x8000
                })
            );
        }
    }
    #[test]
    fn selected_three_and_old6b_are_exact_raw_guards_and_not_generic_aim_limits() {
        for selected in [0, 3, 29, 0x10003, u32::MAX] {
            assert_eq!(prepare_aim(0x6b, i32::MIN, selected), None);
            let plan = prepare_aim(0x67, 0x10000, selected).unwrap();
            assert_eq!(plan.aim_220, if selected == 3 { 0xfc00 } else { 0x10000 });
            assert_eq!(plan.preceding_resource, None);
        }
    }
    #[test]
    fn signed_quantization_keeps_source_wrap_and_arithmetic_shift_boundaries() {
        for (aim, expected) in [
            (-1, -512),
            (-511, -512),
            (-512, -512),
            (-513, -1024),
            (1, 0),
            (511, 0),
            (512, 512),
            (i32::MIN, 0),
            (i32::MAX, -512),
        ] {
            assert_eq!(prepare_aim(0x66, aim, 29).unwrap().aim_220, expected);
        }
    }
}
