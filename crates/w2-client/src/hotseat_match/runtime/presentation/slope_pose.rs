//! Original41c0c0 draw-row variants: flat, uphill (+1) and downhill (+2).
//! Presentation only: reads committed actor words and never feeds simulation.

///Rows whose41c418 byte (indexed by id-0xe) selects the41c16f slope case.
///Every other row in0xe..=0x1b6 is drawn unchanged, except41c187's torch.
const SLOPE_FAMILIES: [u16; 131] = [
    0xe, 0x18, 0x1f, 0x22, 0x25, 0x28, 0x2b, 0x30, 0x33, 0x36, 0x39, 0x3c, 0x3f, 0x42, 0x45, 0x48,
    0x4b, 0x4e, 0x51, 0x54, 0x57, 0x5a, 0x5e, 0x61, 0x64, 0x67, 0x6a, 0x6d, 0x70, 0x78, 0x7b, 0x84,
    0x87, 0x8a, 0x8d, 0x90, 0x94, 0x97, 0x9a, 0x9d, 0xa0, 0xa3, 0xa6, 0xa9, 0xac, 0xaf, 0xb2, 0xb5,
    0xb8, 0xbb, 0xbe, 0xc1, 0xc4, 0xc7, 0xca, 0xcd, 0xd0, 0xd3, 0xd6, 0xd9, 0xdc, 0xdf, 0xe2, 0xe5,
    0xe8, 0xeb, 0xee, 0xf1, 0xf4, 0xf7, 0xfa, 0xfd, 0x100, 0x103, 0x109, 0x10c, 0x10f, 0x112,
    0x115, 0x11a, 0x11d, 0x120, 0x123, 0x126, 0x129, 0x12c, 0x12f, 0x132, 0x135, 0x138, 0x13b,
    0x13e, 0x141, 0x144, 0x147, 0x14b, 0x14e, 0x153, 0x156, 0x159, 0x15c, 0x15f, 0x162, 0x165,
    0x168, 0x16b, 0x16e, 0x171, 0x174, 0x177, 0x17a, 0x17d, 0x180, 0x183, 0x186, 0x189, 0x18c,
    0x18f, 0x192, 0x195, 0x198, 0x19b, 0x19e, 0x1a1, 0x1a4, 0x1a7, 0x1aa, 0x1ad, 0x1b0, 0x1b3,
    0x1b6,
];

///wbloww: the only41c187 row, chosen by aim rather than ground.
const TORCH_WORKING: u32 = 0x73;

fn has_variants(resource: u32) -> bool {
    resource == TORCH_WORKING
        || u16::try_from(resource).is_ok_and(|row| SLOPE_FAMILIES.binary_search(&row).is_ok())
}

///41c153..41c1b6 before the 0x40000 mirror. `slope_1a4` is the actor's
///41e12e latch: -1 once facing*ground-angle is below -0x547a (facing uphill),
///+1 above +0x547a (facing downhill), back to 0 when the product's sign
///returns. Torch rows clamp (220*6+0x8000)>>16 to 2..=4 (42c6b0).
pub(in crate::hotseat_match) fn drawn_resource(resource: u32, slope_1a4: i32, aim_220: i32) -> u32 {
    if resource == TORCH_WORKING {
        return match (aim_220.wrapping_mul(6).wrapping_add(0x8000) >> 16).clamp(2, 4) {
            4 => resource + 1,
            2 => resource + 2,
            _ => resource,
        };
    }
    if !has_variants(resource) {
        return resource;
    }
    match slope_1a4.signum() {
        -1 => resource + 1,
        1 => resource + 2,
        _ => resource,
    }
}

