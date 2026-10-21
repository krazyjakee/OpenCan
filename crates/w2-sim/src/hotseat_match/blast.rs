//! Original413fa0 blast falloff and selected impulse arithmetic.

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

use super::normalize_vector;
use crate::random::{GameRandomStream, GameRandomStreams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlastHit {
    pub damage_word: i32,
    pub impulse: MotionVelocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlastHitError {
    InvalidPower(i32),
    Numeric(FixedDivError),
}

/// Original41a850's visual particles draw from the gameplay1138 stream.
/// Keep those draws even when presentation omits particles; otherwise the next
/// launch, wind or collision would diverge. Zero direction/amount<=2 draws none.
pub fn consume_blast_effect_random(
    position: GroundPosition,
    origin: GroundPosition,
    amount: i32,
    random: &mut GameRandomStreams,
) -> Result<(), BlastHitError> {
    if !(0..=255).contains(&amount) {
        return Err(BlastHitError::InvalidPower(amount));
    }
    if amount <= 2
        || normalize_vector(MotionVelocity::new(
            position.x.wrapping_sub(origin.x),
            position.y.wrapping_sub(origin.y),
        ))
        .is_none()
    {
        return Ok(());
    }
    for _ in 0..(2 * (amount / 20) + 1) {
        for _ in 0..3 {
            random.next_u32(GameRandomStream::State1138);
        }
    }
    Ok(())
}

/// Match the original wrapped Manhattan distance, ten-pixel allowance,
/// two-pixel radius extension, fixed division/multiply and signed impulse
/// divisions. The receiver owns health settlement and ordered death handling.
pub fn blast_hit(
    position: GroundPosition,
    origin: GroundPosition,
    power: i32,
    impulse_percent: i32,
) -> Result<BlastHit, BlastHitError> {
    if !(0..=255).contains(&power) {
        return Err(BlastHitError::InvalidPower(power));
    }
    let radius = power.wrapping_add(2).wrapping_mul(0x2_0000);
    let offset = MotionVelocity::new(
        position.x.wrapping_sub(origin.x),
        position.y.wrapping_sub(origin.y),
    );
    let distance = offset
        .x
        .wrapping_abs()
        .wrapping_add(offset.y.wrapping_abs())
        .wrapping_sub(0xa_0000)
        .max(0);
    if radius == 0 || distance > radius {
        return Ok(BlastHit {
            damage_word: 0,
            impulse: MotionVelocity { x: 0, y: 0 },
        });
    }
    let fraction =
        checked_fixed_div(radius.wrapping_sub(distance), radius).map_err(BlastHitError::Numeric)?;
    let damage_word = fixed_mul(power, fraction);
    let impulse = if damage_word == 0 {
        MotionVelocity { x: 0, y: 0 }
    } else if let Some(vector) = normalize_vector(offset) {
        let component = |word: i32| {
            let scaled = word.wrapping_mul(damage_word) / 5;
            impulse_percent.wrapping_mul(scaled) / 100
        };
        MotionVelocity::new(component(vector.direction.x), component(vector.direction.y))
    } else {
        // The checked zero-vector domain has no meaningful original x87
        // direction. The selected exact-center hit still retains its damage.
        MotionVelocity { x: 0, y: 0 }
    };
    Ok(BlastHit {
        damage_word,
        impulse,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_blast_draws_keep_gameplay_stream_and_reject_unbounded_amount_before_consumption() {
        let origin = GroundPosition { x: 0, y: 0 };
        let point = GroundPosition { x: 1 << 16, y: 0 };
        let mut random = GameRandomStreams::new(7);
        let initial = random;
        assert!(consume_blast_effect_random(point, origin, i32::MAX, &mut random).is_err());
        assert_eq!(random, initial);
        consume_blast_effect_random(origin, origin, 50, &mut random).unwrap();
        consume_blast_effect_random(point, origin, 2, &mut random).unwrap();
        assert_eq!(random, initial);
        consume_blast_effect_random(point, origin, 50, &mut random).unwrap();
        let mut expected = initial;
        for _ in 0..15 {
            expected.next_u32(GameRandomStream::State1138);
        }
        assert_eq!(random, expected);
    }

    #[test]
    fn selected_blast_falloff_keeps_exact_integer_damage_and_separate_impulse_divisions() {
        let origin = GroundPosition { x: 0, y: 0 };
        assert_eq!(blast_hit(origin, origin, 50, 100).unwrap().damage_word, 50);
        let hit = blast_hit(GroundPosition { x: 62 << 16, y: 0 }, origin, 50, 100).unwrap();
        assert_eq!(hit.damage_word, 25);
        assert_eq!(hit.impulse, MotionVelocity { x: 5 << 16, y: 0 });
        assert_eq!(
            blast_hit(GroundPosition { x: 115 << 16, y: 0 }, origin, 50, 100)
                .unwrap()
                .damage_word,
            0
        );
        assert_eq!(
            blast_hit(origin, origin, -1, 100),
            Err(BlastHitError::InvalidPower(-1))
        );
    }

    #[test]
    fn full_unsigned_game_damage_domain_preserves_center_damage_and_effect_draws() {
        let origin = GroundPosition { x: 0, y: 0 };
        for amount in [201, 254, 255] {
            assert_eq!(
                blast_hit(origin, origin, amount, 255).unwrap().damage_word,
                amount
            );
            let mut actual = GameRandomStreams::new(123);
            let mut expected = actual;
            consume_blast_effect_random(
                GroundPosition { x: 1 << 16, y: 0 },
                origin,
                amount,
                &mut actual,
            )
            .unwrap();
            for _ in 0..3 * (2 * (amount / 20) + 1) {
                expected.next_u32(GameRandomStream::State1138);
            }
            assert_eq!(actual, expected);
        }
        assert_eq!(
            blast_hit(origin, origin, 256, 100),
            Err(BlastHitError::InvalidPower(256))
        );
    }
}
