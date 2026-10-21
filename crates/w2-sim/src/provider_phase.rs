//! Owned provider phase/queue lifecycle from originals 0x40e540/0x40e640.
//!
//! Every current and physical queue word is supplied explicitly. This module
//! supplies no resource, rate, divisor, elapsed-time or loop defaults. Original
//! arithmetic faults are typed errors; a failed update preserves the whole state.

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use core::fmt;

pub const PROVIDER_QUEUE_ENTRIES: usize = 16;

/// Current fields and queue entries share this exact five-word order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderPhaseEntry {
    pub phase_c: u32,
    pub resource_8: u32,
    pub rate_10: i32,
    pub loop_14: u32,
    pub divisor_18: i32,
}

impl ProviderPhaseEntry {
    /// Exact successful4031d0 metadata projection from a loaded SPR object.
    /// The caller proves the graphics lookup and nonzero object+14 storage;
    /// parsing an envelope alone does not establish either condition.
    /// `rate` is aggregate.word, `flags` is aggregate.fields[0], and `count`
    /// is aggregate.frame_count. Zero/negative divisors retain native words
    /// and are diagnosed only if a later phase update actually divides.
    pub const fn from_loaded_sprite(
        resource: u32,
        phase: u32,
        rate: u32,
        flags: u16,
        count: u16,
    ) -> Self {
        Self {
            phase_c: phase,
            resource_8: resource,
            rate_10: rate as i32,
            loop_14: (flags & 1) as u32,
            divisor_18: if flags & 2 != 0 {
                (count as i32) * 2 - 1
            } else {
                count as i32
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderPhaseState {
    pub current: ProviderPhaseEntry,
    pub pending_tail_1c: u32,
    pub cursor_20: u32,
    pub entries: [ProviderPhaseEntry; PROVIDER_QUEUE_ENTRIES],
}

/// Exact 0x40e450 clear: seven current/cursor words become zero. Physical queue
/// entries retain their bytes. This operation reads no cursor or divisor and
/// also clears invalid supplied cursor values without accessing queue storage.
pub fn provider_phase_clear(state: &mut ProviderPhaseState) {
    state.current = ProviderPhaseEntry {
        phase_c: 0,
        resource_8: 0,
        rate_10: 0,
        loop_14: 0,
        divisor_18: 0,
    };
    state.pending_tail_1c = 0;
    state.cursor_20 = 0;
}

/// Append caller-supplied raw metadata through the original 0x40e640 ring path.
///
/// The entry's initial phase/resource are original explicit stack arguments;
/// rate/loop/divisor are the caller's already resolved metadata outputs. A full
/// ring changes nothing. The boolean is portable bookkeeping (accepted/full),
/// not an original return value. No metadata lookup or normalization occurs.
/// Divisors, including zero, remain raw until phase advancement reaches them.
/// When current resource is zero, load the current cursor entry after appending;
/// this may be an earlier queued entry rather than the newly written tail slot.
pub fn provider_phase_enqueue(
    state: &mut ProviderPhaseState,
    entry: ProviderPhaseEntry,
) -> Result<bool, ProviderPhaseError> {
    validate_cursors(state)?;
    let tail = (state.pending_tail_1c + 1) % PROVIDER_QUEUE_ENTRIES as u32;
    if tail == state.cursor_20 {
        return Ok(false);
    }
    let mut next = *state;
    next.entries[next.pending_tail_1c as usize] = entry;
    next.pending_tail_1c = tail;
    if next.current.resource_8 == 0 {
        next.current = next.entries[next.cursor_20 as usize];
        next.cursor_20 = (next.cursor_20 + 1) % PROVIDER_QUEUE_ENTRIES as u32;
    }
    *state = next;
    Ok(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderPhaseError {
    CursorOutOfBounds { offset: u8, word: u32 },
    IntegerDivideByZero,
    IntegerQuotientOverflow,
    FixedDivision(FixedDivError),
}

impl fmt::Display for ProviderPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CursorOutOfBounds { offset, word } => write!(
                f,
                "provider cursor +{offset:#x} is outside its sixteen slots: {word:#x}"
            ),
            Self::IntegerDivideByZero => f.write_str("provider phase divisor is zero"),
            Self::IntegerQuotientOverflow => {
                f.write_str("provider phase signed division quotient exceeds a word")
            }
            Self::FixedDivision(error) => write!(f, "provider carried delta: {error}"),
        }
    }
}

impl core::error::Error for ProviderPhaseError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::FixedDivision(error) => Some(error),
            _ => None,
        }
    }
}

