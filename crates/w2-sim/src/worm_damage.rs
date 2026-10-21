//! Owned scalar update from original 0x419f60 and its bound record services.
//!
//! Current/pending words are explicit supplied cells, not inferred spawn values.
//! No native record indexing, turn policy, damage source or host notification
//! execution is performed. Every arithmetic operation preserves original bits.

pub const DAMAGE_EVENT_TAG: u32 = 0x423;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormDamageWords {
    /// Signed cell read by 0x415a50 and written by 0x415ba0.
    pub current_word: i32,
    /// Cell read by 0x415bf0 and written without clamping by 0x415b60.
    pub pending_word: i32,
    pub word_178: u32,
    pub word_17c: u32,
    pub identity_134: u32,
    pub identity_138: u32,
    pub mode_8c: u32,
}

/// The four payload words actually initialized before the original request.
/// Remaining stack bytes and the interpretation of raw request word0x50 are
/// outside this scalar contract; no fabricated 80-byte payload is emitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormDamageNotification {
    payload: [u32; 4],
    // Portable receipt observation, not an additional original packet word.
    // Capture at the same health write so a later hit cannot change whether
    // this particular423 observed zero health (4157d0).
    health_after: i32,
}

impl WormDamageNotification {
    pub const fn payload_words(&self) -> &[u32; 4] {
        &self.payload
    }

    pub const fn health_after(&self) -> i32 {
        self.health_after
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormDamageOutcome {
    pub words: WormDamageWords,
    /// Difference computed before the current-word setter's upper clamp.
    /// This portable observation is not an original return value.
    pub removed: i32,
    pub notification: Option<WormDamageNotification>,
}

/// Raw impact accumulators updated by the selected contact arm419195.
/// These are separate from current/pending roster health and from live velocity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormImpactWords {
    pub word_200: i32,
    pub word_214: i32,
    pub word_218: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormImpactDamageOutcome {
    pub impact: WormImpactWords,
    pub scalar: i32,
    /// Present whenever the original positive-scalar branch calls419f60,
    /// including a call blocked by that helper's context/current-health gate.
    pub damage: Option<WormDamageOutcome>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsupportedImpactMode(pub u32);

impl core::fmt::Display for UnsupportedImpactMode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "unsupported impact contact mode {:#x}", self.0)
    }
}
impl core::error::Error for UnsupportedImpactMode {}

/// Execute the selected7c/7d/7e contact prefix through its actual scalar call.
/// Velocity is the contact entry snapshot, not a post-reflection body getter.
/// Full raw edges1/3 select Y; every other full word selects X. Arithmetic
/// preserves wrapping abs/add/subtract and the LOW32 product before signed
/// shift/division. This prefix stops before the45c920 request and contact tail;
/// it does not establish that ordinary falling reaches this arm.
pub fn worm_impact_damage(
    impact: WormImpactWords,
    damage: WormDamageWords,
    saved_velocity: crate::motion_step::MotionVelocity,
    raw_edge: u32,
    coefficient_154: u32,
    context_1150: u32,
) -> Result<WormImpactDamageOutcome, UnsupportedImpactMode> {
    if !matches!(damage.mode_8c, 0x7c..=0x7e) {
        return Err(UnsupportedImpactMode(damage.mode_8c));
    }
    let abs_x = saved_velocity.x.wrapping_abs();
    let abs_y = saved_velocity.y.wrapping_abs();
    let sum = abs_x.wrapping_add(abs_y);
    let impact = WormImpactWords {
        word_200: impact
            .word_200
            .wrapping_add(sum.wrapping_abs() / 6)
            .min(0x10000),
        word_214: impact.word_214.max(abs_x),
        word_218: impact.word_218.max(abs_y),
    };
    let axis = if matches!(raw_edge, 1 | 3) {
        abs_y
    } else {
        abs_x
    };
    let scalar = (axis
        .wrapping_sub(0x70000)
        .wrapping_mul(coefficient_154 as i32)
        >> 16)
        / 18;
    Ok(WormImpactDamageOutcome {
        impact,
        scalar,
        damage: (scalar >= 1).then(|| worm_damage(damage, context_1150, scalar, 0)),
    })
}

