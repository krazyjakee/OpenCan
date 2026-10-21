//! Selected ordinary438fd0/43aa40 lifecycle with explicit settlement admission.

use super::Roster;
use super::roster::MAX_TEAMS;

///`0x403c60`, reached only through `0x415d90`: the roster cell's actual mode
///mirror (written by 415b20 at every worm state entry) is one of knocked
///7d/7e, 81/82 or sinking 83. 43aa40 asks it for the retained owner at
///`0x43ad14` (45bf10 action-replay arming while 4d8 is nonzero) and at
///`0x43adc9` (43af60 ends that owner's control).
pub const fn owner_mode_ends_control(mode: u32) -> bool {
    matches!(mode, 0x7d | 0x7e | 0x81 | 0x82 | 0x83)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnConfig {
    pub turn_seconds: u16,
    pub retreat_seconds: u8,
    /// Controller480, from the explicit setup starting-team choice.
    pub previous_team: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnPhase {
    Selecting,
    Active,
    Retreat,
    Resolving,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnOutcome {
    Winner(u8),
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnEffect {
    None,
    Started { team: u8, worm: u8 },
    ControlsEnded { team: u8 },
    Completed(TurnOutcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnState {
    pub phase: TurnPhase,
    pub active: Option<(u8, u8)>,
    pub turn_ms: i32,
    ///Active43aa40 countdown (4cc), never the earlier descriptor bound.
    pub retreat_ms: i32,
    ///4392a0 accumulated descriptor/OPT bound (4d0).
    pub retreat_bound_ms: i32,
    ///Actual425 acknowledgement (4c8), consumed only by the full415ed0 guard.
    pub shooting_acknowledgement: bool,
    ///Actual424/414 control-ending latch (4a0), independent of turn phase.
    pub controls_ended: bool,
    ///Actual4c4, set by414 retreat expiry, not by every Resolving phase.
    pub retirement_ready: bool,
    ///Actual4b0:433 sets and434 clears. No human/menu trigger is inferred.
    pub controller_blocked: bool,
    ///Actual4b8: a424 whose descriptor5c is nonzero. 438fd0 clears it at
    ///turn start; Skip409 and439400's self-damage reply read it.
    pub attacked: bool,
    ///Actual4fc: the same424 descriptor5c write, cleared only by439400.
    ///It survives turn start until the commentary owner consumes it.
    pub attack_commentary: bool,
    ///Team407e40 A8, one countdown per actual registered team. This is not4b0.
    pub selection_pause_ms: [i32; MAX_TEAMS],
    ///TeamAC, retained across arm/clear/expiry and written by positive409410.
    pub selection_pause_previous_ms: [i32; MAX_TEAMS],
    pub revision: u64,
    pub outcome: Option<TurnOutcome>,
    config: TurnConfig,
    previous_team: u8,
    previous_worms: [u8; MAX_TEAMS],
}

impl TurnState {
    pub const fn config(&self) -> TurnConfig {
        self.config
    }
    pub const fn previous_team(&self) -> u8 {
        self.previous_team
    }
    pub const fn previous_worms(&self) -> [u8; MAX_TEAMS] {
        self.previous_worms
    }
    ///407500 changes the current team's physical worm without selecting a
    ///new turn. Timers, turn revision, team history and retirement stay intact.
    pub fn select_active_worm(&mut self, worm: u8) -> bool {
        if self.phase != TurnPhase::Active {
            return false;
        }
        self.select_current_team_worm(worm)
    }

    ///Original CPU41e reaches the retained team directly, including Retreat.
    ///407500 checks the same live owner, not the human439c80 producer window.
    ///The caller retains owner/health admission and416/413 chronology. This
    ///changes no phase, countdown, revision, team history, pause or outcome.
    pub fn select_cpu_worm(&mut self, worm: u8) -> bool {
        if !matches!(self.phase, TurnPhase::Active | TurnPhase::Retreat) {
            return false;
        }
        self.select_current_team_worm(worm)
    }

    fn select_current_team_worm(&mut self, worm: u8) -> bool {
        let Some((team, _)) = self.active else {
            return false;
        };
        if !(1..=MAX_TEAMS as u8).contains(&team) || !(1..=8).contains(&worm) {
            return false;
        }
        self.active = Some((team, worm));
        self.previous_worms[usize::from(team - 1)] = worm;
        true
    }

    pub fn new(config: TurnConfig) -> Option<Self> {
        if config.previous_team > MAX_TEAMS as u8 || config.turn_seconds == 0 {
            return None;
        }
        Some(Self {
            phase: TurnPhase::Selecting,
            active: None,
            turn_ms: 0,
            retreat_ms: 0,
            retreat_bound_ms: 0,
            shooting_acknowledgement: false,
            controls_ended: false,
            retirement_ready: false,
            controller_blocked: false,
            attacked: false,
            attack_commentary: false,
            //451950 clears the complete allocation;406cd0 also clearsA8.
            //The constructor never supplies another value for retainedAC.
            selection_pause_ms: [0; MAX_TEAMS],
            selection_pause_previous_ms: [0; MAX_TEAMS],
            revision: 0,
            outcome: None,
            previous_team: config.previous_team,
            previous_worms: [0; MAX_TEAMS],
            config,
        })
    }

    ///Compatibility admission for callers without an earlier descriptor424.
    ///The normal engine uses the explicit425/full-roster methods below.
    pub fn shot_finished(&mut self) {
        if self.phase == TurnPhase::Active {
            self.retreat_bound_ms = self
                .retreat_bound_ms
                .max(i32::from(self.config.retreat_seconds) * 1000);
            self.shot_finished_recorded();
        }
    }

    ///4392a0 changes only the accumulated4d0 bound. Recording it cannot start
    ///or extend the distinct active4cc countdown, nor acknowledge ammunition.
    pub fn record_weapon_retirement(&mut self, descriptor_ms: i32, eligible: bool) {
        self.retreat_bound_ms = if descriptor_ms < 0 {
            0
        } else {
            self.retreat_bound_ms.max(descriptor_ms)
        };
        if eligible {
            self.retreat_bound_ms = self
                .retreat_bound_ms
                .max(i32::from(self.config.retreat_seconds) * 1000);
        }
    }

    ///439c80/424 receives the firing principal's actual uses258 and
    ///limit25c (packet words2/3, not the burst ordinal264/total268). The first unequal pair ends controls; later424s cannot clear
    ///the latch, and an already acknowledged shot cannot end them again.
    ///`counts_attack` is the firing weapon's42cde0 descriptor5c. It sets4b8
    ///and4fc on every such424, independent of the control-ending latch.
    pub fn record_firing_sequence(&mut self, uses: i32, limit: i32, counts_attack: bool) {
        if !self.controls_ended && !self.shooting_acknowledgement && uses != limit {
            self.controls_ended = true;
        }
        if counts_attack {
            self.attacked = true;
            self.attack_commentary = true;
        }
    }

    ///Actual439c80/425. The descriptor54 gate is an initializer fact, not a
    ///family name or ammo_pending alias. A non-ending425 leaves the latch alone.
    pub fn acknowledge_shooting(&mut self, descriptor_ends_turn: bool) {
        if self.phase == TurnPhase::Active && descriptor_ends_turn {
            self.shooting_acknowledgement = true;
        }
    }

    ///43aa40 installs4cc from4d0 only after the actual full415ed0 word is zero.
    ///This consumes the controller visit; decrement starts on its NEXT visit.
    pub fn consume_shooting_acknowledgement(&mut self, roster_guard: u32) -> bool {
        if self.phase != TurnPhase::Active || !self.shooting_acknowledgement || roster_guard != 0 {
            return false;
        }
        self.shot_finished_recorded();
        true
    }

    pub fn shot_finished_recorded(&mut self) {
        if self.phase == TurnPhase::Active {
            self.shooting_acknowledgement = false;
            self.retirement_ready = false;
            self.retreat_ms = self.retreat_bound_ms.max(1);
            self.phase = TurnPhase::Retreat;
        }
    }

    ///Literal439c80 receiver only; the caller owns actual event admission.
    pub fn controller_event(&mut self, tag: u32) -> bool {
        match tag {
            0x433 => self.controller_blocked = true,
            0x434 => self.controller_blocked = false,
            _ => return false,
        }
        true
    }

    ///Actual TEAM413's human/nonzero9d38 arm, after its forwarded actor413,
    ///delay visit and407420. The caller emits433 before calling this method.
    ///A manual407500 actor413 never calls it. AC is deliberately retained.
    pub fn arm_selection_pause(&mut self, team: u8, seconds: u8) -> bool {
        if !(1..=MAX_TEAMS as u8).contains(&team) || seconds == 0 {
            return false;
        }
        self.selection_pause_ms[usize::from(team - 1)] = i32::from(seconds) * 1000;
        true
    }

    ///Matching team416/41e/422 clear ONLY a nonzeroA8 before sending434.
    ///An unrelated433 owner is not permission to manufacture that event.
    pub fn clear_selection_pause(&mut self, team: u8) -> bool {
        if !(1..=MAX_TEAMS as u8).contains(&team) {
            return false;
        }
        let remaining = &mut self.selection_pause_ms[usize::from(team - 1)];
        if *remaining == 0 {
            return false;
        }
        *remaining = 0;
        true
    }

    ///One actual team3ea/409410 visit, independent of wall time or actor readiness.
    ///Returns(expired, optional raw cue3c pitch). Cue admission is a separate
    ///host concern and NEVER guards expiry434. Positive visits writeAC even
    ///when no cue is admitted; zero/expiry visits leaveAC unchanged.
    pub fn visit_selection_pause(&mut self, team: u8) -> Option<(bool, Option<i32>)> {
        if !(1..=MAX_TEAMS as u8).contains(&team) {
            return None;
        }
        let index = usize::from(team - 1);
        let old = self.selection_pause_ms[index];
        if old == 0 {
            return Some((false, None));
        }
        let remaining = old.wrapping_sub(20);
        self.selection_pause_ms[index] = remaining;
        if remaining <= 0 {
            self.selection_pause_ms[index] = 0;
            return Some((true, Some(0x13333)));
        }
        let previous = self.selection_pause_previous_ms[index];
        let pitch = (remaining <= 3000 && previous / -1000 != remaining / -1000).then(|| {
            let seconds = remaining.wrapping_add(999) / 1000;
            seconds
                .wrapping_shl(16)
                .wrapping_div(-24)
                .wrapping_add(0x13333)
        });
        self.selection_pause_previous_ms[index] = remaining;
        Some((false, pitch))
    }

    ///43aa40's exact shared274 gate, borrowing the full415ed0 word. No
    ///phase, velocity-only readiness or registry268 value replaces these words.
    pub fn permits_active_elapsed(&self, roster_guard: u32) -> bool {
        !self.controls_ended
            && !self.shooting_acknowledgement
            && self.retreat_ms == 0
            && self.active.is_some()
            && !self.controller_blocked
            && roster_guard == 0
    }

    ///439210 AFTER actual416: clear its owner and independent controller
    ///latches. This is not a general ControlsEnded/Retreat-expiry alias.
    pub fn finish_owner(&mut self) -> bool {
        if self.active.take().is_none() {
            return false;
        }
        self.retirement_ready = false;
        self.shooting_acknowledgement = false;
        self.retreat_ms = 0;
        self.controls_ended = false;
        self.phase = TurnPhase::Resolving;
        true
    }

    pub fn skip(&mut self) -> bool {
        if !matches!(self.phase, TurnPhase::Active | TurnPhase::Retreat) {
            return false;
        }
        self.phase = TurnPhase::Resolving;
        self.controls_ended = false;
        self.shooting_acknowledgement = false;
        self.retirement_ready = false;
        self.retreat_ms = 0;
        true
    }

    /// `actor_ready` means the actual FULL415ed0 roster word is zero, not
    /// physical velocity or a provider-phase alias. `mandatory_resolution`
    /// comes from outstanding committed event/physics/death work.
    /// Presentation never supplies either gate.
    pub fn advance(
        &mut self,
        roster: &Roster,
        actor_ready: bool,
        mandatory_resolution: bool,
    ) -> TurnEffect {
        self.advance_core(roster, actor_ready, mandatory_resolution, None)
    }

    ///Same controller algorithm with the caller's actual4159d0 team queries.
    ///The roster remains the unfiltered living-body/health observation.
    pub fn advance_with_team_health<const N: usize>(
        &mut self,
        roster: &Roster,
        actor_ready: bool,
        mandatory_resolution: bool,
        team_health: [i32; N],
    ) -> TurnEffect {
        let health = core::array::from_fn(|team| {
            team_health
                .get(team)
                .copied()
                .unwrap_or_else(|| roster.team_health(team as u8 + 1))
        });
        self.advance_core(roster, actor_ready, mandatory_resolution, Some(health))
    }

    fn advance_core(
        &mut self,
        roster: &Roster,
        actor_ready: bool,
        mandatory_resolution: bool,
        team_health: Option<[i32; MAX_TEAMS]>,
    ) -> TurnEffect {
        if self.phase == TurnPhase::Complete {
            return TurnEffect::None;
        }
        //An admitted425 can remain pending across nonzero FULL roster words.
        //Neither the turn timer nor retreat countdown advances in that state.
        if self.shooting_acknowledgement {
            return TurnEffect::None;
        }
        if self.phase == TurnPhase::Active
            && actor_ready
            && !self.controls_ended
            && !self.controller_blocked
        {
            self.turn_ms = self.turn_ms.wrapping_sub(20).max(0);
            if self.turn_ms == 0 {
                self.phase = TurnPhase::Resolving;
                return TurnEffect::ControlsEnded {
                    team: self.active.expect("active turn owner").0,
                };
            }
        }
        if self.phase == TurnPhase::Retreat {
            self.retreat_ms = self.retreat_ms.wrapping_sub(20);
            if self.retreat_ms <= 0 {
                self.retreat_ms = 0;
                self.phase = TurnPhase::Resolving;
                self.controls_ended = true;
                self.retirement_ready = true;
                return TurnEffect::ControlsEnded {
                    team: self.active.expect("retreat turn owner").0,
                };
            }
        }
        if self.phase == TurnPhase::Active
            && self.controls_ended
            && actor_ready
            && !mandatory_resolution
        {
            //43aa40's settled415 restores the current principal only AFTER
            //this visit's timer guard. A later repeated action may then aim.
            self.controls_ended = false;
            return TurnEffect::None;
        }
        if !matches!(self.phase, TurnPhase::Selecting | TurnPhase::Resolving)
            || mandatory_resolution
        {
            return TurnEffect::None;
        }
        //Preserve old-entry chronology: default sums are evaluated ONLY
        //after all original Complete/timer/retreat/mandatory early returns.
        let health = team_health
            .unwrap_or_else(|| core::array::from_fn(|team| roster.team_health(team as u8 + 1)));
        let team_count = roster.team_count();
        let mut living = (0..team_count).filter(|team| health[*team] > 0);
        let first = living.next();
        let outcome = match (first, living.next()) {
            (None, _) => Some(TurnOutcome::Draw),
            (Some(team), None) => Some(TurnOutcome::Winner(team as u8 + 1)),
            (Some(_), Some(_)) => None,
        };
        if let Some(outcome) = outcome {
            self.active = None;
            self.phase = TurnPhase::Complete;
            self.outcome = Some(outcome);
            return TurnEffect::Completed(outcome);
        }
        //43aa40 increments480, wraps at11f, and skips nonpositive4159d0.
        let team = (1..=team_count)
            .map(|step| (usize::from(self.previous_team) + step - 1) % team_count + 1)
            .find(|team| health[*team - 1] > 0)
            .expect("at least two registered teams have living worms") as u8;
        let index = usize::from(team - 1);
        let worm = roster
            .next_living_worm(team, self.previous_worms[index])
            .expect("selected registered team has living worms");
        self.previous_team = team;
        self.previous_worms[index] = worm;
        self.active = Some((team, worm));
        self.turn_ms = i32::from(self.config.turn_seconds) * 1000;
        self.retreat_ms = 0;
        self.retreat_bound_ms = i32::from(self.config.retreat_seconds) * 1000;
        self.shooting_acknowledgement = false;
        self.controls_ended = false;
        self.retirement_ready = false;
        self.attacked = false;
        self.phase = TurnPhase::Active;
        self.revision = self.revision.saturating_add(1);
        TurnEffect::Started { team, worm }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotseat_match::{PlacementPool, RosterInput};
    use crate::random::GameRandomStreams;

    pub(super) fn roster() -> Roster {
        Roster::initialize(
            RosterInput {
                counts: [2, 2],
                health: [[100; 8]; 2],
            },
            &mut PlacementPool::new(&[1, 2, 3, 4]).unwrap(),
            &mut GameRandomStreams::new(123),
        )
        .unwrap()
    }

    #[test]
    fn owner_mode_predicate_selects_exactly_the_five_original_switch_cases() {
        let selected: [u32; 5] = [0x7d, 0x7e, 0x81, 0x82, 0x83];
        for mode in 0..0x200 {
            assert_eq!(
                owner_mode_ends_control(mode),
                selected.contains(&mode),
                "{mode:#x}"
            );
        }
        for mode in [0x7f, 0x80, 0x84, 0x1007d, u32::MAX] {
            assert!(!owner_mode_ends_control(mode));
        }
    }

    #[test]
    fn manual_selection_changes_only_the_current_physical_worm_and_its_team_memory() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 2,
        })
        .unwrap();
        assert!(!turn.select_active_worm(2));
        assert_eq!(
            turn.advance(&roster(), true, false),
            TurnEffect::Started { team: 1, worm: 1 }
        );
        let before = turn;
        assert!(turn.select_active_worm(2));
        let mut expected = before;
        expected.active = Some((1, 2));
        expected.previous_worms[0] = 2;
        assert_eq!(turn, expected);
        assert!(turn.select_active_worm(2));
        assert_eq!(turn, expected);
        for worm in [0, 9, 255] {
            assert!(!turn.select_active_worm(worm));
            assert_eq!(turn, expected);
        }
        turn.phase = TurnPhase::Retreat;
        let before = turn;
        assert!(!turn.select_active_worm(1));
        assert_eq!(turn, before);
    }

    #[test]
    fn cpu_raw_same_team_switch_during_retreat_preserves_complete_state_and_human_rejection() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 2,
        })
        .unwrap();
        assert!(matches!(
            turn.advance(&roster(), true, false),
            TurnEffect::Started { team: 1, worm: 1 }
        ));
        assert!(turn.arm_selection_pause(2, 3));
        assert!(turn.controller_event(0x433));
        turn.record_weapon_retirement(1760, true);
        turn.acknowledge_shooting(true);
        assert!(turn.consume_shooting_acknowledgement(0));
        assert_eq!(turn.phase, TurnPhase::Retreat);
        let before = turn;
        assert!(!turn.select_active_worm(2));
        assert_eq!(turn, before);
        for worm in [2, 2, 1] {
            let mut expected = turn;
            expected.active = Some((1, worm));
            expected.previous_worms[0] = worm;
            assert!(turn.select_cpu_worm(worm));
            assert_eq!(
                turn, expected,
                "CPU raw41e must not begin a turn or reset any retained cell"
            );
        }
        let before = turn;
        for worm in [0, 9, 255] {
            assert!(!turn.select_cpu_worm(worm));
            assert_eq!(turn, before);
        }
        assert!(!turn.select_active_worm(2));
        assert_eq!(turn, before);
        for phase in [
            TurnPhase::Selecting,
            TurnPhase::Resolving,
            TurnPhase::Complete,
        ] {
            let mut invalid = before;
            invalid.phase = phase;
            let retained = invalid;
            assert!(!invalid.select_cpu_worm(2));
            assert_eq!(invalid, retained);
        }
        for active in [None, Some((0, 1)), Some((7, 1))] {
            let mut invalid = before;
            invalid.active = active;
            let retained = invalid;
            assert!(!invalid.select_cpu_worm(2));
            assert_eq!(invalid, retained);
        }
    }

    #[test]
    fn timeout_and_retreat_use_accepted_twenty_ms_work_and_wait_for_settlement() {
        let roster = roster();
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 1,
            retreat_seconds: 1,
            previous_team: 2,
        })
        .unwrap();
        assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started { team: 1, worm: 1 }
        );
        for _ in 0..50 {
            assert_eq!(turn.advance(&roster, false, false), TurnEffect::None);
        }
        assert_eq!(turn.turn_ms, 1000);
        for _ in 0..49 {
            assert_eq!(turn.advance(&roster, true, false), TurnEffect::None);
        }
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::ControlsEnded { team: 1 }
        );
        assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started { team: 2, worm: 1 }
        );
        turn.shot_finished();
        for _ in 0..49 {
            assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        }
        assert_eq!(
            turn.advance(&roster, true, true),
            TurnEffect::ControlsEnded { team: 2 }
        );
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started { team: 1, worm: 2 }
        );
    }

    #[test]
    fn simultaneous_final_deaths_produce_a_draw_only_after_mandatory_work_clears() {
        let mut roster = roster();
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 4,
            previous_team: 0,
        })
        .unwrap();
        for worm in roster.worms_mut().iter_mut().flatten() {
            worm.health = 0;
        }
        assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Completed(TurnOutcome::Draw)
        );
        assert_eq!(turn.advance(&roster, true, false), TurnEffect::None);
    }
}

