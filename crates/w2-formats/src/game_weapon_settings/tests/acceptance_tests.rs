use crate::game_config::GameConfigRecord;
use crate::game_weapon_settings::{
    GAME_WEAPON_SETTING_COUNT, GameWeaponSetting, GameWeaponSettings, GameWeaponSettingsError,
    WeaponSettingConversion, WeaponSettingTarget,
};
use crate::test_fixtures::{game_record, set_wep_word, wep};
use crate::weapon_projection::WeaponProjection;
use crate::weapon_scheme::WeaponSchemeWords;
use std::collections::BTreeSet;

fn composition_wep() -> Vec<u8> {
    let mut bytes = wep(0x6d);
    // One raw word everywhere avoids unrelated zero divisors. These are
    // supported opaque stored bits, not asserted original defaults.
    for row in 0..38 {
        for word in 0..35 {
            set_wep_word(&mut bytes, row, word, 1);
        }
    }
    // Distinct, explicitly nonzero denominators in both recovered readers.
    set_wep_word(&mut bytes, 20, 21, 17);
    set_wep_word(&mut bytes, 7, 21, 29);
    bytes
}

fn composition_projection(wep: &[u8]) -> WeaponProjection {
    WeaponProjection::from_scheme(WeaponSchemeWords::parse(wep).unwrap())
}

fn composition_game(projection: &WeaponProjection) -> Vec<u8> {
    let mut bytes = game_record(0x6d);
    // Apply only explicit, public producer stores to a complete checked record.
    // All unlisted source bytes retain the synthetic sentinel.
    for (offset, value) in projection.game_spans() {
        bytes[offset..offset + value.len()].copy_from_slice(value);
    }
    bytes
}

fn composition_expect(
    settings: &GameWeaponSettings,
    game_offset: usize,
    target: WeaponSettingTarget,
    conversion: WeaponSettingConversion,
    value: u32,
) {
    assert_eq!(settings.value(target), Some(value));
    assert_eq!(
        settings.settings().find(|setting| setting.target == target),
        Some(GameWeaponSetting {
            game_offset,
            target,
            conversion,
            value
        }),
    );
}

#[test]
fn composed_boundaries_distinguish_signed_milliseconds_unsigned_scale_and_halfword_high_bytes() {
    use WeaponSettingConversion::{
        Inverse10000, Scale50, Signed8Milliseconds, Unsigned8, Unsigned8Milliseconds, Unsigned16,
    };
    use WeaponSettingTarget::{Delay, Descriptor};

    // Independent expected literals: neither READS nor STORES generates this
    // oracle. Fixed low byte0x34 isolates u16 high-byte changes from signed8.
    // Unsigned8, signed8*1000, unsigned8*1000, byte*50, and10000/byte must remain
    // separate conversions at the original reader's actual targets.
    for (byte, signed_ms, unsigned_ms, scaled, halfword, divisor, inverse) in [
        (0_u8, 0_u32, 0_u32, 0_u32, 0x0034_u16, 1_u32, 10000_u32),
        (127, 127000, 127000, 6350, 0x7f34, 3, 3333),
        (128, (-128000_i32) as u32, 128000, 6400, 0x8034, 7, 1428),
        (255, (-1000_i32) as u32, 255000, 12750, 0xff34, 255, 39),
    ] {
        let mut wep = composition_wep();
        set_wep_word(&mut wep, 0, 1, 0xabcd_0000 | u32::from(byte));
        set_wep_word(&mut wep, 0, 2, u32::from(byte));
        set_wep_word(&mut wep, 1, 11, 0xffff_0000 | u32::from(halfword));
        set_wep_word(&mut wep, 2, 19, 0xabcd_0000 | u32::from(byte));
        set_wep_word(&mut wep, 20, 22, 0xabcd_0000 | u32::from(byte));
        set_wep_word(&mut wep, 20, 21, divisor);
        let original_wep = wep.clone();
        let projection = composition_projection(&wep);
        let game = composition_game(&projection);
        let original_game = game.clone();
        let from_record =
            GameWeaponSettings::from_record(GameConfigRecord::parse(&game).unwrap()).unwrap();
        let from_projection = GameWeaponSettings::from_projection(&projection).unwrap();

        for settings in [&from_record, &from_projection] {
            composition_expect(
                settings,
                0xaa4,
                Delay { selector: 1 },
                Unsigned8,
                u32::from(byte),
            );
            composition_expect(
                settings,
                0xaa8,
                Descriptor {
                    selector: 1,
                    offset: 0x58,
                },
                Signed8Milliseconds,
                signed_ms,
            );
            composition_expect(
                settings,
                0xab6,
                Descriptor {
                    selector: 2,
                    offset: 0xfc,
                },
                Unsigned16,
                u32::from(halfword),
            );
            composition_expect(
                settings,
                0xade,
                Descriptor {
                    selector: 5,
                    offset: 0xc0,
                },
                Unsigned8Milliseconds,
                unsigned_ms,
            );
            composition_expect(
                settings,
                0xbaa,
                Descriptor {
                    selector: 23,
                    offset: 0x134,
                },
                Scale50,
                scaled,
            );
            composition_expect(
                settings,
                0xbab,
                Descriptor {
                    selector: 23,
                    offset: 0x130,
                },
                Inverse10000,
                inverse,
            );
        }
        assert_eq!(wep, original_wep);
        assert_eq!(game, original_game);
    }
    // Each loop iteration is dropped before the next; input fixtures and copies
    // total less than18KiB, not four retained complete-record collections.
}