///The4496e0 Gfx rows registered at +1/+2 of a family. The registration
///table, not a filename rule, names them (0x115 registers one file thrice).
pub(in crate::hotseat_match) fn variant_bindings(
    resource: u32,
) -> impl Iterator<Item = (u32, String)> {
    let rows = if has_variants(resource) {
        [resource + 1, resource + 2]
    } else {
        [u32::MAX; 2]
    };
    rows.into_iter().filter_map(|row| {
        super::environment::GRAPHICS
            .iter()
            .find(|&&(id, _, _)| id == row)
            .map(|&(id, name, _)| (id, format!(r"data\spr\{name}")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    ///Mirror of the w2_sim::control_reconcile latch from a flat (0) state,
    ///so each case reads as facing x ground slope -> drawn row.
    fn latch_from_flat(facing: i32, angle: i32) -> i32 {
        let product = facing.wrapping_mul(angle);
        if product > 0x547a {
            1
        } else if product < -0x547a {
            -1
        } else {
            0
        }
    }

    #[test]
    fn walking_picks_flat_up_or_down_from_facing_and_ground_angle() {
        //ground_angle is +dy/dx with Y down: negative rises to the right.
        let rising_right = -0x8000;
        for (facing, angle, expected) in [
            (1, rising_right, 0x26),
            (-1, rising_right, 0x27),
            (1, -rising_right, 0x27),
            (-1, -rising_right, 0x26),
            (1, 0, 0x25),
            (-1, 0, 0x25),
            (1, 0x547a, 0x25),
            (1, -0x547a, 0x25),
            (1, 0x547b, 0x27),
            (1, -0x547b, 0x26),
            (-1, 0x547b, 0x26),
            (-1, -0x547b, 0x27),
        ] {
            let latch = latch_from_flat(facing, angle);
            assert_eq!(
                drawn_resource(0x25, latch, 0x8000),
                expected,
                "facing {facing} angle {angle:#x}"
            );
        }
    }

    #[test]
    fn any_signed_latch_word_selects_by_sign_for_every_family() {
        for &family in &SLOPE_FAMILIES {
            let family = u32::from(family);
            for (latch, offset) in [(0, 0), (-1, 1), (i32::MIN, 1), (1, 2), (0x10001, 2)] {
                assert_eq!(drawn_resource(family, latch, 0), family + offset);
            }
        }
        //Idle, fidget and weapon poses share the walking rule.
        for (base, up, down) in [
            (0x28, 0x29, 0x2a),
            (0x30, 0x31, 0x32),
            (0x15c, 0x15d, 0x15e),
        ] {
            assert_eq!(drawn_resource(base, -1, 0), up);
            assert_eq!(drawn_resource(base, 1, 0), down);
        }
    }

    #[test]
    fn rows_outside_the_slope_case_are_unchanged() {
        //wroll, wfly1, wflyup..wbackflp, wdrown, wflydn alias, wbazu itself,
        //and rows outside the 0xe..=0x1b6 switch, including mirrored IDs.
        for resource in [
            0x17,
            0x12,
            0x1b,
            0x1c,
            0x1d,
            0x1e,
            0x11,
            0x2e,
            0x15d,
            0xd,
            0x1b7,
            0x25 | 0x40000,
        ] {
            for latch in [-1, 0, 1] {
                assert_eq!(drawn_resource(resource, latch, 0x8000), resource);
            }
        }
    }

    #[test]
    fn torch_uses_aim_thirds_and_ignores_the_slope_latch() {
        for (aim, expected) in [
            (0, 0x75),
            (27306, 0x75),
            (27307, 0x73),
            (0x8000, 0x73),
            (38229, 0x73),
            (38230, 0x74),
            (0x10000, 0x74),
        ] {
            for latch in [-1, 0, 1] {
                assert_eq!(drawn_resource(0x73, latch, aim), expected, "aim {aim}");
            }
        }
    }

    #[test]
    fn variant_bindings_follow_registration_rows() {
        assert_eq!(
            variant_bindings(0x25).collect::<Vec<_>>(),
            [
                (0x26, r"data\spr\wwalku.spr".to_owned()),
                (0x27, r"data\spr\wwalkd.spr".to_owned()),
            ]
        );
        assert_eq!(
            variant_bindings(0x73).map(|(id, _)| id).collect::<Vec<_>>(),
            [0x74, 0x75]
        );
        assert_eq!(variant_bindings(0x17).count(), 0);
        for &family in &SLOPE_FAMILIES {
            assert_eq!(
                variant_bindings(u32::from(family)).count(),
                2,
                "{family:#x}"
            );
        }
    }
}
