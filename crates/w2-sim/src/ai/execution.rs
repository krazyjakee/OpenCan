use super::{CpuAction, CpuAim, CpuProfile};

/// All27 destinations of the original64..7e CPU phase dispatch. Family names
/// retain their raw identities until their separate weapon owner is bound.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum CpuPhase {
    Initialize = 0x64,
    Retire,
    Move,
    PrepareAim,
    Aim,
    Charge,
    Escape,
    WaitStanding,
    Family6c,
    Family6d,
    Family6e,
    Family6f,
    Family70,
    Family71,
    Family72,
    Family73,
    Family74,
    Family75,
    Family76,
    Family77,
    Family78,
    Family79,
    Family7a,
    Plan,
    CycleOwner,
    ExecutePlan,
    EndTurn,
}

impl CpuPhase {
    pub const fn raw(self) -> u8 {
        self as u8
    }

    /// Choosing a worm: planning, cycling to the next worm and returning to
    /// the chosen one.
    pub const fn deciding(self) -> bool {
        matches!(self, Self::Plan | Self::CycleOwner | Self::ExecutePlan)
    }
}

/// Visits before a phase's first work, as the original's455170 waits.
pub const CPU_PHASE_DELAY: u8 = 10;
/// Visits before a deciding phase's work. Deliberately shorter than the
/// original's ten: there a CPU team spent about four seconds stepping
/// through its worms before choosing one, which read as indecision.
pub const CPU_DECIDING_DELAY: u8 = 3;
/// The pause while a worm considers its shots (the original's fifty visits,
/// a full second, shortened for the same reason).
pub const CPU_THINKING_DELAY: u8 = 12;

/// An observation of the sole live worm, corresponding to query7d3. It owns
/// no health, position, inventory or charge state apart from this borrowed view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuActorObservation {
    pub mode: u32,
    pub angle: i32,
    pub power: i32,
    pub selected_physical: u32,
}

/// Phase result for the normal command producer. World-dependent phases must
/// be dispatched by their actual planner/path owner; they cannot become Skip.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuVisit {
    Idle,
    Action(CpuAction),
    World(CpuPhase),
}

/// Retained original execution cells, separate from the authoritative worm.
/// The full planner supplies the chosen physical weapon, trajectory and path;
/// this state emits commands rather than applying the planned outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuExecution {
    pub profile: CpuProfile,
    pub local_random: u32,
    pub phase: CpuPhase,
    pub continuation: CpuPhase,
    pub delay: u8,
    pub phase_latch: bool,
    pub charge_counter: i32,
    pub aim: CpuAim,
    pub physical: u32,
    pub fuse_seconds: i32,
    pub flight_ticks: i32,
    pub face_direction: i32,
    pub target: [i32; 2],
    pub target_word: u32,
    ///43c6e0's retained2968 word. A nonzero value skips a new escape search.
    pub return_after_direct_fire: bool,
}

impl CpuExecution {
    /// Constructor454e10 copies the shared seed without advancing it.
    pub const fn new(profile: CpuProfile, shared_1138: u32) -> Self {
        Self {
            profile,
            local_random: shared_1138,
            phase: CpuPhase::Initialize,
            continuation: CpuPhase::Initialize,
            delay: CPU_PHASE_DELAY,
            phase_latch: false,
            charge_counter: 0,
            aim: CpuAim { angle: 0, power: 0 },
            physical: 0,
            fuse_seconds: 0,
            flight_ticks: 0,
            face_direction: 0,
            target: [0; 2],
            target_word: 0,
            return_after_direct_fire: false,
        }
    }

    ///455170 resets the phase latch and starts a ten-visit delay (shorter
    ///while deciding, see `CPU_DECIDING_DELAY`). Entering69 also resets its
    ///retained counter; this transition itself emits no input.
    pub fn transition(&mut self, phase: CpuPhase) {
        self.phase = phase;
        self.phase_latch = false;
        self.delay = if phase.deciding() {
            CPU_DECIDING_DELAY
        } else {
            CPU_PHASE_DELAY
        };
        if phase == CpuPhase::Charge {
            self.charge_counter = 0;
        }
    }

