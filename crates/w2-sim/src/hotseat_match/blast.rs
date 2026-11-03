//! Original413fa0 blast falloff and selected impulse arithmetic.

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

use super::normalize_vector;
use crate::common_effects::CommonExplosion;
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

/// Original41a850: the worm-hit particles a blast or direct hit throws off
/// its receiver, as complete twelve-word45c920 packets at layer60000. Each of
/// the `2 * (amount / 20) + 1` particles draws its phase step, Y then X from
/// the gameplay1138 stream, so a caller that drops the packets still keeps
/// the next launch, wind or collision in step. Zero direction/amount<=2 draws
/// none. Shared1154 (the `**redblood**` word) swaps `wormhit1.spr` (297) for
/// `wormhit2.spr` (298). `gravity` is the registry virtual1c Y force.
pub fn blast_effect_particles(
    position: GroundPosition,
    origin: GroundPosition,
    amount: i32,
    red_blood: bool,
    gravity: i32,
    random: &mut GameRandomStreams,
    mut emit: impl FnMut(CommonExplosion),
) -> Result<(), BlastHitError> {
    if !(0..=255).contains(&amount) {
        return Err(BlastHitError::InvalidPower(amount));
    }
    if amount <= 2 {
        return Ok(());
    }
    let Some(normal) = normalize_vector(MotionVelocity::new(
        position.x.wrapping_sub(origin.x),
        position.y.wrapping_sub(origin.y),
    )) else {
        return Ok(());
    };
    let direction = normal.direction;
    // 41a8a1..8af: the fan's half-width and the shared outward speed.
    let half = amount / 20;
    let speed = (amount << 16) / 20 + 0x20000;
    // 41a8ef: CMP 1154,1 / SBB / ADD 298.
    let sprite = if red_blood { 0x298 } else { 0x297 };
    for index in -half..=half {
        let phase = random.next_u32(GameRandomStream::State1138);
        let y = random.next_u32(GameRandomStream::State1138);
        let x = random.next_u32(GameRandomStream::State1138);
        // Spread across the hit direction: X steps by -2*vy, Y by 2*vx.
        let x = ((x & 0xffff) as i32)
            .wrapping_sub(
                direction
                    .y
                    .wrapping_mul(index)
                    .wrapping_mul(2)
                    .wrapping_add(0x8000),
            )
            .wrapping_add(position.x);
        let y = ((y & 0xffff) as i32)
            .wrapping_add(direction.x.wrapping_mul(index).wrapping_mul(2))
            .wrapping_sub(0x8000)
            .wrapping_add(position.y);
        emit(CommonExplosion {
            words: [
                0x60000,
                x as u32,
                y as u32,
                0,
                fixed_mul(direction.x, speed) as u32,
                fixed_mul(direction.y, speed) as u32,
                0,
                gravity as u32,
                sprite,
                0,
                0x10000,
                (phase & 0xffff) / 100 + 0xccc,
            ],
        });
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
        let mut count = 0;
        assert!(
            blast_effect_particles(point, origin, i32::MAX, false, 0, &mut random, |_| count +=
                1)
            .is_err()
        );
        assert_eq!(random, initial);
        blast_effect_particles(origin, origin, 50, false, 0, &mut random, |_| count += 1).unwrap();
        blast_effect_particles(point, origin, 2, false, 0, &mut random, |_| count += 1).unwrap();
        assert_eq!(random, initial);
        assert_eq!(count, 0);
        blast_effect_particles(point, origin, 50, false, 0, &mut random, |_| count += 1).unwrap();
        let mut expected = initial;
        for _ in 0..15 {
            expected.next_u32(GameRandomStream::State1138);
        }
        assert_eq!(random, expected);
        assert_eq!(count, 5);
    }

    /// #97: 41a850 fans `2 * (amount / 20) + 1` particles across the hit
    /// direction, and shared1154 (`**redblood**`) only changes the sprite.
    #[test]
    fn hit_particles_fan_across_the_hit_and_red_blood_swaps_the_sprite() {
        // Hit from the left: direction (1, 0) in 16.16.
        let origin = GroundPosition { x: 0, y: 50 << 16 };
        let position = GroundPosition {
            x: 100 << 16,
            y: 50 << 16,
        };
        let seed = GameRandomStreams::new(11);
        let mut draws = seed;
        let mut expected = [[0_u32; 12]; 5];
        for (row, index) in expected.iter_mut().zip(-2..=2_i32) {
            let phase = draws.next_u32(GameRandomStream::State1138);
            let y = draws.next_u32(GameRandomStream::State1138);
            let x = draws.next_u32(GameRandomStream::State1138);
            *row = [
                0x60000,
                ((x & 0xffff) as i32 - 0x8000 + position.x) as u32,
                ((y & 0xffff) as i32 + 2 * 0x10000 * index - 0x8000 + position.y) as u32,
                0,
                // (50 << 16) / 20 + 0x20000 along +X.
                0x48000,
                0,
                0,
                0x3d70,
                0,
                0,
                0x10000,
                (phase & 0xffff) / 100 + 0xccc,
            ];
        }
        for (red_blood, sprite) in [(false, 0x297), (true, 0x298)] {
            let mut random = seed;
            let mut packets = [[0_u32; 12]; 5];
            let mut count = 0;
            blast_effect_particles(
                position,
                origin,
                50,
                red_blood,
                0x3d70,
                &mut random,
                |packet| {
                    packets[count] = packet.words;
                    count += 1;
                },
            )
            .unwrap();
            assert_eq!(random, draws);
            assert_eq!(count, 5);
            for (packet, mut row) in packets.into_iter().zip(expected) {
                row[8] = sprite;
                assert_eq!(packet, row, "{red_blood}");
            }
        }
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
            blast_effect_particles(
                GroundPosition { x: 1 << 16, y: 0 },
                origin,
                amount,
                false,
                0,
                &mut actual,
                |_| {},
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
