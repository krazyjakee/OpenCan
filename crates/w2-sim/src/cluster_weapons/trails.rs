//!437cc0's retained visual-stream chronology for this family. Presentation
//! may omit the spawned sprites; its113c draws and fractional counter remain.
use crate::ground_step::GroundPosition;
use crate::random::{GameRandomStream, GameRandomStreams};

///Shared headless/render metadata from the retained14 primary preparations.
///The tuple is rate profile, extra sprite and lifetime percentage.
pub fn common_primary_trail(physical: u32) -> Option<(ClusterTrailProfile, u32, i32)> {
    common_trail(physical, false)
}

///42cde0's +9c..+a8 words (sprite, dry rate, lifetime, wet rate) for the
///ordinary bodies. Mortar repeats Bazooka's words and Petrol Bomb Grenade's;
///Mortar's children copy the primary block, then +154 sets their dry rate20.
///Homing Missile and Pigeon store no trail sprite and are not admitted here.
pub fn common_trail(physical: u32, child: bool) -> Option<(ClusterTrailProfile, u32, i32)> {
    let dry_rate = match (physical, child) {
        (1 | 3, false) => 50,
        (3, true) => 20,
        (5 | 37, false) => 0,
        _ => return None,
    };
    Some((
        ClusterTrailProfile {
            dry_rate,
            wet_rate: 50,
        },
        0x275,
        100,
    ))
}

///The actual113c values already consumed by437cc0, in original draw order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterTrailEmission {
    Dry {
        vertical_draw: u32,
        horizontal_draw: u32,
    },
    Wet {
        draw: u32,
    },
}

impl ClusterTrailEmission {
    ///437cc0's twelve45c920 arguments. The proved wrapper forwards these
    ///unchanged to the SAME task7/0,42e receiver; it draws no random word.
    pub fn sprite_words(
        self,
        position: GroundPosition,
        resource: u32,
        lifetime_percent: i32,
    ) -> Option<[u32; 12]> {
        let Self::Dry {
            vertical_draw,
            horizontal_draw,
        } = self
        else {
            return None;
        };
        //Only the proved nonnegative, nonoverflowing lifetime domain is
        //admitted. Do not guess signed/unsigned wrapped division behavior.
        let phase_delta = lifetime_percent.checked_mul(0x147a)?;
        if phase_delta < 0 {
            return None;
        }
        Some([
            0x60000,
            position.x as u32,
            position.y as u32,
            0,
            ((horizontal_draw & 0xffff) as i32 - 0x8000) as u32,
            ((vertical_draw & 0xffff) as i32 - 0x8000) as u32,
            0,
            0,
            resource,
            0,
            0x10000,
            (phase_delta / 100) as u32,
        ])
    }

