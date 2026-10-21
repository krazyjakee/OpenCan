//! Synthetic fixed-profile fixtures (<64 KiB per group); no original assets.
//!
//! Public docs establish 363 stores/381 bytes and the row33 word16->GAME+ac6
//! low16 witness, all38 row relations, and copied identities20/35/41/42/43.
//! They do not enumerate independent row->ID->GAMEbyte->descriptor-offset
//! witnesses. The joins below are relational API checks, not a new native-backed
//! literal identity table. The single inverse-source regression is pinned to
//! current public implementation behavior; independent per-read doc is absent.

mod support;

use support::game_record as game;
use w2_formats::game_config::{GameConfigRecord, RECORD_BYTES};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{
    GameWeaponSettings, GameWeaponSettingsError, WeaponSettingTarget,
};
use w2_formats::schemes::{WEAPON_COUNT, WEAPON_RECORD_BYTES, WEAPON_SCHEME_BYTES};
use w2_formats::weapon_projection::WeaponProjection;
use w2_formats::weapon_scheme::{WEAPON_WORD_COUNT, WeaponRowId, WeaponSchemeWords};

const GROUP_FIXTURE_BUDGET: usize = 65_536;

fn generated_scheme(case: usize) -> Vec<u8> {
    assert!(case < 2);
    let mut bytes = support::wep(0);
    for (index, byte) in bytes[..16].iter_mut().enumerate() {
        *byte = 0x80 | (index as u8 + case as u8);
    }
    for row in 0..WEAPON_COUNT {
        for word in 0..WEAPON_WORD_COUNT {
            // Finite independent synthetic values: high bits and LE16 content
            // vary, while all narrowed denominators remain nonzero.
            let low = ((row * 17 + word * 11 + case * 7) % 251 + 1) as u32;
            let high = (0x8100_0000 + case as u32 * 0x0100_0000)
                | (((row + word) as u32 * 257) & 0x00ff_ff00);
            set_word(&mut bytes, row, word, high | low);
        }
    }
    bytes
}

fn set_word(bytes: &mut [u8], row: usize, word: usize, value: u32) {
    assert!(row < WEAPON_COUNT && word < WEAPON_WORD_COUNT);
    support::set_wep_word(bytes, row, word, value);
}

/// Apply exactly the public observed spans; no whole-GAME projection exists.
fn apply_observed(projection: &WeaponProjection, bytes: &mut [u8]) -> [bool; RECORD_BYTES] {
    let mut covered = [false; RECORD_BYTES];
    for (offset, value) in projection.game_spans() {
        let end = offset.checked_add(value.len()).unwrap();
        bytes.get_mut(offset..end).unwrap().copy_from_slice(value);
        covered.get_mut(offset..end).unwrap().fill(true);
    }
    covered
}

#[test]
fn generated_wep_profiles_compose_all_settings_across_two_game_sentinels_and_preserve_every_gap() {
    let mut fixture_bytes = 0;
    for case in 0..2 {
        let wep = generated_scheme(case);
        let wep_before = wep.clone();
        fixture_bytes += wep.len() + wep_before.len();
        let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&wep).unwrap());
        let from_projection = GameWeaponSettings::from_projection(&projection).unwrap();
        assert_eq!(from_projection.settings().len(), 359);
        for sentinel in [0x35, 0xca] {
            let mut bytes = game(sentinel);
            let before = bytes.clone();
            fixture_bytes += bytes.len() + before.len();
            let covered = apply_observed(&projection, &mut bytes);
            assert_eq!(covered.iter().filter(|covered| **covered).count(), 381);
            for (index, was_written) in covered.into_iter().enumerate() {
                if !was_written {
                    assert_eq!(bytes[index], before[index], "unlisted GAME byte {index:#x}");
                }
            }
            let from_record =
                GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap();
            assert_eq!(from_record, from_projection);
            assert_eq!(from_record.settings().len(), 359);
            for (direct, composed) in from_projection.settings().zip(from_record.settings()) {
                assert_eq!(direct, composed);
            }
            assert_eq!(wep, wep_before);
        }
    }
    assert_eq!(fixture_bytes, 47_648);
    assert!(fixture_bytes + 4 * RECORD_BYTES <= GROUP_FIXTURE_BUDGET); // includes coverage maps
}