    /// Called once per admitted original work visit after owner synchronization.
    /// A blocked team query prevents even decrementing the delay. Wall time,
    /// rendering, audio and menu-only visits never call this method.
    pub fn visit(
        &mut self,
        blocked_team: bool,
        actor: CpuActorObservation,
        fuse_selectable: bool,
    ) -> CpuVisit {
        if blocked_team {
            return CpuVisit::Idle;
        }
        if self.delay > 0 {
            self.delay -= 1;
            return CpuVisit::Idle;
        }
        let code = match self.phase {
            CpuPhase::PrepareAim => {
                let prepared = self.aim.prepare(self.profile, self.local_random);
                self.aim = prepared.aim;
                self.local_random = prepared.local_random;
                if fuse_selectable {
                    self.fuse_seconds = (self.flight_ticks.wrapping_add(25) / 50).clamp(1, 5);
                }
                let code = if actor.selected_physical == self.physical {
                    if fuse_selectable { 0x6b } else { 0 }
                } else if fuse_selectable {
                    0x6d
                } else {
                    0x6c
                };
                self.transition(CpuPhase::Aim);
                code
            }
            CpuPhase::Aim => {
                if !(0x65..=0x67).contains(&actor.mode) {
                    return CpuVisit::Idle;
                }
                if self.face_direction != 0 {
                    let direction = self.face_direction;
                    self.face_direction = 0;
                    if direction < 0 { 0x66 } else { 0x67 }
                } else if actor.angle == self.aim.angle {
                    self.transition(CpuPhase::Charge);
                    0
                } else if actor.angle > self.aim.angle {
                    0x71
                } else {
                    0x70
                }
            }
            CpuPhase::Charge => {
                if actor.mode == 0x67 {
                    0x68
                } else {
                    if actor.mode != 0x68 {
                        self.transition(CpuPhase::Initialize);
                    }
                    //The actual452f20 branch falls through to this comparison
                    //even after resetting64 for a different actor mode.
                    if actor.power == self.aim.power {
                        self.transition(CpuPhase::Escape);
                        0x69
                    } else {
                        0
                    }
                }
            }
            CpuPhase::Family6c => {
                let prepared = self.aim.prepare_angle(self.profile, self.local_random);
                self.aim = prepared.aim;
                self.local_random = prepared.local_random;
                self.transition(CpuPhase::Family6d);
                if actor.selected_physical != self.physical {
                    0x6c
                } else {
                    0
                }
            }
            CpuPhase::Family6d => {
                if !(0x65..=0x67).contains(&actor.mode) {
                    return CpuVisit::Idle;
                }
                if self.face_direction != 0 {
                    let direction = self.face_direction;
                    self.face_direction = 0;
                    if direction < 0 { 0x66 } else { 0x67 }
                } else if actor.angle != self.aim.angle {
                    if actor.angle > self.aim.angle {
                        0x71
                    } else {
                        0x70
                    }
                } else {
                    self.transition(CpuPhase::Family6e);
                    0x6a
                }
            }
            CpuPhase::Family6e => {
                if !(0x65..=0x67).contains(&actor.mode) {
                    return CpuVisit::Idle;
                }
                if self.return_after_direct_fire {
                    self.transition(CpuPhase::Initialize);
                    0
                } else {
                    return CpuVisit::World(self.phase);
                }
            }
            CpuPhase::Family6f => {
                self.fuse_seconds = 5;
                self.transition(CpuPhase::Family70);
                0x6d
            }
            CpuPhase::Family70 | CpuPhase::Family79 => {
                if !(0x65..=0x67).contains(&actor.mode) {
                    return CpuVisit::Idle;
                }
                if self.face_direction != 0 {
                    let direction = self.face_direction;
                    self.face_direction = 0;
                    if direction < 0 { 0x66 } else { 0x67 }
                } else {
                    let next = if self.phase == CpuPhase::Family70 {
                        CpuPhase::Family71
                    } else {
                        CpuPhase::Family7a
                    };
                    self.transition(next);
                    0x6a
                }
            }
            CpuPhase::Family72 => {
                let mut random = crate::random::GameRandom::new(self.local_random);
                let centered = ((random.next_u32() & 0x00ff_ff00) >> 8) as i32 - 0x8000;
                self.local_random = random.state();
                self.target[0] = self.target[0].wrapping_add(
                    (100 - i32::from(self.profile.skill()))
                        .wrapping_mul(centered)
                        .wrapping_mul(2),
                );
                self.transition(CpuPhase::Family73);
                0x6e
            }
            CpuPhase::Family73 | CpuPhase::Family76 => {
                if !(0x65..=0x67).contains(&actor.mode) {
                    return CpuVisit::Idle;
                }
                let next = if self.phase == CpuPhase::Family73 {
                    CpuPhase::Family74
                } else {
                    CpuPhase::Family77
                };
                self.transition(next);
                0x6a
            }
            CpuPhase::Family75 => {
                self.transition(CpuPhase::Family76);
                0x6e
            }
            CpuPhase::Family77 => {
                if (0x65..=0x67).contains(&actor.mode) {
                    self.transition(CpuPhase::Initialize);
                }
                0
            }
            CpuPhase::Family78 => {
                self.transition(CpuPhase::Family79);
                if actor.selected_physical != self.physical {
                    0x6c
                } else {
                    0
                }
            }
            CpuPhase::WaitStanding => {
                if actor.mode == 0x65 {
                    self.transition(self.continuation);
                }
                0
            }
            CpuPhase::CycleOwner => {
                self.transition(self.continuation);
                0x6f
            }
            CpuPhase::EndTurn => {
                self.transition(CpuPhase::Retire);
                0x64
            }
            phase => return CpuVisit::World(phase),
        };
        if code == 0 {
            CpuVisit::Idle
        } else {
            CpuVisit::Action(CpuAction {
                code,
                physical: self.physical,
                fuse_seconds: self.fuse_seconds,
                target_pixels: self.target.map(|word| word >> 16),
                target_word: self.target_word,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor() -> CpuActorObservation {
        CpuActorObservation {
            mode: 0x67,
            angle: 0x8000,
            power: 0,
            selected_physical: 1,
        }
    }

    #[test]
    fn blocked_owner_does_not_spend_a_delay_visit_or_draw() {
        let mut execution = CpuExecution::new(CpuProfile::new(50, 0), 123);
        let before = execution;
        assert_eq!(execution.visit(true, actor(), false), CpuVisit::Idle);
        assert_eq!(execution, before);
        for _ in 0..10 {
            assert_eq!(execution.visit(false, actor(), false), CpuVisit::Idle);
        }
        assert_eq!(
            execution.visit(false, actor(), false),
            CpuVisit::World(CpuPhase::Initialize)
        );
        assert_eq!(execution.local_random, 123);
    }

    #[test]
    fn emits_real_begin_then_only_exact_power_release_and_keeps_transition_delay() {
        let mut execution = CpuExecution::new(CpuProfile::new(100, 0), 0);
        execution.phase = CpuPhase::Charge;
        execution.delay = 0;
        execution.aim.power = 6111;
        let CpuVisit::Action(command) = execution.visit(false, actor(), false) else {
            panic!("real BeginCharge")
        };
        assert_eq!(command.code, 0x68);
        let charged = CpuActorObservation {
            mode: 0x68,
            power: 5238,
            ..actor()
        };
        assert_eq!(execution.visit(false, charged, false), CpuVisit::Idle);
        let CpuVisit::Action(command) = execution.visit(
            false,
            CpuActorObservation {
                power: 6111,
                ..charged
            },
            false,
        ) else {
            panic!("exact release")
        };
        assert_eq!(command.code, 0x69);
        assert_eq!(execution.phase, CpuPhase::Escape);
        assert_eq!(execution.delay, 10);
        assert_eq!(execution.local_random, 0);
    }
}
