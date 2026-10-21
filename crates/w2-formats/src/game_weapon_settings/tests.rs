mod acceptance_tests;
use super::WeaponSettingTarget::*;
use super::*;
use crate::test_fixtures::{game_record, set_wep_word, wep};
use crate::weapon_scheme::WeaponSchemeWords;

fn game() -> Vec<u8> {
    let mut bytes = game_record(0);
    bytes[0xbab] = 10;
    bytes[0xc10] = 20;
    bytes
}

/// Assert `(selector, offset)` descriptor reads; `None` means no stored setting.
fn expect_descriptors(settings: &GameWeaponSettings, expected: &[(u8, u16, Option<u32>)]) {
    for &(selector, offset, value) in expected {
        let target = Descriptor { selector, offset };
        assert_eq!(settings.value(target), value, "{target:?}");
    }
}

#[test]
fn independent_native_reads_preserve_signed_retreat_width_and_distinct_fire_transforms() {
    let mut bytes = game();
    bytes[0xaa4] = 9;
    bytes[0xaa5] = 73;
    bytes[0xaa6] = 5;
    bytes[0xaa8] = 255;
    bytes[0xaaa] = 199;
    bytes[0xab6..0xab8].copy_from_slice(&[0x34, 0xf2]);
    bytes[0xbaa] = 255;
    bytes[0xbab] = 3;
    bytes[0xc0f] = 1;
    bytes[0xc10] = 7;
    let before = bytes.clone();
    let settings =
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap();
    for (target, value) in [
        (Delay { selector: 1 }, 9),
        (CrateWeight { selector: 1 }, 73),
        (CrateQuantity { selector: 1 }, 5),
    ] {
        assert_eq!(settings.value(target), Some(value));
    }
    expect_descriptors(
        &settings,
        &[
            (1, 0x58, Some((-1000_i32) as u32)),
            (1, 0x84, Some(199)),
            (2, 0xfc, Some(0xf234)),
            (23, 0x130, Some(3333)),
            (23, 0x134, Some(12750)),
            (37, 0x120, Some(1428)),
            (37, 0x124, Some(50)),
        ],
    );
    assert_eq!(bytes, before);
}

#[test]
fn zero_divisors_are_diagnostic_before_an_owned_setting_view_is_returned() {
    let mut bytes = game();
    bytes[0xbab] = 0;
    bytes[0xc10] = 0;
    let before = bytes.clone();
    assert_eq!(
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()),
        Err(GameWeaponSettingsError { game_offset: 0xbab })
    );
    assert_eq!(bytes, before);
    bytes[0xbab] = 1;
    assert_eq!(
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()),
        Err(GameWeaponSettingsError { game_offset: 0xc10 })
    );
    bytes[0xc10] = 255;
    let settings =
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap();
    expect_descriptors(
        &settings,
        &[(23, 0x130, Some(10000)), (37, 0x120, Some(39))],
    );
}

#[test]
fn each_consumer_read_has_a_proved_frontend_store_without_using_game_holes_or_defaults() {
    let mut wep = wep(0x80);
    for (row, word, value) in [
        (0, 2, 10_u32),
        (1, 11, 0xffff1234),
        (20, 21, 200),
        (7, 21, 10),
    ] {
        set_wep_word(&mut wep, row, word, value);
    }
    let before = wep.clone();
    let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&wep).unwrap());
    let settings = GameWeaponSettings::from_projection(&projection).unwrap();
    expect_descriptors(
        &settings,
        &[
            (1, 0x58, Some((-1000_i32) as u32)),
            (2, 0xfc, Some(0x1234)),
            (23, 0x130, Some(50)),
            (37, 0x120, Some(1000)),
        ],
    );
    let mut bytes = game();
    for (offset, value) in projection.game_spans() {
        bytes[offset..offset + value.len()].copy_from_slice(value);
    }
    let from_game =
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap();
    assert_eq!(settings, from_game);
    assert_eq!(wep, before);
}

#[test]
fn setting_ownership_domains_and_unwritten_targets_remain_separate() {
    let settings = {
        let bytes = game();
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap()
    };
    let mut counts = [0; 4];
    let mut keys = std::collections::HashSet::new();
    for setting in settings.settings() {
        assert!((0xaa4..=0xc32).contains(&setting.game_offset));
        let (domain, selector, offset) = match setting.target {
            Descriptor { selector, offset } => {
                assert!(offset < 480 && offset % 4 == 0);
                (0, selector, offset)
            }
            Delay { selector } => (1, selector, 0),
            CrateWeight { selector } => (2, selector, 0),
            CrateQuantity { selector } => (3, selector, 0),
        };
        assert!(selector < 49);
        assert!(keys.insert((domain, selector, offset)));
        counts[domain] += 1;
    }
    assert_eq!(counts, [245, 38, 38, 38]);
    assert_eq!(settings.settings().len(), 359);
    assert_eq!(settings.value(Delay { selector: 0 }), None);
    expect_descriptors(
        &settings,
        &[(1, 0x64, None), (255, 0x58, None), (1, u16::MAX, None)],
    );
}
