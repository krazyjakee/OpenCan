//! Explicit canonical field encoding into caller-owned storage.
//!
//! This is a numeric encoding boundary, not an original save-file layout.
//! Integers use little-endian bytes and retain complete signed word patterns.
//! Fixed records check their full size before writing; callers preflight the
//! complete enclosing session before combining records. No allocation, host
//! pointers, struct padding, implicit RNG draws or inferred defaults are used.

use core::fmt;

use crate::dry_motion_update::DryMotionWords;
use crate::random::GameRandomStates;

pub const DRY_WORD_BYTES: usize = 39 * 4;
pub const RNG_WORD_BYTES: usize = 3 * 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodingError {
    Capacity {
        offset: usize,
        total_needed: usize,
        capacity: usize,
    },
    SizeOverflow {
        offset: usize,
        bytes: usize,
    },
}

impl fmt::Display for EncodingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity {
                offset,
                total_needed,
                capacity,
            } => write!(
                formatter,
                "encoding at byte {offset} needs {total_needed} total bytes; capacity is {capacity}"
            ),
            Self::SizeOverflow { offset, bytes } => write!(
                formatter,
                "encoding length overflows at byte {offset} with {bytes} additional bytes"
            ),
        }
    }
}

impl core::error::Error for EncodingError {}

/// A checked cursor over borrowed output; unwritten bytes remain unchanged.
pub struct Encoder<'a> {
    output: &'a mut [u8],
    position: usize,
}

impl<'a> Encoder<'a> {
    pub fn new(output: &'a mut [u8]) -> Self {
        Self {
            output,
            position: 0,
        }
    }

    pub const fn position(&self) -> usize {
        self.position
    }

    pub fn written(&self) -> &[u8] {
        &self.output[..self.position]
    }

    /// Check an entire forthcoming record or session without writing anything.
    /// `bytes` is additional storage from the current cursor, not an end offset.
    pub fn ensure_capacity(&self, bytes: usize) -> Result<(), EncodingError> {
        let total_needed = self
            .position
            .checked_add(bytes)
            .ok_or(EncodingError::SizeOverflow {
                offset: self.position,
                bytes,
            })?;
        if total_needed > self.output.len() {
            return Err(EncodingError::Capacity {
                offset: self.position,
                total_needed,
                capacity: self.output.len(),
            });
        }
        Ok(())
    }

