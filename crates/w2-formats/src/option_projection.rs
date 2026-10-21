//! Immutable projection of checked frontend options onto proved GAME spans.
//!
//! Frontend 42bb04 writes object fields; writer 4270a8 starts at object+0x1c,
//! so every offset exposed here is a GAME file offset. Preparation 42bd87
//! supplies nondefault friction, or a conditionally resolved/retained default.
//! This is neither a GAME serializer nor a simulation/behavior specification.
//! Only eight option-derived spans are present. Gaps, independent constant
//! writes, host video configuration and team permutation remain unprojected.

use crate::option_rules::RuleConfiguration;
use crate::schemes::OptionProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialHazards {
    Mines,
    OilDrums,
}

/// Owned output bytes constructed exclusively from an immutable checked view.
/// Source word22 (control 0x827, Allow Weapon Stockpiling) and word28 (control
/// 0x8b8, frontend health) have no destination in the proved spans; frontend
/// 479683 and 427ab3 apply them separately, so callers read them from the rules.
/// Raw source/profile/unknown words remain the caller's ImportedOptions data;
/// this projection has no setters, source-byte migration or patching operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionProjection {
    profile: OptionProfile,
    wind: [u8; 1],
    friction: [u8; 1],
    inverse_word20: [u8; 1],
    general: [u8; 11],
    timers_and_objects: [u8; 16],
    pause: [u8; 1],
    word29: [u8; 1],
    girder: [u8; 2],
}

impl OptionProjection {
    /// Word8=0 uses the caller's resolved/retained byte exactly. In particular,
    /// 96 is not a universal terrain result. Nonzero checked selections use the
    /// recovered ladder. No service, host state, clock or RNG is consulted.
    pub fn from_rules(rules: &RuleConfiguration<'_>, default_friction_byte: u8) -> Self {
        let word = |index| rules.effective_value(index).expect("checked option field");
        let w10 = (word(10) as u16).to_le_bytes();
        let round = rules.round_seconds().to_le_bytes();
        let turn = rules.turn_seconds().to_le_bytes();
        Self {
            profile: rules.profile(),
            wind: [rules.wind_strength() as u8],
            friction: [rules.game_friction_byte(i32::from(default_friction_byte))],
            inverse_word20: [u8::from(word(20) == 0)],
            general: [
                word(19) as u8,
                rules.fall_damage() as u8,
                word(13) as u8,
                word(14) as u8,
                word(6) as u8,
                word(11) as u8,
                w10[0],
                w10[1],
                word(9) as u8,
                rules.worm_retreat() as u8,
                rules.rope_retreat() as u8,
            ],
            timers_and_objects: [
                round[0],
                round[1],
                turn[0],
                turn[1],
                word(5) as u8,
                word(4) as u8,
                word(31) as u8,
                word(23) as u8,
                (20 * word(26)) as u8,
                word(25) as u8,
                word(24) as u8,
                word(27) as u8,
                word(15) as u8,
                word(16) as u8,
                word(30) as u8,
                word(17) as u8,
            ],
            pause: [word(21) as u8],
            word29: [word(29) as u8],
            girder: if word(18) == 0 { 4000_u16 } else { 400_u16 }.to_le_bytes(),
        }
    }