#[test]
fn selected_rows_and_copied_identities_join_their_own_tagged_controls_without_row_zero_fallback() {
    use WeaponSettingTarget::{CrateQuantity, CrateWeight, Delay, Descriptor};
    let mut wep = generated_scheme(0);
    let mut tags = [[0_u32; 3]; WEAPON_COUNT];
    for (row, tag) in tags.iter_mut().enumerate() {
        *tag = [row as u32 + 1, row as u32 + 51, row as u32 + 101];
        for (word, value) in [1, 7, 5].into_iter().zip(*tag) {
            set_word(&mut wep, row, word, value);
        }
    }
    // Sparse independent doc witness: row33 word16 is GAME+ac6 Low16.
    set_word(&mut wep, 33, 16, 0x89ab_1234);
    let wep_before = wep.clone();
    let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&wep).unwrap());
    let direct = GameWeaponSettings::from_projection(&projection).unwrap();
    let mut bytes = game(0x63);
    let before = bytes.clone();
    let _covered = apply_observed(&projection, &mut bytes);
    let composed =
        GameWeaponSettings::from_record(GameConfigRecord::parse(&bytes).unwrap()).unwrap();
    assert_eq!(composed, direct);

    for ordinal in [0, 33, 35, 37] {
        let row = WeaponRowId::new(ordinal).unwrap();
        let id = GameWeaponId::from_wep_row(row);
        let selector = u8::try_from(id.raw()).unwrap();
        assert_eq!(id.metadata().wep_row(), Some(row));
        assert_eq!(composed.value(Delay { selector }), Some(tags[ordinal][0]));
        assert_eq!(
            composed.value(CrateWeight { selector }),
            Some(tags[ordinal][1])
        );
        assert_eq!(
            composed.value(CrateQuantity { selector }),
            Some(tags[ordinal][2])
        );
    }
    let row0_id = GameWeaponId::from_wep_row(WeaponRowId::new(0).unwrap());
    let row0_selector = u8::try_from(row0_id.raw()).unwrap();
    let row33_id = GameWeaponId::from_wep_row(WeaponRowId::new(33).unwrap());
    let witness = composed
        .settings()
        .find(|setting| setting.game_offset == 0xac6)
        .unwrap();
    assert_eq!(witness.value, 0x1234);
    assert!(
        matches!(witness.target, Descriptor { selector, .. } if u32::from(selector) == row33_id.raw())
    );

    // The docs independently identify these copied descriptors. Bound targets
    // use their own row's controls; unbound targets have no overrides in this
    // view, rather than borrowing row0 or assuming copied settings are aliases.
    for raw in [20, 35, 41, 42, 43] {
        let id = GameWeaponId::new(raw).unwrap();
        let selector = u8::try_from(id.raw()).unwrap();
        match id.metadata().wep_row() {
            Some(row) => {
                let tag = tags[row.index()];
                assert_eq!(composed.value(Delay { selector }), Some(tag[0]));
                assert_eq!(composed.value(CrateWeight { selector }), Some(tag[1]));
                assert_eq!(composed.value(CrateQuantity { selector }), Some(tag[2]));
                assert_ne!(row.index(), 0);
                assert_ne!(
                    composed.value(Delay { selector }),
                    composed.value(Delay {
                        selector: row0_selector
                    })
                );
            }
            None => {
                assert_eq!(composed.value(Delay { selector }), None);
                assert_eq!(composed.value(CrateWeight { selector }), None);
                assert_eq!(composed.value(CrateQuantity { selector }), None);
                assert!(composed.settings().all(|setting| match setting.target {
                    Descriptor {
                        selector: target, ..
                    }
                    | Delay { selector: target }
                    | CrateWeight { selector: target }
                    | CrateQuantity { selector: target } => target != selector,
                }));
            }
        }
    }
    assert_eq!(wep, wep_before);
    assert_eq!(&bytes[..12], &before[..12]);
    let fixture_bytes = wep.len() + wep_before.len() + bytes.len() + before.len();
    assert_eq!(fixture_bytes, 17_256);
    assert!(fixture_bytes + RECORD_BYTES + tags.len() * 12 <= GROUP_FIXTURE_BUDGET);
}

