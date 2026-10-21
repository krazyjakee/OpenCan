//!436471..436522 mode3 contact continuation, before base414600 response.
//!35c selects the raw contact EDGE, independently of the earlier category
//!impact mask. Even a zero reverse chance consumes its1138 draw.

use crate::{
    motion_step::MotionVelocity,
    random::{GameRandomStream, GameRandomStreams},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileContactState {
    pub edge_mask: u32,
    pub reverse_percent: i32,
    pub remaining: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectileContactEffect {
    Continue(MotionVelocity),
    Detonate,
}

impl ProjectileContactState {
    /// Selected original mode3 templates: EC/1a0=8,F0/1a4=0,104/1b8=0.
    /// Other body modes and graves never install this scheme continuation.
    pub const fn initialized() -> Self {
        Self {
            edge_mask: 8,
            reverse_percent: 0,
            remaining: 0,
        }
    }

    pub fn contact(
        &mut self,
        velocity: MotionVelocity,
        edge: u32,
        random: &mut GameRandomStreams,
    ) -> ProjectileContactEffect {
        if self.edge_mask & 1u32.wrapping_shl(edge) == 0 {
            return ProjectileContactEffect::Continue(velocity);
        }
        if self.remaining != 0 {
            self.remaining = self.remaining.wrapping_sub(1);
            if self.remaining <= 0 {
                return ProjectileContactEffect::Detonate;
            }
        }
        let draw = random.next_u32(GameRandomStream::State1138);
        if ((draw & 0x3ff) % 100) as i32 >= self.reverse_percent {
            return ProjectileContactEffect::Continue(velocity);
        }
        let reversed = velocity.x.wrapping_neg();
        let y = velocity.y.wrapping_abs();
        ProjectileContactEffect::Continue(MotionVelocity {
            x: if reversed < 0 {
                reversed.wrapping_sub(y)
            } else {
                reversed.wrapping_add(y)
            },
            y: velocity.y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_edge_draws_at_zero_chance_while_equal_category_number_has_no_effect() {
        let velocity = MotionVelocity::new(0x12345, 0x45678);
        let mut state = ProjectileContactState::initialized();
        let mut random = GameRandomStreams::new(123);
        let before = random;
        assert_eq!(
            state.contact(velocity, 18, &mut random),
            ProjectileContactEffect::Continue(velocity)
        );
        assert_eq!(random, before, "terrain category18 is not floor edge3");
        let mut expected = before;
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(
            state.contact(velocity, 3, &mut random),
            ProjectileContactEffect::Continue(velocity)
        );
        assert_eq!(
            random, expected,
            "zero chance must still consume exactly the contact draw"
        );
    }

    #[test]
    fn exhausted_counter_detonates_before_draw_and_other_edges_retain_counter() {
        let velocity = MotionVelocity { x: 7, y: -9 };
        let mut state = ProjectileContactState {
            edge_mask: 8,
            reverse_percent: 100,
            remaining: 2,
        };
        let mut random = GameRandomStreams::new(123);
        let before = random;
        assert_eq!(
            state.contact(velocity, 2, &mut random),
            ProjectileContactEffect::Continue(velocity)
        );
        assert_eq!(state.remaining, 2);
        assert_eq!(random, before);
        assert_eq!(
            state.contact(velocity, 3, &mut random),
            ProjectileContactEffect::Continue(MotionVelocity { x: -16, y: -9 })
        );
        let after_one = random;
        assert_eq!(state.remaining, 1);
        assert_eq!(
            state.contact(velocity, 3, &mut random),
            ProjectileContactEffect::Detonate
        );
        assert_eq!(state.remaining, 0);
        assert_eq!(random, after_one);
        state.remaining = -2;
        assert_eq!(
            state.contact(velocity, 3, &mut random),
            ProjectileContactEffect::Detonate
        );
        assert_eq!(state.remaining, -3);
        assert_eq!(random, after_one);
    }

    #[test]
    fn reverse_branch_preserves_signed_low_word_arithmetic_before_base_response() {
        for (x, y, expected_x) in [
            (7, -9, -16),
            (-7, 9, 16),
            (0, -9, 9),
            (i32::MIN, i32::MIN, 0),
        ] {
            let mut state = ProjectileContactState {
                edge_mask: 8,
                reverse_percent: 100,
                remaining: 0,
            };
            let mut random = GameRandomStreams::new(123);
            assert_eq!(
                state.contact(MotionVelocity { x, y }, 3, &mut random),
                ProjectileContactEffect::Continue(MotionVelocity { x: expected_x, y })
            );
        }
    }
}