    pub fn source_profile(&self) -> OptionProfile {
        self.profile
    }
    pub fn round_seconds(&self) -> u16 {
        u16::from_le_bytes([self.timers_and_objects[0], self.timers_and_objects[1]])
    }
    pub fn turn_seconds(&self) -> u16 {
        u16::from_le_bytes([self.timers_and_objects[2], self.timers_and_objects[3]])
    }
    pub fn worm_retreat(&self) -> u8 {
        self.general[9]
    }
    pub fn rope_retreat(&self) -> u8 {
        self.general[10]
    }
    pub fn wind_strength(&self) -> u8 {
        self.wind[0]
    }
    /// Checked word19, GAME+c34 / live shared9d1c: original worm selection mode.
    pub fn worm_selection_mode(&self) -> u8 {
        self.general[0]
    }
    pub fn friction_byte(&self) -> u8 {
        self.friction[0]
    }
    pub fn fall_damage(&self) -> u8 {
        self.general[1]
    }
    /// Frontend control0x80e (AutoReplay), not an engine recording guarantee.
    pub fn auto_replay_flag(&self) -> bool {
        self.general[5] != 0
    }
    /// Frontend control0x80b (HideTime), without inferred countdown behavior.
    pub fn hide_time_flag(&self) -> bool {
        self.general[3] != 0
    }
    /// Frontend control0x819 (Border), without inferred terrain geometry.
    pub fn border_flag(&self) -> bool {
        self.timers_and_objects[15] != 0
    }
    /// Frontend control0x824 (Artillery), without inferred movement rules.
    pub fn artillery_flag(&self) -> bool {
        self.word29[0] != 0
    }
    /// Frontend control0x8c6 (TurnoffUserSelect), without inferred turn selection.
    pub fn turn_off_user_select_flag(&self) -> bool {
        self.timers_and_objects[14] != 0
    }
    pub fn dud_mines_flag(&self) -> bool {
        self.general[4] != 0
    }
    pub fn energy_reduction_flag(&self) -> bool {
        self.timers_and_objects[13] != 0
    }
    pub fn booby_traps_flag(&self) -> bool {
        self.timers_and_objects[8] != 0
    }
    pub fn secret_weapons_flag(&self) -> bool {
        self.timers_and_objects[11] != 0
    }
    pub fn girder_restrict_flag(&self) -> bool {
        self.girder == 400_u16.to_le_bytes()
    }
    pub fn girder_projection_word(&self) -> u16 {
        u16::from_le_bytes(self.girder)
    }
    /// Explicit stored inversion, without assigning an unproved behavior name.
    pub fn inverse_word20_flag(&self) -> bool {
        self.inverse_word20[0] != 0
    }
    /// Original source-word views remain available beside their proved consumers.
    /// Game421f70/422d30/423490: default actor shot budget when +224==0.
    pub fn default_shot_budget(&self) -> u8 {
        self.general[2] + 1
    }
    /// Game43aa40 emits430(value,1);428650 targets max0(height-value) pixels.
    pub fn water_rise_pixels(&self) -> u8 {
        self.timers_and_objects[12]
    }
    /// Game427070 branches to actual Mine/OilDrum constructors.
    pub fn initial_hazards(&self) -> InitialHazards {
        if self.timers_and_objects[6] == 0 {
            InitialHazards::Mines
        } else {
            InitialHazards::OilDrums
        }
    }
    pub fn w13_raw(&self) -> u8 {
        self.general[2]
    }