#[cfg(test)]
mod weapon_retirement_tests {
    use super::*;
    #[test]
    fn signed_descriptor_and_roster_qualified_option_are_separate_bounds() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 1,
        })
        .unwrap();
        turn.retreat_bound_ms = 7000;
        turn.record_weapon_retirement(-128000, false);
        assert_eq!(turn.retreat_bound_ms, 0);
        turn.record_weapon_retirement(0, true);
        assert_eq!(turn.retreat_bound_ms, 3000);
        turn.record_weapon_retirement(127000, true);
        assert_eq!(turn.retreat_bound_ms, 127000);
        turn.record_weapon_retirement(1000, false);
        assert_eq!(turn.retreat_bound_ms, 127000);
        turn.record_weapon_retirement(-1, true);
        assert_eq!(turn.retreat_bound_ms, 3000);
        turn.phase = TurnPhase::Active;
        assert_eq!(turn.retreat_ms, 0);
        turn.shot_finished_recorded();
        assert_eq!(turn.retreat_bound_ms, 3000);
        assert_eq!(turn.retreat_ms, 3000);
        assert_eq!(turn.phase, TurnPhase::Retreat);
    }
}

#[cfg(test)]
mod acknowledgement_tests {
    use super::*;

    #[test]
    fn descriptor_bound_and_full_word_acknowledgement_are_distinct_from_the_active_counter() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 0,
        })
        .unwrap();
        turn.phase = TurnPhase::Active;
        turn.active = Some((1, 1));
        turn.turn_ms = 60000;
        turn.record_weapon_retirement(7000, true);
        assert_eq!(turn.retreat_bound_ms, 7000);
        assert_eq!(turn.retreat_ms, 0);
        assert!(!turn.shooting_acknowledgement);
        turn.acknowledge_shooting(false);
        assert!(
            !turn.shooting_acknowledgement,
            "descriptor54 zero is not a terminal425"
        );
        turn.acknowledge_shooting(true);
        for guard in [1, 0x100, 0x10000, 0x80000000, u32::MAX] {
            let before = turn;
            assert!(!turn.consume_shooting_acknowledgement(guard));
            assert_eq!(
                turn, before,
                "test the full415ed0 word, not ready or its low byte"
            );
        }
        assert!(turn.consume_shooting_acknowledgement(0));
        assert!(!turn.shooting_acknowledgement);
        assert_eq!(turn.phase, TurnPhase::Retreat);
        assert_eq!(turn.retreat_ms, 7000);
        assert_eq!(turn.turn_ms, 60000);
        turn.record_weapon_retirement(9000, false);
        assert_eq!(turn.retreat_bound_ms, 9000);
        assert_eq!(
            turn.retreat_ms, 7000,
            "a later bound is not another active-counter install"
        );
        assert!(!turn.consume_shooting_acknowledgement(0));
    }

    #[test]
    fn nonpositive_recorded_bound_installs_one_and_retirement_clears_the_pending_ack() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 0,
            previous_team: 0,
        })
        .unwrap();
        turn.phase = TurnPhase::Active;
        turn.active = Some((1, 1));
        turn.record_weapon_retirement(-1000, false);
        turn.acknowledge_shooting(true);
        assert!(turn.consume_shooting_acknowledgement(0));
        assert_eq!(turn.retreat_bound_ms, 0);
        assert_eq!(turn.retreat_ms, 1);
        turn.phase = TurnPhase::Active;
        turn.acknowledge_shooting(true);
        assert!(turn.skip());
        assert!(!turn.shooting_acknowledgement);
        assert_eq!(turn.retreat_ms, 0);
        assert_eq!(turn.retreat_bound_ms, 0);
    }
}