#[test]
fn one_wep_denominator_change_rejects_both_composed_paths_without_invalidating_prior_settings() {
    // API regression witness from current stores/reads: row20 word21 packs
    // Low8 at GAME+bab. Independent per-read documentation remains pending.
    let mut accepted_source = generated_scheme(0);
    set_word(&mut accepted_source, 20, 21, 200);
    let accepted_source_before = accepted_source.clone();
    let accepted_projection =
        WeaponProjection::from_scheme(WeaponSchemeWords::parse(&accepted_source).unwrap());
    let accepted_settings = GameWeaponSettings::from_projection(&accepted_projection).unwrap();
    let mut accepted_game = game(0x35);
    let _accepted_coverage = apply_observed(&accepted_projection, &mut accepted_game);
    let accepted_game_before = accepted_game.clone();
    assert_eq!(
        GameWeaponSettings::from_record(GameConfigRecord::parse(&accepted_game).unwrap()).unwrap(),
        accepted_settings
    );

    let mut rejected_source = accepted_source.clone();
    // Exactly one full source word changes; it is nonzero before narrowing.
    set_word(&mut rejected_source, 20, 21, 0x8000_0100);
    let rejected_source_before = rejected_source.clone();
    let changed_word = 24 + 20 * WEAPON_RECORD_BYTES + 21 * 4;
    assert_ne!(
        &rejected_source[changed_word..changed_word + 4],
        &accepted_source[changed_word..changed_word + 4]
    );
    for index in 0..WEAPON_SCHEME_BYTES {
        if !(changed_word..changed_word + 4).contains(&index) {
            assert_eq!(rejected_source[index], accepted_source[index]);
        }
    }
    let rejected_projection =
        WeaponProjection::from_scheme(WeaponSchemeWords::parse(&rejected_source).unwrap());
    let mut rejected_game = game(0xca);
    let _rejected_coverage = apply_observed(&rejected_projection, &mut rejected_game);
    let rejected_game_before = rejected_game.clone();
    let expected_error = GameWeaponSettingsError { game_offset: 0xbab };
    assert_eq!(
        GameWeaponSettings::from_projection(&rejected_projection),
        Err(expected_error)
    );
    assert_eq!(
        GameWeaponSettings::from_record(GameConfigRecord::parse(&rejected_game).unwrap()),
        Err(expected_error)
    );
    assert_eq!(rejected_source, rejected_source_before);
    assert_eq!(rejected_game, rejected_game_before);
    assert_eq!(accepted_source, accepted_source_before);
    assert_eq!(accepted_game, accepted_game_before);
    assert_eq!(
        GameWeaponSettings::from_projection(&accepted_projection).unwrap(),
        accepted_settings
    );
    assert_eq!(
        GameWeaponSettings::from_record(GameConfigRecord::parse(&accepted_game).unwrap()).unwrap(),
        accepted_settings
    );
    assert_eq!(accepted_settings.settings().len(), 359);
    let fixture_bytes = accepted_source.len()
        + accepted_source_before.len()
        + rejected_source.len()
        + rejected_source_before.len()
        + accepted_game.len()
        + accepted_game_before.len()
        + rejected_game.len()
        + rejected_game_before.len();
    assert_eq!(fixture_bytes, 34_512);
    assert!(fixture_bytes + 2 * RECORD_BYTES <= GROUP_FIXTURE_BUDGET);
}