    /// Exactly the eight proved option-derived spans, ordered by GAME offset.
    /// No bytes for +a9b, +c3f, +c51 or +c53 are supplied. Borrowed views point
    /// into this owned immutable projection and need no retained source borrow.
    pub fn game_spans(&self) -> [(usize, &[u8]); 8] {
        [
            (0xa9a, &self.wind),
            (0xa9c, &self.friction),
            (0xaa2, &self.inverse_word20),
            (0xc34, &self.general),
            (0xc40, &self.timers_and_objects),
            (0xc50, &self.pause),
            (0xc52, &self.word29),
            (0xc54, &self.girder),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::option_rules::{ImportedOptions, OPTION_CONTROLS};

    fn words_at_boundary(maximum: bool) -> [i32; 32] {
        let mut words = [0; 32];
        for control in OPTION_CONTROLS {
            words[control.word] = if maximum {
                control.maximum
            } else {
                control.minimum
            };
        }
        words
    }

    fn imported(words: [i32; 32], legacy: bool) -> ImportedOptions {
        let mut bytes = [0; 135];
        bytes[..7].copy_from_slice(b"OPTFILE");
        for (index, word) in words.into_iter().enumerate() {
            bytes[7 + index * 4..11 + index * 4].copy_from_slice(&word.to_le_bytes());
        }
        ImportedOptions::parse(if legacy { &bytes[..131] } else { &bytes }).unwrap()
    }

    #[test]
    fn every_proved_game_span_matches_independent_explicit_bytes_without_hole_fill() {
        let words = [
            27, 66, 3, 4, 7, -1, 1, 83, 5, 9, 513, 1, 72, 8, 1, 31, 1, 1, 1, 2, 1, 12, 1, 91, 92,
            93, 1, 1, 199, 1, 1, 1,
        ];
        let input = imported(words, false);
        let original = input.raw_bytes().to_vec();
        let projection = OptionProjection::from_rules(&input.validated().unwrap(), 173);
        let expected: [(usize, &[u8]); 8] = [
            (0xa9a, &[83]),
            (0xa9c, &[91]),
            (0xaa2, &[0]),
            (0xc34, &[2, 72, 8, 1, 1, 1, 1, 2, 9, 3, 4]),
            (
                0xc40,
                &[0x54, 0x06, 66, 0, 255, 7, 1, 91, 20, 93, 92, 1, 31, 1, 1, 1],
            ),
            (0xc50, &[12]),
            (0xc52, &[1]),
            (0xc54, &[0x90, 0x01]),
        ];
        assert_eq!(projection.game_spans(), expected);
        assert_eq!(
            projection
                .game_spans()
                .iter()
                .map(|(_, bytes)| bytes.len())
                .sum::<usize>(),
            34
        );
        for gap in [0xa9b, 0xc3f, 0xc51, 0xc53] {
            assert!(
                projection
                    .game_spans()
                    .iter()
                    .all(|(start, bytes)| !(*start..*start + bytes.len()).contains(&gap))
            );
        }
        assert_eq!(
            (projection.round_seconds(), projection.turn_seconds()),
            (1620, 66)
        );
        assert_eq!(
            (
                projection.worm_retreat(),
                projection.rope_retreat(),
                projection.wind_strength(),
                projection.fall_damage()
            ),
            (3, 4, 83, 72)
        );
        assert_eq!(projection.w13_raw(), 8);
        assert_eq!(projection.default_shot_budget(), 9);
        assert_eq!(projection.water_rise_pixels(), 31);
        assert_eq!(projection.initial_hazards(), InitialHazards::OilDrums);
        assert_eq!(input.raw_bytes(), original);
    }

    #[test]
    fn supported_control_minimum_and_maximum_project_to_explicit_byte_boundaries() {
        let minimum = imported(words_at_boundary(false), false);
        let min = OptionProjection::from_rules(&minimum.validated().unwrap(), 255);
        let expected_min: [(usize, &[u8]); 8] = [
            (0xa9a, &[0]),
            (0xa9c, &[255]),
            (0xaa2, &[1]),
            (0xc34, &[0, 0, 0, 0, 0, 0, 10, 0, 1, 0, 0]),
            (0xc40, &[0, 0, 15, 0, 255, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0]),
            (0xc50, &[0]),
            (0xc52, &[0]),
            (0xc54, &[0xa0, 0x0f]),
        ];
        assert_eq!(min.game_spans(), expected_min);
        assert_eq!((min.round_seconds(), min.turn_seconds()), (0, 15));
        assert_eq!(min.default_shot_budget(), 1);
        assert_eq!(min.water_rise_pixels(), 0);
        assert_eq!(min.initial_hazards(), InitialHazards::Mines);
        let maximum = imported(words_at_boundary(true), false);
        let max = OptionProjection::from_rules(&maximum.validated().unwrap(), 0);
        let expected_max: [(usize, &[u8]); 8] = [
            (0xa9a, &[100]),
            (0xa9c, &[91]),
            (0xaa2, &[0]),
            (0xc34, &[2, 100, 9, 1, 1, 1, 0xe7, 3, 10, 5, 5]),
            (
                0xc40,
                &[8, 7, 90, 0, 3, 8, 1, 100, 20, 100, 100, 1, 32, 1, 1, 1],
            ),
            (0xc50, &[15]),
            (0xc52, &[1]),
            (0xc54, &[0x90, 1]),
        ];
        assert_eq!(max.game_spans(), expected_max);
        assert_eq!((max.round_seconds(), max.turn_seconds()), (1800, 90));
        assert_eq!(max.default_shot_budget(), 10);
        assert_eq!(max.water_rise_pixels(), 32);
        assert_eq!(
            (
                max.worm_retreat(),
                max.rope_retreat(),
                max.wind_strength(),
                max.fall_damage()
            ),
            (5, 5, 100, 100)
        );
    }

    #[test]
    fn default_friction_retains_each_caller_byte_and_nondefault_ladder_is_independent() {
        let mut words = words_at_boundary(false);
        let input = imported(words, false);
        for caller in [0, 1, 96, 173, 255] {
            let projection = OptionProjection::from_rules(&input.validated().unwrap(), caller);
            assert_eq!(projection.friction_byte(), caller);
            assert_eq!(projection.game_spans()[1], (0xa9c, [caller].as_slice()));
        }
        for (selection, expected) in [(1, 99), (2, 97), (3, 95), (4, 93), (5, 91)] {
            words[8] = selection;
            let input = imported(words, false);
            for caller in [0, 96, 255] {
                let projection = OptionProjection::from_rules(&input.validated().unwrap(), caller);
                assert_eq!(projection.friction_byte(), expected);
            }
        }
    }

    #[test]
    fn direct_checkbox_inversion_girder_and_booby_outputs_use_the_original_boundaries() {
        for (flag, inverse, girder, girder_bytes, booby) in [
            (0, true, 4000, [0xa0, 0x0f], 0),
            (1, false, 400, [0x90, 0x01], 20),
        ] {
            let mut words = words_at_boundary(false);
            for index in [6, 11, 14, 16, 17, 18, 20, 26, 27, 29, 30] {
                words[index] = flag;
            }
            let input = imported(words, false);
            let projection = OptionProjection::from_rules(&input.validated().unwrap(), 96);
            assert_eq!(projection.inverse_word20_flag(), inverse);
            assert_eq!(projection.girder_projection_word(), girder);
            assert_eq!(projection.game_spans()[7], (0xc54, girder_bytes.as_slice()));
            assert_eq!(projection.game_spans()[4].1[8], booby);
            assert_eq!(projection.auto_replay_flag(), flag != 0);
            assert_eq!(projection.hide_time_flag(), flag != 0);
            assert_eq!(projection.border_flag(), flag != 0);
            assert_eq!(projection.artillery_flag(), flag != 0);
            assert_eq!(projection.turn_off_user_select_flag(), flag != 0);
            assert_eq!(projection.dud_mines_flag(), flag != 0);
            assert_eq!(projection.energy_reduction_flag(), flag != 0);
            assert_eq!(projection.girder_restrict_flag(), flag != 0);
            assert_eq!(projection.booby_traps_flag(), flag != 0);
            assert_eq!(projection.secret_weapons_flag(), flag != 0);
        }
    }

    #[test]
    fn legacy_absent_word31_projects_proved_zero_without_changing_retained_profile_bytes() {
        let mut words = words_at_boundary(false);
        words[31] = 1;
        let legacy = imported(words, true);
        let original_legacy = legacy.raw_bytes().to_vec();
        let rules = legacy.validated().unwrap();
        assert_eq!(rules.value(31), None);
        let legacy_projection = OptionProjection::from_rules(&rules, 96);
        assert_eq!(
            legacy_projection.source_profile(),
            OptionProfile::Supplied124
        );
        assert_eq!(legacy_projection.initial_hazards(), InitialHazards::Mines);
        assert_eq!(legacy_projection.game_spans()[4].1[6], 0);
        assert_eq!(legacy.raw_bytes(), original_legacy);
        let frontend = imported(words, false);
        let original_frontend = frontend.raw_bytes().to_vec();
        let frontend_projection = OptionProjection::from_rules(&frontend.validated().unwrap(), 96);
        assert_eq!(
            frontend_projection.source_profile(),
            OptionProfile::Frontend128
        );
        assert_eq!(
            frontend_projection.initial_hazards(),
            InitialHazards::OilDrums
        );
        assert_eq!(frontend_projection.game_spans()[4].1[6], 1);
        assert_eq!(frontend.raw_bytes(), original_frontend);
    }

    #[test]
    fn physical_stockpiling_and_health_sources_remain_separate_from_scalar_spans() {
        let mut words = words_at_boundary(false);
        let first_input = imported(words, false);
        let first = OptionProjection::from_rules(&first_input.validated().unwrap(), 173);
        words[22] = 1;
        words[28] = 199;
        let second_input = imported(words, false);
        let original = second_input.raw_bytes().to_vec();
        let second = OptionProjection::from_rules(&second_input.validated().unwrap(), 173);
        assert_eq!(first.game_spans(), second.game_spans());
        assert_eq!(second_input.validated().unwrap().value(22), Some(1));
        assert_eq!(second_input.validated().unwrap().value(28), Some(199));
        assert_eq!(second_input.raw_bytes(), original);
    }

    #[test]
    fn projection_and_borrowed_views_remain_owned_after_rules_and_import_are_dropped() {
        let projection = {
            let input = ImportedOptions::frontend_defaults().unwrap();
            let rules = input.validated().unwrap();
            OptionProjection::from_rules(&rules, 173)
        };
        assert_eq!(
            (projection.round_seconds(), projection.turn_seconds()),
            (600, 60)
        );
        assert_eq!(projection.friction_byte(), 173);
        assert_eq!(
            projection.game_spans()[3].1,
            &[2, 20, 3, 0, 1, 1, 250, 0, 3, 4, 3]
        );
        assert_eq!(
            projection.game_spans()[4].1,
            &[0x58, 2, 60, 0, 255, 8, 0, 15, 20, 25, 25, 1, 16, 1, 0, 0]
        );
        assert_eq!(projection.game_spans()[7].1, &[0xa0, 0x0f]);
    }
}