    /// Write one complete field or retain both cursor and output on error.
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), EncodingError> {
        self.ensure_capacity(bytes.len())?;
        let end = self.position + bytes.len();
        self.output[self.position..end].copy_from_slice(bytes);
        self.position = end;
        Ok(())
    }

    pub fn write_u32(&mut self, value: u32) -> Result<(), EncodingError> {
        self.write_bytes(&value.to_le_bytes())
    }

    pub fn write_u64(&mut self, value: u64) -> Result<(), EncodingError> {
        self.write_bytes(&value.to_le_bytes())
    }

    /// Encode all 39 modeled dry words in a fixed, declared canonical order.
    ///
    /// Order: entry 78/8c/a0/104/130/134/138/154/18c/210/22c/2a0/DC;
    /// position CC/D0, VX, D4/E0/F4, 224/228; B4/B8/BC, response88,
    /// contacted-body VX/VY, 19c/1a0; 84/90/98/a4/a8/7c/128/f8/fc/100.
    /// Word128 is the supplied model identity word, never a host pointer.
    /// Registry/context, contacts, masks and service state are separate records
    /// owned by the enclosing session; they are not implicitly included here.
    pub fn encode_dry_words(&mut self, words: &DryMotionWords) -> Result<(), EncodingError> {
        self.ensure_capacity(DRY_WORD_BYTES)?;
        let contact = &words.contact;
        let landing = &contact.landing;
        let entry = &landing.entry;
        let fields: [u32; DRY_WORD_BYTES / 4] = [
            entry.word_78,
            entry.word_8c,
            entry.word_a0,
            entry.word_104,
            entry.word_130,
            entry.word_134,
            entry.word_138,
            entry.word_154,
            entry.word_18c,
            entry.word_210,
            entry.word_22c,
            entry.word_2a0,
            entry.velocity_y as u32,
            landing.position.x as u32,
            landing.position.y as u32,
            landing.velocity_x as u32,
            landing.angle_d4,
            landing.angular_velocity_e0 as u32,
            landing.wake_f4,
            landing.word_224,
            landing.word_228,
            contact.parameters.horizontal_scale as u32,
            contact.parameters.vertical_scale as u32,
            contact.parameters.tangent_scale as u32,
            contact.response_word_88,
            contact.contact_velocity.x as u32,
            contact.contact_velocity.y as u32,
            contact.word_19c,
            contact.word_1a0,
            words.word_84,
            words.word_90,
            words.word_98 as u32,
            words.word_a4 as u32,
            words.word_a8 as u32,
            words.word_7c,
            words.word_128,
            words.word_f8,
            words.word_fc,
            words.word_100,
        ];
        for field in fields {
            self.write_u32(field)?;
        }
        Ok(())
    }

    /// Encode raw streams in canonical 1138/113c/30c8 order without a draw.
    pub fn encode_rng_states(&mut self, states: GameRandomStates) -> Result<(), EncodingError> {
        self.ensure_capacity(RNG_WORD_BYTES)?;
        for state in [states.state_1138, states.state_113c, states.state_30c8] {
            self.write_u32(state)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_contact::BodyContactParameters;
    use crate::ground_step::GroundPosition;
    use crate::motion_step::MotionVelocity;
    use crate::worm_contact::WormContactWords;
    use crate::worm_landing::WormLandingWords;
    use crate::worm_state_entry::WormStateEntryWords;

    fn dry() -> DryMotionWords {
        DryMotionWords {
            contact: WormContactWords {
                landing: WormLandingWords {
                    entry: WormStateEntryWords {
                        word_78: 0x0102_0304,
                        word_8c: 0xf0e0_d0c0,
                        word_a0: 0x8000_0000,
                        word_104: u32::MAX,
                        word_130: 0x1122_3344,
                        word_134: 0x5566_7788,
                        word_138: 0x99aa_bbcc,
                        word_154: 0xddee_ff00,
                        word_18c: 0x0bad_f00d,
                        word_210: 0x1234_5678,
                        word_22c: 0x8765_4321,
                        word_2a0: 0xdead_beef,
                        velocity_y: i32::MIN + 0x1234,
                    },
                    position: GroundPosition { x: -1, y: i32::MIN },
                    velocity_x: i32::MAX,
                    angle_d4: 0xabcd_ef01,
                    angular_velocity_e0: -2,
                    wake_f4: 0x7c6b_5a49,
                    word_224: 0x3141_5926,
                    word_228: 0x2718_2818,
                },
                parameters: BodyContactParameters {
                    horizontal_scale: -3,
                    vertical_scale: -0x123_4567,
                    tangent_scale: i32::MIN + 1,
                },
                response_word_88: 0x0100_0000,
                contact_velocity: MotionVelocity::new(i32::MAX - 1, -0x0102_0304),
                word_19c: 0x0403_0201,
                word_1a0: 0xfedc_ba98,
            },
            word_84: 0,
            word_90: 1,
            word_98: -4,
            word_a4: i32::MIN,
            word_a8: i32::MAX,
            word_7c: 0x00e4_6200,
            word_128: 0x1020_3040,
            word_f8: 0x5060_7080,
            word_fc: 0x90a0_b0c0,
            word_100: 0xd0e0_f000,
        }
    }

    fn random() -> GameRandomStates {
        GameRandomStates {
            state_30c8: 0x99aa_bbcc,
            state_113c: 0x5566_7788,
            state_1138: 0x1122_3344,
        }
    }

    #[test]
    fn dry_record_matches_independent_explicit_little_endian_golden() {
        let words = dry();
        let before = words;
        let mut output = [0xa5; DRY_WORD_BYTES + 1];
        let golden = [
            0x04, 0x03, 0x02, 0x01, 0xc0, 0xd0, 0xe0, 0xf0, 0x00, 0x00, 0x00, 0x80, 0xff, 0xff,
            0xff, 0xff, 0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55, 0xcc, 0xbb, 0xaa, 0x99,
            0x00, 0xff, 0xee, 0xdd, 0x0d, 0xf0, 0xad, 0x0b, 0x78, 0x56, 0x34, 0x12, 0x21, 0x43,
            0x65, 0x87, 0xef, 0xbe, 0xad, 0xde, 0x34, 0x12, 0x00, 0x80, 0xff, 0xff, 0xff, 0xff,
            0x00, 0x00, 0x00, 0x80, 0xff, 0xff, 0xff, 0x7f, 0x01, 0xef, 0xcd, 0xab, 0xfe, 0xff,
            0xff, 0xff, 0x49, 0x5a, 0x6b, 0x7c, 0x26, 0x59, 0x41, 0x31, 0x18, 0x28, 0x18, 0x27,
            0xfd, 0xff, 0xff, 0xff, 0x99, 0xba, 0xdc, 0xfe, 0x01, 0x00, 0x00, 0x80, 0x00, 0x00,
            0x00, 0x01, 0xfe, 0xff, 0xff, 0x7f, 0xfc, 0xfc, 0xfd, 0xfe, 0x01, 0x02, 0x03, 0x04,
            0x98, 0xba, 0xdc, 0xfe, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0xfc, 0xff,
            0xff, 0xff, 0x00, 0x00, 0x00, 0x80, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x62, 0xe4, 0x00,
            0x40, 0x30, 0x20, 0x10, 0x80, 0x70, 0x60, 0x50, 0xc0, 0xb0, 0xa0, 0x90, 0x00, 0xf0,
            0xe0, 0xd0,
        ];
        {
            let mut encoder = Encoder::new(&mut output);
            encoder.encode_dry_words(&words).unwrap();
            assert_eq!(encoder.position(), DRY_WORD_BYTES);
            assert_eq!(encoder.written(), golden);
        }
        assert_eq!(output[DRY_WORD_BYTES], 0xa5);
        assert_eq!(words, before);
    }

    #[test]
    fn random_record_uses_stream_identity_order_without_advancing_states() {
        let states = random();
        let before = states;
        let mut output = [0; RNG_WORD_BYTES];
        let mut encoder = Encoder::new(&mut output);
        encoder.encode_rng_states(states).unwrap();
        assert_eq!(
            encoder.written(),
            [
                0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55, 0xcc, 0xbb, 0xaa, 0x99,
            ]
        );
        assert_eq!(states, before);
    }

    #[test]
    fn each_record_preflights_from_current_offset_before_any_partial_write() {
        for (record, bytes) in [(0, DRY_WORD_BYTES), (1, RNG_WORD_BYTES)] {
            let mut output = [0xa5; DRY_WORD_BYTES + 4];
            {
                let mut encoder = Encoder::new(&mut output[..bytes + 3]);
                encoder.write_u32(0x1122_3344).unwrap();
                let result = match record {
                    0 => encoder.encode_dry_words(&dry()),
                    _ => encoder.encode_rng_states(random()),
                };
                assert_eq!(
                    result,
                    Err(EncodingError::Capacity {
                        offset: 4,
                        total_needed: bytes + 4,
                        capacity: bytes + 3,
                    })
                );
                assert_eq!(encoder.position(), 4);
                assert_eq!(encoder.written(), [0x44, 0x33, 0x22, 0x11]);
            }
            assert!(output[4..].iter().all(|byte| *byte == 0xa5));
        }
    }

    #[test]
    fn primitives_preserve_full_bits_and_reject_an_entire_oversized_field() {
        let mut output = [0xa5; 20];
        {
            let mut encoder = Encoder::new(&mut output);
            encoder.write_u32(0x1234_5678).unwrap();
            encoder.write_u32(-2_i32 as u32).unwrap();
            encoder.write_u64(0x0102_0304_0506_0708).unwrap();
            encoder.write_bytes(&[0x00, 0xff]).unwrap();
            assert_eq!(
                encoder.written(),
                [
                    0x78, 0x56, 0x34, 0x12, 0xfe, 0xff, 0xff, 0xff, 0x08, 0x07, 0x06, 0x05, 0x04,
                    0x03, 0x02, 0x01, 0x00, 0xff,
                ]
            );
            assert_eq!(
                encoder.write_u32(0),
                Err(EncodingError::Capacity {
                    offset: 18,
                    total_needed: 22,
                    capacity: 20,
                })
            );
            assert_eq!(encoder.position(), 18);
            encoder.write_bytes(&[]).unwrap();
            assert_eq!(encoder.position(), 18);
        }
        assert_eq!(output[18..], [0xa5, 0xa5]);
    }

    #[test]
    fn size_overflow_and_empty_storage_have_no_effects() {
        let mut output = [0xa5; 1];
        let mut encoder = Encoder::new(&mut output);
        assert_eq!(
            encoder.ensure_capacity(usize::MAX),
            Err(EncodingError::Capacity {
                offset: 0,
                total_needed: usize::MAX,
                capacity: 1,
            })
        );
        assert_eq!(encoder.position(), 0);
        encoder.write_bytes(&[0x42]).unwrap();
        assert_eq!(
            encoder.ensure_capacity(usize::MAX),
            Err(EncodingError::SizeOverflow {
                offset: 1,
                bytes: usize::MAX,
            })
        );
        assert_eq!(encoder.written(), [0x42]);
        let mut empty = [];
        let mut encoder = Encoder::new(&mut empty);
        encoder.write_bytes(&[]).unwrap();
        assert_eq!(
            encoder.write_u32(u32::MAX),
            Err(EncodingError::Capacity {
                offset: 0,
                total_needed: 4,
                capacity: 0,
            })
        );
        assert_eq!(encoder.position(), 0);
    }
}