    ///Wet437cc0 uses HIGH16 unsigned modulo3, distinct from41cac0 low&3.
    pub fn bubble_words(self, position: GroundPosition) -> Option<[i32; 5]> {
        let Self::Wet { draw } = self else {
            return None;
        };
        Some([position.x, position.y, 0, 0, ((draw >> 16) % 3) as i32 + 1])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClusterTrailProfile {
    pub dry_rate: i32,
    pub wet_rate: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClusterTrailState {
    pub accumulator: i32,
    /// Independent437bb0 prelude cells, retained by this same physical body.
    pub motion: ProjectileMotionTrail,
}

impl ClusterTrailState {
    /// Call only on a surviving, non-detonating3ea visit, after steering. The
    /// same counter survives transitions between dry and submerged branches.
    /// Fixed family rates bound each visit; no allocation or separate RNG exists.
    pub fn advance(
        &mut self,
        profile: ClusterTrailProfile,
        dry: bool,
        random: &mut GameRandomStreams,
    ) {
        let result = self.advance_with(profile, dry, random, |_| {
            Ok::<_, core::convert::Infallible>(())
        });
        match result {
            Ok(()) => {}
            Err(never) => match never {},
        }
    }

    ///The callback receives consumed words BEFORE subtracting this emission's
    ///fraction, exactly where the original calls45c920/45c120. Allocation
    ///refusal is a successful callback; outer owner errors retain its ordinary
    ///transaction rollback boundary. No packet or draw is recreated by painting.
    pub fn advance_with<E>(
        &mut self,
        profile: ClusterTrailProfile,
        dry: bool,
        random: &mut GameRandomStreams,
        mut emit: impl FnMut(ClusterTrailEmission) -> Result<(), E>,
    ) -> Result<(), E> {
        let (rate, divisor) = if dry {
            (profile.dry_rate, 25)
        } else {
            (profile.wet_rate, 200)
        };
        self.accumulator = self
            .accumulator
            .wrapping_add(rate.wrapping_shl(16) / divisor);
        while self.accumulator > 0xffff {
            let emission = if dry {
                ClusterTrailEmission::Dry {
                    vertical_draw: random.next_u32(GameRandomStream::State113c),
                    horizontal_draw: random.next_u32(GameRandomStream::State113c),
                }
            } else {
                ClusterTrailEmission::Wet {
                    draw: random.next_u32(GameRandomStream::State113c),
                }
            };
            emit(emission)?;
            self.accumulator = self.accumulator.wrapping_sub(0x10000);
        }
        Ok(())
    }
}

/// Original437bb0's motion-driven sprite prelude. This is separate from the
/// dry/wet437cc0 fractional trail above: it has its own158 fraction and15c
/// contact rate, and runs before animation, force jitter and fuse handling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProjectileMotionTrail {
    pub fraction: i32,
    pub rate: i32,
}

impl ProjectileMotionTrail {
    ///4363a0 accumulates this BEFORE impact-category/counter early returns,
    /// for all common body modes. Preserve signed wrapping before division.
    pub fn add_contact(&mut self, incoming: crate::motion_step::MotionVelocity) {
        self.rate = self.rate.wrapping_add(
            incoming
                .x
                .wrapping_abs()
                .wrapping_add(incoming.y.wrapping_abs())
                / 2,
        );
    }

    ///The only437bb0 admission guard is descriptor bit24. In particular wet,
    ///zero owner and pending detonation do not suppress an admitted prelude.
    /// Emit after four113c draws and BEFORE subtracting this particle's fraction.
    /// Callback refusal can succeed; a callback error belongs to the enclosing
    /// match transaction and does not manufacture a compensating RNG draw.
    pub fn advance_with<E>(
        &mut self,
        flags: u32,
        position: GroundPosition,
        random: &mut GameRandomStreams,
        mut emit: impl FnMut([u32; 12]) -> Result<(), E>,
    ) -> Result<(), E> {
        if flags & 0x0100_0000 == 0 {
            return Ok(());
        }
        self.fraction = self.fraction.wrapping_add(self.rate);
        //437bb0 tests the unsigned high word, rather than signed>ffff.
        while self.fraction as u32 & 0xffff_0000 != 0 {
            let vertical = random.next_u32(GameRandomStream::State113c);
            let horizontal = random.next_u32(GameRandomStream::State113c);
            let y = random.next_u32(GameRandomStream::State113c);
            let x = random.next_u32(GameRandomStream::State113c);
            emit([
                0xc0000,
                position
                    .x
                    .wrapping_add(((x & 0xffff) as i32).wrapping_mul(4))
                    .wrapping_sub(0x20000) as u32,
                position
                    .y
                    .wrapping_add(((y & 0xffff) as i32).wrapping_mul(4))
                    .wrapping_sub(0x20000) as u32,
                0,
                ((horizontal & 0xffff) as i32 - 0x8000) as u32,
                ((vertical & 0xffff) as i32 - 0x8000) as u32,
                0,
                0,
                0x1f9,
                0,
                0x10000,
                0x51e,
            ])?;
            self.fraction = self.fraction.wrapping_sub(0x10000);
        }
        self.rate = self.rate.wrapping_sub(0xccc).clamp(0, 0x10000);
        Ok(())
    }
}

#[cfg(test)]
mod callback_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_child_counter_retains_fraction_and_draws_only_the_original_visual_stream() {
        let profile = ClusterTrailProfile {
            dry_rate: 20,
            wet_rate: 50,
        };
        let mut state = ClusterTrailState::default();
        let mut actual = GameRandomStreams::new(123);
        let mut expected = actual;
        state.advance(profile, true, &mut actual);
        assert_eq!(state.accumulator, 52428);
        assert_eq!(actual, expected);
        state.advance(profile, true, &mut actual);
        assert_eq!(state.accumulator, 39320);
        for _ in 0..2 {
            expected.next_u32(GameRandomStream::State113c);
        }
        assert_eq!(actual, expected);
        state.advance(profile, false, &mut actual);
        assert_eq!(state.accumulator, 55704);
        assert_eq!(actual, expected);
        state.advance(profile, false, &mut actual);
        assert_eq!(state.accumulator, 6552);
        expected.next_u32(GameRandomStream::State113c);
        assert_eq!(actual, expected);
        assert_eq!(actual.states().state_1138, 123);
        assert_eq!(actual.states().state_30c8, 123);
    }

    #[test]
    fn all_primary_and_banana_child_dry_visits_retain_counter_without_drawing() {
        let profile = ClusterTrailProfile {
            dry_rate: 0,
            wet_rate: 50,
        };
        let mut state = ClusterTrailState::default();
        let mut random = GameRandomStreams::new(123);
        let before = random;
        for _ in 0..100 {
            state.advance(profile, true, &mut random);
        }
        assert_eq!(state.accumulator, 0);
        assert_eq!(random, before);
        for _ in 0..3 {
            state.advance(profile, false, &mut random);
        }
        assert_eq!(random, before);
        state.advance(profile, false, &mut random);
        let mut expected = before;
        expected.next_u32(GameRandomStream::State113c);
        assert_eq!(random, expected);
        assert_eq!(state.accumulator, 0);
    }
}