/// Execute the fully supplied scalar profile without mutating any input.
///
/// Nonzero context1150 blocks unless the complete force word is nonzero.
/// Amount and current word must both be signed-positive. Subtract with wrapping
/// bits, clamp negative results to zero, compute removed from that candidate,
/// add removed to pending with wrapping bits, then apply the actual setter's
/// upper clamp9999 to the current word. Pending is not adjusted for that clamp.
/// A nonzero17c clears178 only after both cell writes. A nonzero removed word
/// requests423 using the raw identities and full-mode comparison against0x6d.
/// No notification service, default or native pointer lookup is implied.
pub fn worm_damage(
    words: WormDamageWords,
    context_1150: u32,
    amount: i32,
    force: u32,
) -> WormDamageOutcome {
    if (context_1150 != 0 && force == 0) || amount <= 0 || words.current_word <= 0 {
        return WormDamageOutcome {
            words,
            removed: 0,
            notification: None,
        };
    }
    let candidate = words.current_word.wrapping_sub(amount).max(0);
    let removed = words.current_word.wrapping_sub(candidate);
    let mut next = words;
    next.pending_word = next.pending_word.wrapping_add(removed);
    next.current_word = candidate.min(9999);
    if next.word_17c != 0 {
        next.word_178 = 0;
    }
    let notification = if removed != 0 {
        Some(WormDamageNotification {
            health_after: next.current_word,
            payload: [
                words.identity_134,
                words.identity_138,
                removed as u32,
                u32::from(words.mode_8c != 0x6d),
            ],
        })
    } else {
        None
    };
    WormDamageOutcome {
        words: next,
        removed,
        notification,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> WormDamageWords {
        WormDamageWords {
            current_word: 100,
            pending_word: 7,
            word_178: 0x89abcdef,
            word_17c: 1,
            identity_134: 0x80000001,
            identity_138: u32::MAX,
            mode_8c: 0x76,
        }
    }

    fn impact() -> WormImpactWords {
        WormImpactWords {
            word_200: 7,
            word_214: -1,
            word_218: -1,
        }
    }

    #[test]
    fn impact_caller_selects_full_edge_axis_and_only_calls_damage_for_positive_scalar() {
        let cells = WormDamageWords {
            mode_8c: 0x7d,
            ..words()
        };
        let velocity = crate::motion_step::MotionVelocity::new(0x70000, 0x80000);
        for edge in [1, 3] {
            let result = worm_impact_damage(impact(), cells, velocity, edge, 18, 0).unwrap();
            assert_eq!(result.scalar, 1);
            assert_eq!(
                result.impact,
                WormImpactWords {
                    word_200: 0x10000,
                    word_214: 0x70000,
                    word_218: 0x80000,
                }
            );
            let damage = result.damage.unwrap();
            assert_eq!(
                (damage.words.current_word, damage.words.pending_word),
                (99, 8)
            );
            assert_eq!(
                damage.notification.unwrap().payload_words(),
                &[0x80000001, u32::MAX, 1, 1]
            );
        }
        for edge in [0, 2, 0x10003, u32::MAX] {
            let result = worm_impact_damage(impact(), cells, velocity, edge, 18, 0).unwrap();
            assert_eq!(result.scalar, 0);
            assert_eq!(result.damage, None);
        }
        let blocked = worm_impact_damage(impact(), cells, velocity, 3, 18, 1).unwrap();
        assert_eq!(blocked.scalar, 1);
        assert_eq!(
            blocked.damage.unwrap(),
            WormDamageOutcome {
                words: cells,
                removed: 0,
                notification: None,
            }
        );
    }

    #[test]
    fn impact_caller_retains_signed_maxima_wraps_accumulation_and_uses_low_product() {
        let cells = WormDamageWords {
            mode_8c: 0x7c,
            ..words()
        };
        let velocity = crate::motion_step::MotionVelocity { x: i32::MIN, y: 0 };
        let result = worm_impact_damage(impact(), cells, velocity, 3, u32::MAX, 0).unwrap();
        assert_eq!(
            result.impact,
            WormImpactWords {
                word_200: 7 + i32::MIN / 6,
                word_214: -1,
                word_218: 0,
            }
        );
        assert_eq!(result.scalar, 7 / 18);
        assert_eq!(result.damage, None);
        let velocity = crate::motion_step::MotionVelocity { x: 0, y: 0x80000 };
        let result = worm_impact_damage(
            WormImpactWords {
                word_200: i32::MAX,
                word_214: 99,
                word_218: 0x90000,
            },
            cells,
            velocity,
            3,
            0x8000,
            0,
        )
        .unwrap();
        // 0x10000*0x8000 is negative in the low32 product, before SAR16.
        assert_eq!(result.scalar, -32768 / 18);
        assert_eq!(result.damage, None);
        assert_eq!(result.impact.word_200, i32::MAX.wrapping_add(0x80000 / 6));
        assert_eq!(result.impact.word_214, 99);
        assert_eq!(result.impact.word_218, 0x90000);
    }

    #[test]
    fn impact_mode_guard_does_not_relabel_normal_landing_or_high_word_aliases() {
        for mode in [0x65, 0x76, 0x77, 0x7b, 0x1007d, u32::MAX] {
            let cells = WormDamageWords {
                mode_8c: mode,
                ..words()
            };
            assert_eq!(
                worm_impact_damage(
                    impact(),
                    cells,
                    crate::motion_step::MotionVelocity { x: 0, y: 0x80000 },
                    3,
                    18,
                    0,
                ),
                Err(UnsupportedImpactMode(mode))
            );
        }
        for mode in [0x7c, 0x7d, 0x7e] {
            let cells = WormDamageWords {
                mode_8c: mode,
                ..words()
            };
            let result = worm_impact_damage(
                impact(),
                cells,
                crate::motion_step::MotionVelocity { x: 0, y: -0x80000 },
                3,
                18,
                0,
            )
            .unwrap();
            assert_eq!(result.scalar, 1);
            assert_eq!(result.damage.unwrap().words.current_word, 99);
        }
    }

    #[test]
    fn context_force_and_signed_positive_gates_preserve_all_supplied_words() {
        let base = words();
        for (context, amount, force, current) in [
            (1, 10, 0, 100),
            (u32::MAX, 10, 0, 100),
            (0, 0, 1, 100),
            (0, -1, 1, 100),
            (0, i32::MIN, u32::MAX, 100),
            (0, 1, 0, 0),
            (0, 1, 0, -1),
            (0, i32::MAX, 1, i32::MIN),
        ] {
            let input = WormDamageWords {
                current_word: current,
                ..base
            };
            let result = worm_damage(input, context, amount, force);
            assert_eq!(result.words, input);
            assert_eq!(result.removed, 0);
            assert_eq!(result.notification, None);
        }
        for force in [1, 0x80000000, u32::MAX] {
            let result = worm_damage(base, u32::MAX, 10, force);
            assert_eq!(result.words.current_word, 90);
            assert_eq!(result.words.pending_word, 17);
        }
    }

    #[test]
    fn amount_boundaries_clamp_below_zero_and_pending_addition_wraps() {
        for (amount, current, removed) in [
            (1, 99, 1),
            (99, 1, 99),
            (100, 0, 100),
            (101, 0, 100),
            (i32::MAX, 0, 100),
        ] {
            let input = words();
            let result = worm_damage(input, 0, amount, 0);
            assert_eq!(result.words.current_word, current);
            assert_eq!(result.removed, removed);
            assert_eq!(result.words.pending_word, 7 + removed);
            assert_eq!(input, words());
        }
        for (pending, expected) in [(i32::MAX, i32::MIN), (-1, 0), (i32::MIN, i32::MIN + 1)] {
            let input = WormDamageWords {
                pending_word: pending,
                ..words()
            };
            let result = worm_damage(input, 0, 1, 0);
            assert_eq!(result.words.pending_word, expected);
            assert_eq!(result.removed, 1);
        }
        let input = WormDamageWords {
            current_word: i32::MAX,
            pending_word: 2,
            ..words()
        };
        let result = worm_damage(input, 0, i32::MAX, 0);
        assert_eq!(result.words.current_word, 0);
        assert_eq!(result.removed, i32::MAX);
        assert_eq!(result.words.pending_word, i32::MIN + 1);
    }

    #[test]
    fn removal_and_pending_use_the_candidate_before_the_actual_upper_setter_clamp() {
        let input = WormDamageWords {
            current_word: 10050,
            pending_word: 0,
            ..words()
        };
        let result = worm_damage(input, 0, 1, 0);
        assert_eq!(result.words.current_word, 9999);
        assert_eq!(result.removed, 1);
        assert_eq!(result.words.pending_word, 1);
        assert_eq!(result.notification.unwrap().payload_words()[2], 1);
        let input = WormDamageWords {
            current_word: 10000,
            ..words()
        };
        assert_eq!(worm_damage(input, 0, 1, 0).words.current_word, 9999);
        let input = WormDamageWords {
            current_word: 9999,
            ..words()
        };
        assert_eq!(worm_damage(input, 0, 1, 0).words.current_word, 9998);
    }

    #[test]
    fn optional_178_clear_and_notification_preserve_identity_and_full_mode_bits() {
        for (gate, expected) in [(0, 0x89abcdef), (1, 0), (u32::MAX, 0)] {
            for mode in [0x6d, 0x65, 0x76, 0x1006d, u32::MAX] {
                let input = WormDamageWords {
                    word_17c: gate,
                    mode_8c: mode,
                    ..words()
                };
                let result = worm_damage(input, 0, 3, 0);
                assert_eq!(result.words.word_178, expected);
                assert_eq!(result.words.word_17c, gate);
                assert_eq!(result.words.mode_8c, mode);
                let request = result.notification.unwrap();
                assert_eq!(
                    request.payload_words(),
                    &[0x80000001, u32::MAX, 3, u32::from(mode != 0x6d)]
                );
            }
        }
    }

    #[test]
    fn repeated_owned_results_have_no_alias_to_later_input_changes() {
        let mut input = words();
        let first = worm_damage(input, 0, 20, 0);
        let repeat = worm_damage(input, 0, 20, 0);
        assert_eq!(first, repeat);
        input.current_word = 1;
        input.pending_word = i32::MIN;
        input.identity_134 = 0;
        assert_eq!(first.words.current_word, 80);
        assert_eq!(first.words.pending_word, 27);
        assert_eq!(first.notification.unwrap().payload_words()[0], 0x80000001);
        let second = worm_damage(first.words, 0, 100, 0);
        assert_eq!(second.words.current_word, 0);
        assert_eq!(second.removed, 80);
        assert_eq!(second.words.pending_word, 107);
        assert_eq!(worm_damage(input, 0, 20, 0).words.current_word, 0);
    }
}
