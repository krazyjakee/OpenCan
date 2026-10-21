//! Selected class1/mode2 weapon controls:424460,423490,420540 and4238b0.

use super::phase_vector;
use crate::ground_step::GroundPosition;
use crate::launch_record::{LaunchRecordInput, launch_record_words};
use crate::random::{GameRandomStream, GameRandomStreams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotPhase {
    Aiming,
    Charging,
    BeforeLaunch,
    AfterLaunch,
    Finishing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShootingState {
    pub phase: ShotPhase,
    /// Original220:0 points down,8000 horizontal,10000 up.
    pub aim: i32,
    pub charge: i32,
    pub fuse: u8,
    pub high_bounce: bool,
    remaining: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotEffect {
    None,
    Launch([u32; 11]),
    Finished,
}

impl ShootingState {
    pub const fn remaining(&self) -> i32 {
        self.remaining
    }
    /// Fuse/bounce are explicit retained match choices, not inferred native
    /// defaults. Aim8000 is the ordinary actor's initialized horizontal aim.
    pub fn new(fuse: u8, high_bounce: bool) -> Option<Self> {
        (fuse < 5).then_some(Self {
            phase: ShotPhase::Aiming,
            aim: 0x8000,
            charge: 0,
            fuse,
            high_bounce,
            remaining: 0,
        })
    }
    pub fn aim(&mut self, up: bool, down: bool) {
        if self.phase != ShotPhase::Aiming || up == down {
            return;
        }
        self.aim = (self.aim + if up { 0x200 } else { -0x200 }).clamp(0, 0x10000);
        self.aim = ((self.aim.wrapping_shl(7) >> 16) * 65536) / 128;
    }

    /// Call only after the actual actor/turn/ammunition guards pass. Even a
    /// fixed-power class1 launch consumes the original charging voice draw.
    pub fn begin(&mut self, fixed_power_percent: i32, random: &mut GameRandomStreams) -> bool {
        self.begin_with_voice(fixed_power_percent, random).is_some()
    }

    pub fn begin_with_voice(
        &mut self,
        fixed_power_percent: i32,
        random: &mut GameRandomStreams,
    ) -> Option<u32> {
        if self.phase != ShotPhase::Aiming {
            return None;
        }
        let draw = random.next_u32(GameRandomStream::State1138);
        self.charge = 0;
        if fixed_power_percent == 0 {
            self.phase = ShotPhase::Charging;
        } else {
            self.charge = fixed_power_percent.wrapping_shl(16) / 100;
            self.before_launch();
        }
        Some(if draw & 0x10000 == 0 { 0x34 } else { 0xe })
    }

    pub fn release(&mut self) -> bool {
        if self.phase != ShotPhase::Charging {
            return false;
        }
        self.before_launch();
        true
    }

    ///Common actor counter278/phase storage for an already accepted delegate.
    ///No input admission, provider entry, voice or random draw occurs here.
    pub fn set_action_phase(&mut self, phase: ShotPhase, countdown: i32) {
        self.phase = phase;
        self.remaining = countdown;
    }

    /// Device/focus cancellation is a host operation, with no original fire
    /// event and no launch draw, ammo acknowledgment or projectile.
    pub fn cancel(&mut self) {
        if self.phase == ShotPhase::Charging {
            self.phase = ShotPhase::Aiming;
            self.charge = 0;
            self.remaining = 0;
        }
    }

    fn before_launch(&mut self) {
        self.phase = ShotPhase::BeforeLaunch;
        self.remaining = 1;
    }

    /// Abandon the shooting delegate while retaining its charge/aim/fuse words.
    /// The weapon consumer flushes an already armed ammo acknowledgement once.
    pub fn interrupt(&mut self) {
        self.phase = ShotPhase::Aiming;
        self.remaining = 0;
    }

    /// One actual entity-control visit, after ordered inputs. The original
    /// compares the previous countdown with zero, so release does not fire in
    /// the same visit. Only named ordinary bazooka/grenade profiles are admitted.
    pub fn advance(
        &mut self,
        grenade: bool,
        position: GroundPosition,
        facing: i32,
        identity: [u32; 2],
        random: &mut GameRandomStreams,
    ) -> ShotEffect {
        self.advance_weapon(
            if grenade { 5 } else { 1 },
            [0; 2],
            position,
            facing,
            identity,
            random,
        )
    }

    /// The same shooting visit with explicit original named-weapon/target data.
    /// IDs2/4 select class1 kind7;3 shares kind3 with the bazooka. The launch
    /// packet copies target words unchanged after the human owner accepts them.
    pub fn advance_weapon(
        &mut self,
        weapon: u32,
        target: [u32; 2],
        position: GroundPosition,
        facing: i32,
        identity: [u32; 2],
        random: &mut GameRandomStreams,
    ) -> ShotEffect {
        let grenade = matches!(weapon, 5..=8 | 33 | 34 | 37);
        match self.phase {
            ShotPhase::Aiming => {}
            ShotPhase::Charging => {
                self.charge = self.charge.wrapping_add(0x369);
                if self.charge > 0xffff {
                    self.charge = 0x10000;
                    self.before_launch();
                }
            }
            ShotPhase::BeforeLaunch => {
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    // 424090 draws even though selected subtype2 has no angle
                    // variance. Y uses positive cosine in screen coordinates.
                    random.next_u32(GameRandomStream::State1138);
                    let angle = if facing < 0 {
                        0x20000 - self.aim
                    } else {
                        self.aim
                    };
                    let mut direction = phase_vector((angle / 2) as u16);
                    direction.y = direction.y.wrapping_neg();
                    let muzzle = if grenade {
                        position
                    } else {
                        GroundPosition::new(
                            position.x.wrapping_add(direction.x.wrapping_mul(14)),
                            position.y.wrapping_add(direction.y.wrapping_mul(14)),
                        )
                    };
                    let packet = launch_record_words(LaunchRecordInput {
                        position: muzzle,
                        velocity: direction,
                        descriptor_class: 1,
                        descriptor_subtype: 2,
                        descriptor_kind: if grenade {
                            2
                        } else if matches!(weapon, 2 | 4 | 48) {
                            7
                        } else {
                            3
                        },
                        actor_21c: self.charge,
                        identity,
                        auxiliary: target,
                        selector_294: i32::from(self.high_bounce),
                        selector_290: i32::from(self.fuse),
                    });
                    self.phase = ShotPhase::AfterLaunch;
                    self.remaining = if grenade { 5 } else { 0 };
                    return ShotEffect::Launch(packet);
                }
            }
            ShotPhase::AfterLaunch => {
                let previous = self.remaining;
                self.remaining = self.remaining.wrapping_sub(1);
                if previous == 0 {
                    self.phase = ShotPhase::Finishing;
                }
            }
            ShotPhase::Finishing => {
                self.phase = ShotPhase::Aiming;
                return ShotEffect::Finished;
            }
        }
        ShotEffect::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSITION: GroundPosition = GroundPosition::new(100 << 16, 50 << 16);

    #[test]
    fn charging_caps_on_the_original_visit_and_launch_waits_for_old_zero_countdown() {
        let mut state = ShootingState::new(2, false).unwrap();
        let mut random = GameRandomStreams::new(123);
        let mut expected = random;
        assert!(state.begin(0, &mut random));
        expected.next_u32(GameRandomStream::State1138);
        for _ in 0..75 {
            assert_eq!(
                state.advance(false, POSITION, 1, [1, 2], &mut random),
                ShotEffect::None
            );
        }
        assert_eq!(state.charge, 75 * 0x369);
        assert_eq!(state.phase, ShotPhase::Charging);
        assert_eq!(
            state.advance(false, POSITION, 1, [1, 2], &mut random),
            ShotEffect::None
        );
        assert_eq!(
            (state.phase, state.charge),
            (ShotPhase::BeforeLaunch, 65536)
        );
        assert_eq!(
            state.advance(false, POSITION, 1, [1, 2], &mut random),
            ShotEffect::None
        );
        let ShotEffect::Launch(packet) = state.advance(false, POSITION, 1, [1, 2], &mut random)
        else {
            panic!("original prefire countdown did not launch")
        };
        assert_eq!(
            packet,
            [1, 2, 114 << 16, 50 << 16, 24 << 16, 0, 0, 0, 0, 30, 3000]
        );
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(random, expected);
    }

    #[test]
    fn cancellation_abandons_charge_without_a_launch_draw_or_delayed_projectile() {
        let mut state = ShootingState::new(0, true).unwrap();
        let mut random = GameRandomStreams::new(7);
        state.begin(0, &mut random);
        for _ in 0..20 {
            state.advance(true, POSITION, -1, [2, 1], &mut random);
        }
        let before = random;
        state.cancel();
        assert!(!state.release());
        for _ in 0..100 {
            assert_eq!(
                state.advance(true, POSITION, -1, [2, 1], &mut random),
                ShotEffect::None
            );
        }
        assert_eq!(random, before);
        assert_eq!((state.phase, state.charge), (ShotPhase::Aiming, 0));
    }

    #[test]
    fn reflected_grenade_launch_keeps_origin_and_explicit_fuse_and_bounce() {
        for fuse in 0..5 {
            let mut state = ShootingState::new(fuse, true).unwrap();
            let mut random = GameRandomStreams::new(7);
            state.begin(50, &mut random);
            state.advance(true, POSITION, -1, [2, 1], &mut random);
            let ShotEffect::Launch(packet) = state.advance(true, POSITION, -1, [2, 1], &mut random)
            else {
                panic!("fixed-power selected grenade did not launch")
            };
            assert_eq!(
                packet[2..6],
                [100 << 16, 50 << 16, (-12_i32 << 16) as u32, 0]
            );
            assert_eq!(packet[9..], [60, (u32::from(fuse) + 1) * 1000]);
            for _ in 0..6 {
                assert_eq!(
                    state.advance(true, POSITION, -1, [2, 1], &mut random),
                    ShotEffect::None
                );
            }
            assert_eq!(
                state.advance(true, POSITION, -1, [2, 1], &mut random),
                ShotEffect::Finished
            );
        }
        assert!(ShootingState::new(5, false).is_none());
    }

    #[test]
    fn aim_is_quantized_clamped_and_unavailable_while_charging() {
        let mut state = ShootingState::new(0, false).unwrap();
        state.aim(true, true);
        assert_eq!(state.aim, 0x8000);
        for _ in 0..1000 {
            state.aim(true, false);
        }
        assert_eq!(state.aim, 0x10000);
        for _ in 0..1000 {
            state.aim(false, true);
        }
        assert_eq!(state.aim, 0);
        state.begin(0, &mut GameRandomStreams::new(7));
        state.aim(true, false);
        assert_eq!(state.aim, 0);
    }
}