#[test]
fn first_and_late_projected_zero_divisors_return_exact_errors_without_replacing_accepted_values() {
    use WeaponSettingConversion::Inverse10000;
    use WeaponSettingTarget::Descriptor;

    let accepted_source = composition_wep();
    let source_before = accepted_source.clone();
    let accepted_projection = composition_projection(&accepted_source);
    let accepted_game = composition_game(&accepted_projection);
    let game_before = accepted_game.clone();
    let accepted = GameWeaponSettings::from_projection(&accepted_projection).unwrap();
    let accepted_before = accepted.clone();
    composition_expect(
        &accepted,
        0xbab,
        Descriptor {
            selector: 23,
            offset: 0x130,
        },
        Inverse10000,
        588,
    );
    composition_expect(
        &accepted,
        0xc10,
        Descriptor {
            selector: 37,
            offset: 0x120,
        },
        Inverse10000,
        344,
    );

    // Nonzero u32=256 packs to zero. Failure is therefore at the actual GAME
    // conversion, after a complete successful checked WEP projection.
    // There are two actual denominator sites: test first, late, and both-zero
    // first-error precedence. The late case leaves hundreds of earlier reads
    // valid, yet must still return Err instead of a partial owned output.
    for (first, last, error_offset) in [
        (256_u32, 29_u32, 0xbab_usize),
        (17, 256, 0xc10),
        (256, 256, 0xbab),
    ] {
        let mut candidate_source = accepted_source.clone();
        set_wep_word(&mut candidate_source, 20, 21, first);
        set_wep_word(&mut candidate_source, 7, 21, last);
        let candidate_before = candidate_source.clone();
        let candidate_projection = composition_projection(&candidate_source);
        let candidate_game = composition_game(&candidate_projection);
        let candidate_game_before = candidate_game.clone();
        let error = GameWeaponSettingsError {
            game_offset: error_offset,
        };
        assert_eq!(
            GameWeaponSettings::from_projection(&candidate_projection),
            Err(error),
        );
        assert_eq!(
            GameWeaponSettings::from_record(GameConfigRecord::parse(&candidate_game).unwrap()),
            Err(error),
        );
        assert_eq!(candidate_source, candidate_before);
        assert_eq!(candidate_game, candidate_game_before);
        assert_eq!(accepted, accepted_before);
        assert_eq!(accepted_source, source_before);
        assert_eq!(accepted_game, game_before);

        // Valid retry of the same candidate data:257 packs to1, so both inverse
        // outputs are exactly10000. The original accepted owner is independent.
        set_wep_word(&mut candidate_source, 20, 21, 257);
        set_wep_word(&mut candidate_source, 7, 21, 257);
        let retry_projection = composition_projection(&candidate_source);
        let retry_game = composition_game(&retry_projection);
        let retry = GameWeaponSettings::from_projection(&retry_projection).unwrap();
        let retry_record =
            GameWeaponSettings::from_record(GameConfigRecord::parse(&retry_game).unwrap()).unwrap();
        for settings in [&retry, &retry_record] {
            composition_expect(
                settings,
                0xbab,
                Descriptor {
                    selector: 23,
                    offset: 0x130,
                },
                Inverse10000,
                10000,
            );
            composition_expect(
                settings,
                0xc10,
                Descriptor {
                    selector: 37,
                    offset: 0x120,
                },
                Inverse10000,
                10000,
            );
        }
        assert_eq!(accepted, accepted_before);
    }
    // Largest live input/copy combination is below48KiB. No installation API,
    // fake transaction or private Shell behavior is modeled: Err has no output.
}