#[cfg(test)]
mod ending_tests {
    use super::*;

    #[test]
    fn attack_descriptor_sets_both_words_and_turn_start_clears_only_4b8() {
        let roster = super::tests::roster();
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 0,
        })
        .unwrap();
        turn.advance(&roster, true, false);
        turn.record_firing_sequence(1, 1, false);
        assert!(
            !turn.attacked && !turn.attack_commentary,
            "descriptor5c zero"
        );
        turn.record_firing_sequence(1, 1, true);
        assert!(turn.attacked && turn.attack_commentary);
        assert!(
            !turn.controls_ended,
            "equal uses/limit still leave the latch alone"
        );
        turn.skip();
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started { team: 2, worm: 1 }
        );
        assert!(!turn.attacked, "438fd0 clears4b8");
        assert!(turn.attack_commentary, "only439400 clears4fc");
    }

    #[test]
    fn first_manual_use_ends_controls_independently_of_a_one_shot_burst() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 0,
        })
        .unwrap();
        turn.phase = TurnPhase::Active;
        turn.active = Some((1, 1));
        turn.turn_ms = 60000;
        //423b70 packet words2/3 are258/25c. Shotgun first use1/2
        //differs, although its separate automatic burst264/268 is1/1.
        turn.record_firing_sequence(1, 2, true);
        assert!(turn.controls_ended);
        assert!(!turn.shooting_acknowledgement);
        let roster = super::tests::roster();
        assert_eq!(turn.advance(&roster, true, true), TurnEffect::None);
        assert_eq!(turn.turn_ms, 60000);
        assert!(turn.controls_ended);
        turn.record_firing_sequence(2, 2, true);
        assert!(turn.controls_ended, "later equal424 cannot undo414");
        assert_eq!(turn.advance(&roster, false, false), TurnEffect::None);
        assert!(
            turn.controls_ended,
            "velocity-only settlement cannot clear414 while full roster is blocked"
        );
        assert_eq!(turn.turn_ms, 60000);
        assert_eq!(turn.advance(&roster, true, false), TurnEffect::None);
        assert_eq!(
            turn.turn_ms, 60000,
            "settled415 restores only after timer guard"
        );
        assert!(!turn.controls_ended);
        turn.advance(&roster, true, false);
        assert_eq!(turn.turn_ms, 59980);
        turn.acknowledge_shooting(true);
        turn.record_firing_sequence(-1, 0, false);
        assert!(!turn.controls_ended, "acknowledged425 blocks a later414");
        turn.skip();
        assert!(!turn.shooting_acknowledgement);
        assert!(!turn.controls_ended);
    }

    #[test]
    fn acknowledgement_freezes_work_until_the_full_guard_allows_counter_install() {
        let roster = super::tests::roster();
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 1,
            retreat_seconds: 0,
            previous_team: 0,
        })
        .unwrap();
        assert_eq!(
            turn.advance(&roster, true, false),
            TurnEffect::Started { team: 1, worm: 1 }
        );
        turn.record_weapon_retirement(-1, false);
        turn.acknowledge_shooting(true);
        for _ in 0..75 {
            assert_eq!(turn.advance(&roster, true, false), TurnEffect::None);
        }
        assert_eq!(turn.turn_ms, 1000);
        assert_eq!(turn.retreat_ms, 0);
        assert!(!turn.consume_shooting_acknowledgement(0x10000));
        assert!(turn.consume_shooting_acknowledgement(0));
        assert_eq!(turn.retreat_ms, 1);
        assert_eq!(turn.turn_ms, 1000);
        assert_eq!(
            turn.advance(&roster, true, true),
            TurnEffect::ControlsEnded { team: 1 }
        );
        assert_eq!(turn.retreat_ms, 0);
        assert!(turn.controls_ended);
    }
}

