//! Original shared eight-buffer allocator and sound parameter arithmetic.
//!
//! The host supplies actual buffer presence and the source's frequency. Gain
//! requests retain their signed external-table index. No waveform, original
//! lookup table, logical-handle bound, or native pointer is included here.

use crate::sound_plan::SoundRequestWords;

pub const ORIGINAL_VOICE_SLOTS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceSlotWords {
    pub buffer_present: bool,
    pub priority: i32,
    pub handle: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceAllocation {
    pub slot: usize,
    /// Victim's full nonnegative logical index; the caller validates its map.
    pub invalidate_handle: Option<u32>,
    /// Stop (+0x48), release (+8), and clear precede duplication of a victim.
    pub stop_and_release: bool,
}

/// `0x43d4c0`: first empty buffer wins; a full set uses the LAST equal minimum
/// signed priority. A requested priority below that minimum fails unchanged.
pub fn allocate(
    slots: [VoiceSlotWords; ORIGINAL_VOICE_SLOTS],
    priority: i32,
) -> Option<VoiceAllocation> {
    let mut lowest = 0;
    for (slot, voice) in slots.iter().enumerate() {
        if !voice.buffer_present {
            return Some(VoiceAllocation {
                slot,
                invalidate_handle: None,
                stop_and_release: false,
            });
        }
        if voice.priority <= slots[lowest].priority {
            lowest = slot;
        }
    }
    let victim = slots[lowest];
    (victim.priority <= priority).then_some(VoiceAllocation {
        slot: lowest,
        invalidate_handle: (victim.handle >= 0).then_some(victim.handle as u32),
        stop_and_release: true,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundPlanError {
    Closed,
    InvalidId(u32),
    MissingSource(u32),
    VoicesFull,
    FrequencyDivisionByZero,
    FrequencyDivisionOverflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundParameters {
    pub original: SoundRequestWords,
    pub source_id: u32,
    pub priority: i32,
    pub looped: bool,
    /// Original clamped fourth word times 3/4, stored at slot +0x24.
    pub gain_coefficient: i32,
    pub gain_table_index: i32,
    /// Narrowed fixed16 product stored at slot +0x20.
    pub frequency_product: i32,
    /// Signed quotient sent to buffer virtual +0x44.
    pub frequency: i32,
}

pub const fn source_id(words: SoundRequestWords) -> u32 {
    words.flags_and_id & 0xffff
}

pub fn source_gate(
    open: bool,
    present: bool,
    words: SoundRequestWords,
) -> Result<u32, SoundPlanError> {
    if !open {
        return Err(SoundPlanError::Closed);
    }
    let id = source_id(words);
    if !(1..500).contains(&id) {
        return Err(SoundPlanError::InvalidId(id));
    }
    if !present {
        return Err(SoundPlanError::MissingSource(id));
    }
    Ok(id)
}

/// Arithmetic after successful duplication in `0x43d620`. Fifth word remains
/// in the request without acquiring invented semantics. Frequency faults occur
/// after slot stores and buffer-position request in the original; callers must
/// preserve that ordering when reproducing its fault path.
pub fn parameters(
    words: SoundRequestWords,
    base_frequency: i32,
    stored_gain: i32,
    frequency_divisor: i32,
) -> Result<SoundParameters, SoundPlanError> {
    let coefficient = (words.word_4 as i32).clamp(0, 65536) * 3 / 4;
    let gain = if words.flags_and_id & 0x20000 == 0 {
        fixed(stored_gain, coefficient)
    } else {
        coefficient
    };
    let product = fixed(base_frequency, words.word_3 as i32);
    let frequency = product
        .checked_div(frequency_divisor)
        .ok_or(if frequency_divisor == 0 {
            SoundPlanError::FrequencyDivisionByZero
        } else {
            SoundPlanError::FrequencyDivisionOverflow
        })?;
    Ok(SoundParameters {
        original: words,
        source_id: source_id(words),
        priority: words.word_2 as i32,
        looped: words.flags_and_id & 0x10000 != 0,
        gain_coefficient: coefficient,
        gain_table_index: gain.wrapping_shl(6) >> 16,
        frequency_product: product,
        frequency,
    })
}

const fn fixed(left: i32, right: i32) -> i32 {
    ((left as i64 * right as i64) >> 16) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn occupied(priority: i32, handle: i32) -> VoiceSlotWords {
        VoiceSlotWords {
            buffer_present: true,
            priority,
            handle,
        }
    }
    fn request(flags_and_id: u32, volume: i32) -> SoundRequestWords {
        SoundRequestWords {
            flags_and_id,
            word_2: 0x80000000,
            word_3: 65536,
            word_4: volume as u32,
            word_5: 0xdeadbeef,
        }
    }

    #[test]
    fn first_free_slot_wins_even_when_later_priorities_are_lower() {
        for free in 0..8 {
            let mut slots = [occupied(i32::MIN, 14); 8];
            slots[free].buffer_present = false;
            assert_eq!(
                allocate(slots, i32::MIN),
                Some(VoiceAllocation {
                    slot: free,
                    invalidate_handle: None,
                    stop_and_release: false
                })
            );
        }
    }

    #[test]
    fn full_slots_use_signed_minimum_last_equal_and_accept_equal_request() {
        let mut slots = [occupied(4, -1); 8];
        slots[1] = occupied(-17, 3);
        slots[6] = occupied(-17, i32::MAX);
        slots[7] = occupied(i32::MAX, 5);
        assert_eq!(allocate(slots, -18), None);
        assert_eq!(
            allocate(slots, -17),
            Some(VoiceAllocation {
                slot: 6,
                invalidate_handle: Some(i32::MAX as u32),
                stop_and_release: true
            })
        );
        assert_eq!(
            allocate([occupied(i32::MIN, -1); 8], i32::MIN)
                .unwrap()
                .slot,
            7
        );
    }

    #[test]
    fn source_gates_retain_original_order_and_low_word_identity() {
        assert_eq!(
            source_gate(false, false, request(0, 0)),
            Err(SoundPlanError::Closed)
        );
        for id in [0, 500, 65535] {
            assert_eq!(
                source_gate(true, false, request(id | 0x80000000, 0)),
                Err(SoundPlanError::InvalidId(id))
            );
        }
        assert_eq!(
            source_gate(true, false, request(499, 0)),
            Err(SoundPlanError::MissingSource(499))
        );
        assert_eq!(source_gate(true, true, request(0xffff0001, 0)), Ok(1));
    }

    #[test]
    fn clamp_three_quarters_and_global_bypass_retain_flags_and_fifth_word() {
        for (volume, coefficient, index) in [
            (i32::MIN, 0, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (4, 3, 0),
            (65535, 49151, 47),
            (65536, 49152, 48),
            (i32::MAX, 49152, 48),
        ] {
            let raw = request(0x3001f, volume);
            let plan = parameters(raw, 22050, 0, 1).unwrap();
            assert_eq!(
                (plan.gain_coefficient, plan.gain_table_index),
                (coefficient, index)
            );
            assert!(plan.looped);
            assert_eq!(plan.original, raw);
            assert_eq!(plan.priority, i32::MIN);
        }
        assert_eq!(
            parameters(request(0x1f, 65536), 22050, 32768, 1)
                .unwrap()
                .gain_table_index,
            24
        );
    }

    #[test]
    fn signed_frequency_fixed_product_narrows_before_division_and_faults() {
        let mut raw = request(7, 65536);
        raw.word_3 = (-65536i32) as u32;
        assert_eq!(parameters(raw, 22050, 65536, 2).unwrap().frequency, -11025);
        assert_eq!(
            parameters(raw, 22050, 65536, 0),
            Err(SoundPlanError::FrequencyDivisionByZero)
        );
        raw.word_3 = 65536;
        assert_eq!(
            parameters(raw, i32::MIN, 65536, -1),
            Err(SoundPlanError::FrequencyDivisionOverflow)
        );
        raw.word_3 = 131072;
        assert_eq!(
            parameters(raw, i32::MAX, 65536, 1)
                .unwrap()
                .frequency_product,
            -2
        );
    }
}