/// Advance using a caller-supplied original delta, without changing queue rows.
///
/// Portable profile validation requires both cursor words in0..16 even for a
/// skipped call. Numeric divisors are checked only when reached: delta0 or a
/// current resource0 skips arithmetic, and unloaded queue entries stay opaque.
/// Signed IDIV truncates toward zero; phase/subtraction/multiplication wrap.
/// A zero-rate row can still fault on its initial IDIV and can switch once.
/// Valid cursor/tail values bound traversal to sixteen phase updates, with at
/// most fifteen queue loads before reaching the tail. No callback or allocation
/// occurs. A fault after a queue load still retains the complete original state.
pub fn provider_phase_step(
    state: &mut ProviderPhaseState,
    mut delta: i32,
) -> Result<(), ProviderPhaseError> {
    validate_cursors(state)?;
    let mut next = *state;
    while delta != 0 && next.current.resource_8 != 0 {
        let old = next.current.phase_c;
        let rate = next.current.rate_10;
        let divisor = next.current.divisor_18;
        let amount = signed_divide(fixed_mul(delta, rate), divisor)?;
        let new = old.wrapping_add(amount as u32);
        next.current.phase_c = new;
        if next.pending_tail_1c == next.cursor_20 {
            break;
        }
        let crossing = ((old ^ new) & 0xffff0000) != 0;
        if !crossing && (next.current.loop_14 != 0 || (new as i32) < 0x10000) && rate != 0 {
            break;
        }
        delta = if rate == 0 {
            0
        } else {
            let numerator = (new.wrapping_sub(old) as i32).wrapping_mul(divisor);
            checked_fixed_div(numerator, rate).map_err(ProviderPhaseError::FixedDivision)?
        };
        next.current = next.entries[next.cursor_20 as usize];
        next.cursor_20 = (next.cursor_20 + 1) % PROVIDER_QUEUE_ENTRIES as u32;
    }
    *state = next;
    Ok(())
}

fn validate_cursors(state: &ProviderPhaseState) -> Result<(), ProviderPhaseError> {
    for (offset, word) in [(0x1c, state.pending_tail_1c), (0x20, state.cursor_20)] {
        if word >= PROVIDER_QUEUE_ENTRIES as u32 {
            return Err(ProviderPhaseError::CursorOutOfBounds { offset, word });
        }
    }
    Ok(())
}

