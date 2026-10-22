use super::spread::aim_direction;
use super::*;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};

mod action;
mod contact;
mod shot;

#[test]
fn physical_identity_has_no_full_word_or_label_derived_alias() {
    for (id, raw, kind, label) in [
        (FirearmId::Shotgun, 9, 5, "Shotgun"),
        (FirearmId::Handgun, 10, 6, "Handgun"),
        (FirearmId::Uzi, 11, 1, "Uzi"),
        (FirearmId::Minigun, 12, 4, "Minigun"),
    ] {
        assert_eq!(FirearmId::from_raw(raw), Some(id));
        assert_eq!(
            (id.raw(), id.discriminators(), id.label()),
            (raw, [1, kind, 1], label)
        );
        assert_eq!(FirearmId::from_raw(raw | 0x10000), None);
    }
    for raw in [0, 1, 8, 13, u32::MAX] {
        assert_eq!(FirearmId::from_raw(raw), None);
    }
}

#[test]
fn selected_original_preludes_keep_global_loop_effect_and_facing_puff_identity() {
    for (id, sound, puff_resource) in [
        (FirearmId::Uzi, FirearmSound::Loop(0x1002e), 0x292),
        (FirearmId::Minigun, FirearmSound::Loop(0x1002f), 0x292),
        (FirearmId::Shotgun, FirearmSound::Effect(0x30), 0x296),
        (FirearmId::Handgun, FirearmSound::Effect(0x32), 0x292),
    ] {
        assert_eq!(
            id.prelude(),
            FirearmPrelude {
                sound,
                puff_resource
            }
        );
    }
}

#[test]
fn spread_uses_signed_wrapping_product_then_truncates_toward_zero() {
    assert_eq!(spread_phase(0, 0), 0);
    assert_eq!(spread_phase(20, 0), -1820);
    assert_eq!(spread_phase(20, 0xffff), 1820);
    assert_eq!(spread_phase(5, 0x7fff), 0);
    assert_eq!(spread_phase(5, 0x8001), 0);
    assert_eq!(spread_phase(360, 0), -32768);
    assert_eq!(spread_phase(360, 0xffff), 32767);
    assert_eq!(spread_phase(0x10000, 0), i32::MIN / 360);
    assert_eq!(spread_phase(20, 0xabcd_ffff), spread_phase(20, 0xffff));
}

#[test]
fn reflection_uses_the_packet_y_convention() {
    for (aim, facing, expected) in [
        (0x8000, 1, MotionVelocity { x: 65536, y: 0 }),
        (0x8000, -1, MotionVelocity { x: -65536, y: 0 }),
        (0, 1, MotionVelocity { x: 0, y: 65536 }),
        (0x10000, 1, MotionVelocity { x: 0, y: -65536 }),
    ] {
        assert_eq!(aim_direction(aim, facing, 0, 0x1234), expected);
    }
}

#[test]
fn ejected_case_words_follow_423f7a() {
    let position = crate::ground_step::GroundPosition::new(0x64_0000, 0x32_0000);
    let shotgun = FirearmId::Shotgun.prelude();
    // Facing right: the case flies left, mirrored sprite, Y drawn first.
    let words = shotgun.puff_words(position, 1, 0x3d70, 0xdead_8000, 0xbeef_c000);
    assert_eq!(
        words,
        [
            0x60000,
            0x64_0000,
            0x32_0000,
            0,
            (0xc000 - 0x18000_i32) as u32,
            (0x8000 - 0x18000_i32) as u32,
            0,
            0x3d70,
            0x296 | 0x40000,
            0,
            0xa0000,
            0x1999,
        ]
    );
    let handgun = FirearmId::Handgun.prelude();
    let words = handgun.puff_words(position, -1, 0x3d70, 0, 0);
    assert_eq!(words[4], 0x18000);
    assert_eq!(words[5], (-0x18000_i32) as u32);
    assert_eq!(words[8], 0x292);
}