#[test]
fn both_owned_paths_retain_all_target_identities_and_values_after_sources_mutate_and_drop() {
    use WeaponSettingConversion::{Unsigned8, Unsigned8Milliseconds, Unsigned16};
    use WeaponSettingTarget::{CrateQuantity, CrateWeight, Delay, Descriptor};

    let (record_owned, projection_owned, expected_entries) = {
        let mut wep = composition_wep();
        set_wep_word(&mut wep, 0, 1, 0xdead_00c7);
        set_wep_word(&mut wep, 1, 11, 0xface_8034);
        set_wep_word(&mut wep, 32, 19, 0xabcd_00fe);
        let original_wep = wep.clone();
        let projection = composition_projection(&wep);
        let mut game = composition_game(&projection);
        let original_game = game.clone();
        let record_owned =
            GameWeaponSettings::from_record(GameConfigRecord::parse(&game).unwrap()).unwrap();
        let projection_owned = GameWeaponSettings::from_projection(&projection).unwrap();
        assert_eq!(record_owned, projection_owned);
        assert_eq!(wep, original_wep);
        assert_eq!(game, original_game);
        let entries = record_owned.settings().collect::<Vec<_>>();

        wep.fill(0);
        game.fill(0xff);
        assert_eq!(record_owned.settings().collect::<Vec<_>>(), entries);
        assert_eq!(projection_owned.settings().collect::<Vec<_>>(), entries);
        (record_owned, projection_owned, entries)
    }; // Both mutable inputs and the intermediate projection now drop.

    assert_eq!(GAME_WEAPON_SETTING_COUNT, 359);
    assert_eq!(expected_entries.len(), 359);
    let mut identities = BTreeSet::new();
    for setting in &expected_entries {
        let identity = match setting.target {
            Descriptor { selector, offset } => (0_u8, selector, offset),
            Delay { selector } => (1, selector, 0),
            CrateWeight { selector } => (2, selector, 0),
            CrateQuantity { selector } => (3, selector, 0),
        };
        assert!(identities.insert(identity));
    }
    assert_eq!(identities.len(), 359);
    for settings in [&record_owned, &projection_owned] {
        assert_eq!(settings.settings().len(), 359);
        assert_eq!(settings.settings().collect::<Vec<_>>(), expected_entries);
        assert_eq!(
            settings.settings().next(),
            Some(GameWeaponSetting {
                game_offset: 0xaa4,
                target: Delay { selector: 1 },
                conversion: Unsigned8,
                value: 199,
            })
        );
        assert_eq!(
            settings.settings().next_back(),
            Some(GameWeaponSetting {
                game_offset: 0xc32,
                target: Descriptor {
                    selector: 42,
                    offset: 0xc0
                },
                conversion: Unsigned8Milliseconds,
                value: 254000,
            })
        );
        composition_expect(settings, 0xaa4, Delay { selector: 1 }, Unsigned8, 199);
        composition_expect(
            settings,
            0xab6,
            Descriptor {
                selector: 2,
                offset: 0xfc,
            },
            Unsigned16,
            0x8034,
        );
        composition_expect(
            settings,
            0xc32,
            Descriptor {
                selector: 42,
                offset: 0xc0,
            },
            Unsigned8Milliseconds,
            254000,
        );
        super::expect_descriptors(
            settings,
            &[(1, 0x64, None), (1, 0x59, None), (255, u16::MAX, None)],
        );
        assert_eq!(settings.value(Delay { selector: 0 }), None);
    }
    // Finite owned settings snapshots and inputs remain below64KiB. No original
    // descriptor defaults, names, bytes or handler identities are fixtures.
}