#[cfg(test)]
mod selection_pause_tests {
    use super::*;

    fn turn() -> TurnState {
        TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 3,
            previous_team: 2,
        })
        .unwrap()
    }

    #[test]
    fn team_pause_arms_without_aliasing_controller_and_zero_option_preserves_other_owners() {
        let mut state = turn();
        assert_eq!(state.selection_pause_ms, [0; MAX_TEAMS]);
        assert_eq!(state.selection_pause_previous_ms, [0; MAX_TEAMS]);
        state.controller_event(0x433);
        let before = state;
        assert!(!state.clear_selection_pause(1));
        assert_eq!(state, before, "zeroA8 must not clear unrelated4b0");
        assert!(!state.arm_selection_pause(1, 0));
        assert_eq!(state, before);
        for team in [0, 7, 255] {
            assert!(!state.arm_selection_pause(team, 15));
            assert!(!state.clear_selection_pause(team));
            assert_eq!(state.visit_selection_pause(team), None);
            assert_eq!(state, before);
        }
        assert!(state.arm_selection_pause(1, 3));
        assert_eq!(state.selection_pause_ms, [3000, 0, 0, 0, 0, 0]);
        assert!(state.controller_blocked);
        assert!(state.clear_selection_pause(1));
        assert!(
            state.controller_blocked,
            "only actual434 owns controller unblock"
        );
        state.controller_event(0x434);
        assert!(!state.controller_blocked);
    }

    #[test]
    fn exactly_fifty_actual_visits_expire_one_second_without_any_turn_or_rng_resampling() {
        let mut state = turn();
        state.active = Some((1, 2));
        state.phase = TurnPhase::Active;
        state.turn_ms = 60000;
        state.controller_event(0x433);
        state.arm_selection_pause(1, 1);
        let before = state;
        for visit in 1..50 {
            assert_eq!(state.visit_selection_pause(1), Some((false, None)));
            assert_eq!(state.selection_pause_ms, [1000 - visit * 20, 0, 0, 0, 0, 0]);
            assert_eq!(
                state.selection_pause_previous_ms,
                [1000 - visit * 20, 0, 0, 0, 0, 0]
            );
            let mut expected = before;
            expected.selection_pause_ms = state.selection_pause_ms;
            expected.selection_pause_previous_ms = state.selection_pause_previous_ms;
            assert_eq!(state, expected);
        }
        assert_eq!(state.visit_selection_pause(1), Some((true, Some(0x13333))));
        assert_eq!(state.selection_pause_ms, [0; MAX_TEAMS]);
        assert_eq!(
            state.selection_pause_previous_ms,
            [20, 0, 0, 0, 0, 0],
            "expiry bypassesAC write"
        );
        assert!(state.controller_blocked);
        state.controller_event(0x434);
        assert!(!state.controller_blocked);
        let after = state;
        assert_eq!(state.visit_selection_pause(1), Some((false, None)));
        assert_eq!(state, after);
    }

    #[test]
    fn positive_visits_retain_ac_and_exact_signed_second_crossing_pitch() {
        let mut state = turn();
        state.arm_selection_pause(1, 4);
        for expected in (3000..=3980).rev().step_by(20) {
            let output = state.visit_selection_pause(1).unwrap();
            assert_eq!(output, (false, None));
            assert_eq!(state.selection_pause_previous_ms[0], expected);
        }
        //The next visit crosses signedIDIV(-1000)'s -3 to -2 boundary;
        //ceil(2980/1000) remains3. Equal pitch does not suppress the event.
        assert_eq!(state.visit_selection_pause(1), Some((false, Some(0x11333))));
        assert!(state.clear_selection_pause(1));
        let ac = state.selection_pause_previous_ms[0];
        assert_eq!(ac, 2980);
        state.arm_selection_pause(1, 15);
        assert_eq!(
            state.selection_pause_previous_ms[0], ac,
            "neither arm nor clear resetsAC"
        );
        assert_eq!(state.visit_selection_pause(1), Some((false, None)));
        assert_eq!(state.selection_pause_previous_ms[0], 14980);
    }

    #[test]
    fn full_signed_wrapping_subtraction_and_team_cells_remain_independent() {
        for (input, expected, expired) in [
            (1, 0, true),
            (20, 0, true),
            (21, 1, false),
            (-1, 0, true),
            (i32::MIN, i32::MAX - 19, false),
        ] {
            let mut state = turn();
            state.selection_pause_ms = [input, 2200, 0, 0, 0, 0];
            state.selection_pause_previous_ms = [2468, -1234, 0, 0, 0, 0];
            assert_eq!(state.visit_selection_pause(1).unwrap().0, expired);
            assert_eq!(state.selection_pause_ms, [expected, 2200, 0, 0, 0, 0]);
            assert_eq!(state.selection_pause_previous_ms[1], -1234);
            if expired {
                assert_eq!(state.selection_pause_previous_ms[0], 2468);
            }
        }
    }
    #[test]
    fn sixth_team_pause_and_manual_selection_have_independent_physical_cells() {
        let mut turn = TurnState::new(TurnConfig {
            turn_seconds: 60,
            retreat_seconds: 0,
            previous_team: 6,
        })
        .unwrap();
        assert!(turn.arm_selection_pause(6, 1));
        assert_eq!(turn.selection_pause_ms, [0, 0, 0, 0, 0, 1000]);
        assert_eq!(turn.visit_selection_pause(6), Some((false, None)));
        assert_eq!(turn.selection_pause_ms, [0, 0, 0, 0, 0, 980]);
        turn.active = Some((6, 1));
        turn.phase = TurnPhase::Active;
        assert!(turn.select_active_worm(3));
        assert_eq!(turn.previous_worms(), [0, 0, 0, 0, 0, 3]);
        assert!(turn.clear_selection_pause(6));
        assert_eq!(turn.selection_pause_ms, [0; MAX_TEAMS]);
        assert!(!turn.arm_selection_pause(7, 1));
        assert_eq!(turn.visit_selection_pause(7), None);
    }
}

#[cfg(test)]
mod capacity_tests;