fn signed_divide(numerator: i32, divisor: i32) -> Result<i32, ProviderPhaseError> {
    if divisor == 0 {
        return Err(ProviderPhaseError::IntegerDivideByZero);
    }
    numerator
        .checked_div(divisor)
        .ok_or(ProviderPhaseError::IntegerQuotientOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: i32 = 0x10000;
    const ENTRY: ProviderPhaseEntry = ProviderPhaseEntry {
        phase_c: 0,
        resource_8: 0x18,
        rate_10: ONE,
        loop_14: 1,
        divisor_18: 1,
    };
    fn state() -> ProviderPhaseState {
        ProviderPhaseState {
            current: ENTRY,
            pending_tail_1c: 0,
            cursor_20: 0,
            entries: [ENTRY; 16],
        }
    }

    #[test]
    fn zero_delta_and_resource_skip_reachable_arithmetic_without_normalizing_words() {
        for (delta, resource) in [(0, u32::MAX), (0x51e, 0)] {
            let mut words = state();
            words.current.resource_8 = resource;
            words.current.divisor_18 = 0;
            words.current.phase_c = u32::MAX;
            words.current.loop_14 = 0x80000000;
            words.entries[7].divisor_18 = 0;
            let original = words;
            provider_phase_step(&mut words, delta).unwrap();
            assert_eq!(words, original);
        }
    }

    #[test]
    fn signed_integer_division_truncates_and_phase_addition_wraps_full_words() {
        for (phase, delta, divisor, expected) in [
            (0, -ONE, 3, (-21845_i32) as u32),
            (0, ONE, -3, (-21845_i32) as u32),
            (u32::MAX, 1, 1, 0),
            (0x7fffffff, 1, 1, 0x80000000),
            (0, i32::MIN, 1, 0x80000000),
        ] {
            let mut words = state();
            words.current.phase_c = phase;
            words.current.divisor_18 = divisor;
            let original_entries = words.entries;
            provider_phase_step(&mut words, delta).unwrap();
            assert_eq!(words.current.phase_c, expected);
            assert_eq!(words.entries, original_entries);
            assert_eq!(words.cursor_20, 0);
        }
    }

    #[test]
    fn empty_tail_still_advances_phase_before_ignoring_all_pending_rows() {
        let mut words = state();
        words.current.phase_c = 0xfff0;
        words.entries[0].resource_8 = 99;
        let original = words;
        provider_phase_step(&mut words, 32).unwrap();
        assert_eq!(words.current.phase_c, 0x10010);
        assert_eq!(words.current.resource_8, original.current.resource_8);
        assert_eq!(words.cursor_20, original.cursor_20);
        assert_eq!(words.entries, original.entries);
    }

    #[test]
    fn queue_wrap_and_zero_rate_load_preserve_physical_rows_and_raw_fields() {
        let mut words = state();
        words.current.phase_c = 0xfff0;
        words.cursor_20 = 15;
        words.pending_tail_1c = 1;
        words.entries[15] = ProviderPhaseEntry {
            phase_c: 77,
            rate_10: 0,
            ..ENTRY
        };
        words.entries[0] = ProviderPhaseEntry {
            phase_c: 0xabcdef01,
            resource_8: 9,
            rate_10: -3,
            loop_14: u32::MAX,
            divisor_18: -7,
        };
        let original = words;
        provider_phase_step(&mut words, 32).unwrap();
        assert_eq!(words.cursor_20, 1);
        assert_eq!(words.current, original.entries[0]);
        assert_eq!(words.entries, original.entries);
        assert_eq!(words.pending_tail_1c, original.pending_tail_1c);
    }

    #[test]
    fn queued_resource_zero_stops_at_that_physical_hole_without_skipping_it() {
        let mut words = state();
        words.current.phase_c = 0xfff0;
        words.pending_tail_1c = 2;
        words.entries[0] = ProviderPhaseEntry {
            phase_c: 0x76543210,
            resource_8: 0,
            divisor_18: 0,
            ..ENTRY
        };
        let original = words;
        provider_phase_step(&mut words, 32).unwrap();
        assert_eq!(words.current, original.entries[0]);
        assert_eq!(words.cursor_20, 1);
        assert_eq!(words.entries, original.entries);
    }

    #[test]
    fn signed_phase_loop_and_nonzero_rate_choose_the_exact_switch_gate() {
        for (phase, loop_word, expect_switch) in [
            (0x10001, 0, true),
            (0x10001, 7, false),
            (0xfffffff0, 0, false),
        ] {
            let mut words = state();
            words.current.phase_c = phase;
            words.current.loop_14 = loop_word;
            words.current.divisor_18 = ONE;
            words.pending_tail_1c = 1;
            words.entries[0].resource_8 = 99;
            provider_phase_step(&mut words, 1).unwrap();
            assert_eq!(words.cursor_20, u32::from(expect_switch));
            assert_eq!(
                words.current.resource_8,
                if expect_switch { 99 } else { ENTRY.resource_8 }
            );
        }
        let mut words = state();
        words.current.rate_10 = 0;
        words.pending_tail_1c = 1;
        words.entries[0].resource_8 = 99;
        provider_phase_step(&mut words, 1).unwrap();
        assert_eq!(words.current.resource_8, 99);
        assert_eq!(words.cursor_20, 1);
    }

    #[test]
    fn cursors_early_faults_and_late_loaded_division_faults_retain_complete_state() {
        for offset in [0x1c, 0x20] {
            for bad in [16, u32::MAX] {
                let mut words = state();
                if offset == 0x1c {
                    words.pending_tail_1c = bad;
                } else {
                    words.cursor_20 = bad;
                }
                let original = words;
                assert_eq!(
                    provider_phase_step(&mut words, 0),
                    Err(ProviderPhaseError::CursorOutOfBounds { offset, word: bad })
                );
                assert_eq!(words, original);
            }
        }
        for (delta, divisor, expected) in [
            (1, 0, ProviderPhaseError::IntegerDivideByZero),
            (i32::MIN, -1, ProviderPhaseError::IntegerQuotientOverflow),
        ] {
            let mut words = state();
            words.current.divisor_18 = divisor;
            let original = words;
            assert_eq!(provider_phase_step(&mut words, delta), Err(expected));
            assert_eq!(words, original);
        }
        let mut words = state();
        words.current.phase_c = 0xfff0;
        words.pending_tail_1c = 1;
        words.entries[0].divisor_18 = 0;
        let original = words;
        assert_eq!(
            provider_phase_step(&mut words, 32),
            Err(ProviderPhaseError::IntegerDivideByZero)
        );
        assert_eq!(words, original);
    }

    #[test]
    fn full_ring_traversal_stops_at_tail_and_retains_all_sixteen_owned_entries() {
        let mut words = state();
        words.cursor_20 = 1;
        words.pending_tail_1c = 0;
        words.current.phase_c = 0xffff;
        for (index, entry) in words.entries.iter_mut().enumerate() {
            entry.phase_c = 0xffff;
            entry.resource_8 = 0x18 + index as u32;
        }
        let original = words;
        let mut independent = words;
        provider_phase_step(&mut words, 1).unwrap();
        assert_eq!(words.cursor_20, 0);
        assert_eq!(words.current.resource_8, original.entries[15].resource_8);
        assert_eq!(words.current.phase_c, 0x10000);
        assert_eq!(words.entries, original.entries);
        independent.entries.fill(ENTRY);
        assert_ne!(independent.entries, words.entries);
        assert_eq!(words.entries, original.entries);
    }

    #[test]
    fn clear_zeros_exactly_seven_words_and_retains_all_physical_queue_entries() {
        let mut words = state();
        words.current = ProviderPhaseEntry {
            phase_c: u32::MAX,
            resource_8: 99,
            rate_10: i32::MIN,
            loop_14: 0x80000000,
            divisor_18: -7,
        };
        words.pending_tail_1c = u32::MAX;
        words.cursor_20 = 16;
        for (index, entry) in words.entries.iter_mut().enumerate() {
            entry.phase_c = index as u32;
            entry.divisor_18 = -(index as i32);
        }
        let entries = words.entries;
        provider_phase_clear(&mut words);
        assert_eq!(words.current, crate::test_support::ZERO_ROW);
        assert_eq!(words.pending_tail_1c, 0);
        assert_eq!(words.cursor_20, 0);
        assert_eq!(words.entries, entries);
        provider_phase_step(&mut words, 0x51e).unwrap();
        assert_eq!(words.entries, entries);
    }

    #[test]
    fn enqueue_after_clear_loads_explicit_initial_phase_and_unmodified_raw_metadata() {
        let mut words = state();
        provider_phase_clear(&mut words);
        let entry = ProviderPhaseEntry {
            phase_c: 0x87654321,
            resource_8: 0x18,
            rate_10: -3,
            loop_14: u32::MAX,
            divisor_18: 0,
        };
        let original_entries = words.entries;
        assert_eq!(provider_phase_enqueue(&mut words, entry), Ok(true));
        assert_eq!(words.current, entry);
        assert_eq!(words.entries[0], entry);
        assert_eq!(&words.entries[1..], &original_entries[1..]);
        assert_eq!((words.pending_tail_1c, words.cursor_20), (1, 1));
        let before = words;
        assert_eq!(
            provider_phase_step(&mut words, 0x51e),
            Err(ProviderPhaseError::IntegerDivideByZero)
        );
        assert_eq!(words, before);
    }

    #[test]
    fn enqueue_wrap_full_and_invalid_cursors_preserve_exact_record_identity() {
        let incoming = ProviderPhaseEntry {
            resource_8: 99,
            ..ENTRY
        };
        let mut words = state();
        words.pending_tail_1c = 15;
        words.cursor_20 = 0;
        let original = words;
        assert_eq!(provider_phase_enqueue(&mut words, incoming), Ok(false));
        assert_eq!(words, original);
        words.cursor_20 = 5;
        let current = words.current;
        assert_eq!(provider_phase_enqueue(&mut words, incoming), Ok(true));
        assert_eq!(words.entries[15], incoming);
        assert_eq!((words.pending_tail_1c, words.cursor_20), (0, 5));
        assert_eq!(words.current, current);
        for (tail, cursor, offset, word) in [(16, 0, 0x1c, 16), (0, u32::MAX, 0x20, u32::MAX)] {
            words.pending_tail_1c = tail;
            words.cursor_20 = cursor;
            let original = words;
            assert_eq!(
                provider_phase_enqueue(&mut words, incoming),
                Err(ProviderPhaseError::CursorOutOfBounds { offset, word })
            );
            assert_eq!(words, original);
        }
    }

    #[test]
    fn empty_current_loads_the_old_cursor_including_a_zero_resource_hole() {
        for resource in [0, 77] {
            let mut words = state();
            words.current.resource_8 = 0;
            words.cursor_20 = 1;
            words.pending_tail_1c = 3;
            words.entries[1] = ProviderPhaseEntry {
                phase_c: 123,
                resource_8: resource,
                ..ENTRY
            };
            let queued = words.entries[1];
            let incoming = ProviderPhaseEntry {
                resource_8: 99,
                ..ENTRY
            };
            assert_eq!(provider_phase_enqueue(&mut words, incoming), Ok(true));
            assert_eq!(words.current, queued);
            assert_eq!(words.entries[3], incoming);
            assert_eq!((words.pending_tail_1c, words.cursor_20), (4, 2));
        }
    }

    #[test]
    fn caller_supplied_windup_advances_only_on_steps_before_explicit_clear_and_air_enqueue() {
        let mut words = state();
        provider_phase_clear(&mut words);
        let windup = ProviderPhaseEntry {
            loop_14: 0,
            ..ENTRY
        };
        provider_phase_enqueue(&mut words, windup).unwrap();
        for _ in 0..50 {
            provider_phase_step(&mut words, 0x51e).unwrap();
        }
        assert_eq!(words.current.resource_8, 0x18);
        assert_eq!(words.current.phase_c, 65500);
        assert!((words.current.phase_c as i32) < 0x10000);
        provider_phase_step(&mut words, 0x51e).unwrap();
        assert_eq!(words.current.phase_c, 66810);
        assert!((words.current.phase_c as i32) >= 0x10000);
        // These values are explicit synthetic metadata, not original timing defaults.
        let air = ProviderPhaseEntry {
            resource_8: 0x1b,
            ..ENTRY
        };
        let retained_queue = words.entries;
        provider_phase_clear(&mut words);
        assert_eq!(words.entries, retained_queue);
        provider_phase_enqueue(&mut words, air).unwrap();
        assert_eq!(words.current, air);
        assert_eq!((words.pending_tail_1c, words.cursor_20), (1, 1));
    }
}
