use super::{
    CpuAction, CpuActorObservation, CpuExecution, CpuNavigation, CpuNavigationWorld, CpuPathError,
    CpuPathFollower, CpuPathState, CpuPhase, CpuPlan, CpuPlanFamily, CpuProfile, CpuVisit,
    CpuWeaponPool, NavigationCandidate,
};
use crate::ground_step::GroundPosition;
use crate::random::GameRandom;
use crate::world_objects::CrateCandidateError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuTaskActor {
    pub worm: u8,
    pub position: [i32; 2],
    pub facing: i32,
    pub observation: CpuActorObservation,
}

///Only actual query7d4/7d2 and retained original controller inputs are admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuTaskContext {
    pub actor: CpuTaskActor,
    pub blocked: bool,
    pub planning: bool,
    pub pending_debit: bool,
    pub special_actions: bool,
    pub water_rise: u8,
    pub artillery: bool,
}

///The normal match implements these services over its staged authoritative
///world. Navigation/prediction owns only bounded scratch. In particular a
///prediction service cannot move a live actor or apply its estimated damage.
pub trait CpuTaskWorld: CpuNavigationWorld {
    fn context(&self) -> Option<CpuTaskContext>;
    fn inventory(&self) -> [i32; 49];
    fn weapon_weights(&self) -> [i32; 49];
    fn fuse_selectable(&self, physical: u32) -> bool;
    fn can_occupy(&self, position: [i32; 2]) -> Result<bool, Self::Error>;
    fn unsafe_registry(&self) -> bool;
    fn nearest(&self, position: [i32; 2], class_mask: u32) -> Option<i32>;
    fn nearby_worm_above(&self, position: [i32; 2]) -> bool;
    fn choose_movement(
        &self,
        candidates: &[NavigationCandidate],
        target: [i32; 2],
        flags: u8,
    ) -> Option<usize>;
    fn safety_pair(&self, pixels: [i32; 2]) -> [i32; 2];
    fn shared_random_draw(&mut self) -> u32;
    fn teleport(&self, local_random: &mut GameRandom) -> Result<Option<[i32; 2]>, Self::Error>;
    ///The same original evaluator dispatch; callers pass the actual physical
    ///stock and descriptor. A placed result includes its checked escape path.
    fn evaluate(
        &self,
        physical: u8,
        profile: CpuProfile,
        seed: u32,
        local_random: &mut GameRandom,
        navigation: &mut CpuNavigation,
    ) -> Result<Option<CpuPlan>, Self::Error>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CpuTaskError<E> {
    World(E),
    Pool(CrateCandidateError),
    Path(CpuPathError<E>),
    MissingCandidate,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CpuTaskOutput {
    pub action: Option<CpuAction>,
    pub alignment: Option<[i32; 2]>,
    pub thinking: bool,
    pub retired: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CpuTask {
    pub execution: CpuExecution,
    pub navigation: CpuNavigation,
    pub follower: Option<CpuPathFollower>,
    pub best: Option<CpuPlan>,
    pub first_worm: Option<u8>,
    pub last_planned: Option<u8>,
    pub recoveries: u32,
    pub nearby_jumps: u8,
    pub retired: bool,
    ///454eb3..454ef3 captures nonzero health count once at construction.
    pub living_worms: u8,
}

impl CpuTask {
    pub fn canonical_words(&self, emit: &mut impl FnMut(u32)) {
        let CpuExecution {
            profile,
            local_random,
            phase,
            continuation,
            delay,
            phase_latch,
            charge_counter,
            aim,
            physical,
            fuse_seconds,
            flight_ticks,
            face_direction,
            target,
            target_word,
            return_after_direct_fire,
        } = self.execution;
        for word in [
            u32::from(profile.skill()),
            u32::from(profile.secondary()),
            local_random,
            u32::from(phase.raw()),
            u32::from(continuation.raw()),
            u32::from(delay),
            u32::from(phase_latch),
            charge_counter as u32,
            aim.angle as u32,
            aim.power as u32,
            physical,
            fuse_seconds as u32,
            flight_ticks as u32,
            face_direction as u32,
            target[0] as u32,
            target[1] as u32,
            target_word,
            u32::from(return_after_direct_fire),
            self.recoveries,
            u32::from(self.nearby_jumps),
            u32::from(self.retired),
            u32::from(self.living_worms),
            self.first_worm.map_or(0, u32::from),
            self.last_planned.map_or(0, u32::from),
        ] {
            emit(word);
        }
        emit(u32::from(self.best.is_some()));
        if let Some(plan) = self.best {
            for word in [
                u32::from(plan.owner),
                u32::from(plan.physical),
                plan.saved_seed,
                plan.family as u32,
                plan.damage.enemy as u32,
                plan.damage.friendly as u32,
            ] {
                emit(word);
            }
            for word in plan.details {
                emit(word as u32);
            }
        }
        emit(u32::from(self.follower.is_some()));
        if let Some(follower) = self.follower {
            let CpuPathFollower {
                next_offset,
                action,
                previous,
                target,
                started,
                stalled,
                recoveries,
            } = follower;
            for word in [
                next_offset as u32,
                action as u32,
                previous[0] as u32,
                previous[1] as u32,
                target[0] as u32,
                target[1] as u32,
                u32::from(started),
                stalled,
                recoveries,
            ] {
                emit(word);
            }
        }
        self.navigation.canonical_words(emit);
    }

    pub fn new(profile: CpuProfile, shared_1138: u32, living_worms: u8) -> Self {
        Self {
            execution: CpuExecution::new(profile, shared_1138),
            navigation: CpuNavigation::default(),
            follower: None,
            best: None,
            first_worm: None,
            last_planned: None,
            recoveries: 0,
            nearby_jumps: 0,
            retired: false,
            living_worms,
        }
    }

    ///One actual3ea work visit. The caller stages this task AND the borrowed
    ///match together, committing neither if command admission or work fails.
    pub fn visit<W: CpuTaskWorld>(
        &mut self,
        world: &mut W,
    ) -> Result<CpuTaskOutput, CpuTaskError<W::Error>> {
        if self.retired {
            return Ok(CpuTaskOutput {
                retired: true,
                ..CpuTaskOutput::default()
            });
        }
        let Some(context) = world.context() else {
            self.retired = true;
            return Ok(CpuTaskOutput {
                retired: true,
                ..CpuTaskOutput::default()
            });
        };
        self.execution.return_after_direct_fire = context.planning;
        let fuse = world.fuse_selectable(self.execution.physical);
        let visit = self
            .execution
            .visit(context.blocked, context.actor.observation, fuse);
        match visit {
            CpuVisit::Idle => Ok(CpuTaskOutput::default()),
            CpuVisit::Action(action) => Ok(CpuTaskOutput {
                action: Some(action),
                ..CpuTaskOutput::default()
            }),
            CpuVisit::World(phase) => self.world_visit(world, context, phase),
        }
    }

    fn world_visit<W: CpuTaskWorld>(
        &mut self,
        world: &mut W,
        context: CpuTaskContext,
        phase: CpuPhase,
    ) -> Result<CpuTaskOutput, CpuTaskError<W::Error>> {
        let mut out = CpuTaskOutput::default();
        match phase {
            CpuPhase::Initialize => {
                self.best = None;
                self.first_worm = None;
                self.last_planned = None;
                self.execution.transition(if self.recoveries > 5 {
                    CpuPhase::EndTurn
                } else {
                    CpuPhase::Plan
                });
            }
            CpuPhase::Retire => {
                self.retired = true;
                out.retired = true;
            }
            CpuPhase::Move => {
                let follower = self
                    .follower
                    .as_mut()
                    .ok_or(CpuTaskError::MissingCandidate)?;
                let visit = follower
                    .visit(
                        context.actor.observation.mode,
                        context.actor.position,
                        self.navigation.paths(),
                        |position| world.can_occupy(position),
                    )
                    .map_err(CpuTaskError::Path)?;
                self.recoveries = follower.recoveries;
                out.alignment = visit.alignment;
                out.action = visit.action.map(|code| CpuAction {
                    code,
                    ..CpuAction::default()
                });
                match visit.state {
                    CpuPathState::ContinuePhase => {
                        self.execution.transition(self.execution.continuation)
                    }
                    CpuPathState::Restart => self.execution.transition(CpuPhase::Initialize),
                    CpuPathState::Following => {}
                }
            }
            CpuPhase::Plan => self.plan(world, context, &mut out)?,
            CpuPhase::ExecutePlan => self.execute_plan(world, context, &mut out)?,
            CpuPhase::Escape | CpuPhase::Family6e | CpuPhase::Family74 | CpuPhase::Family7a => {
                if !(0x65..=0x67).contains(&context.actor.observation.mode) {
                    return Ok(out);
                }
                let target = self.best.map_or([0; 2], |plan| match phase {
                    CpuPhase::Escape => [plan.details[8], plan.details[9]],
                    CpuPhase::Family6e => [plan.details[7], plan.details[8]],
                    CpuPhase::Family74 => [plan.details[6], plan.details[7]],
                    _ => [plan.details[5], plan.details[6]],
                });
                let flags = if phase == CpuPhase::Family7a { 0 } else { 3 };
                if self.refresh(world, context, true)?
                    && let Some(index) =
                        world.choose_movement(self.navigation.escape_candidates(), target, flags)
                {
                    self.follow(true, index, CpuPhase::Initialize)?;
                } else {
                    self.execution.transition(CpuPhase::Initialize);
                }
            }
            CpuPhase::Family71 if (0x65..=0x67).contains(&context.actor.observation.mode) => {
                let index = self
                    .best
                    .and_then(|plan| usize::try_from(plan.details[6]).ok())
                    .ok_or(CpuTaskError::MissingCandidate)?;
                self.follow(true, index, CpuPhase::Initialize)?;
            }
            //All remaining phases are consumed by CpuExecution::visit.
            _ => {}
        }
        Ok(out)
    }

    fn refresh<W: CpuTaskWorld>(
        &mut self,
        world: &W,
        context: CpuTaskContext,
        append: bool,
    ) -> Result<bool, CpuTaskError<W::Error>> {
        let actor = context.actor;
        let position = GroundPosition::new(actor.position[0], actor.position[1]);
        let search = if append {
            CpuNavigation::search_append::<W>
        } else {
            CpuNavigation::search::<W>
        };
        search(
            &mut self.navigation,
            world,
            actor.observation.mode,
            position,
            actor.facing,
            context.artillery,
        )
        .map_err(CpuTaskError::World)
    }

    fn follow<E>(
        &mut self,
        escape: bool,
        index: usize,
        continuation: CpuPhase,
    ) -> Result<(), CpuTaskError<E>> {
        let candidates = if escape {
            self.navigation.escape_candidates()
        } else {
            self.navigation.candidates()
        };
        let candidate = *candidates
            .get(index)
            .ok_or(CpuTaskError::MissingCandidate)?;
        self.follower = Some(CpuPathFollower::new(candidate, self.recoveries));
        self.execution.continuation = continuation;
        self.execution.transition(CpuPhase::Move);
        Ok(())
    }

    fn cycle(&mut self, continuation: CpuPhase) {
        self.execution.continuation = continuation;
        self.execution.transition(CpuPhase::CycleOwner);
    }

    fn teleport<W: CpuTaskWorld>(
        &mut self,
        world: &W,
    ) -> Result<Option<[i32; 2]>, CpuTaskError<W::Error>> {
        let mut random = GameRandom::new(self.execution.local_random);
        let target = world.teleport(&mut random).map_err(CpuTaskError::World)?;
        self.execution.local_random = random.state();
        Ok(target)
    }

    fn start_teleport(&mut self, target: [i32; 2]) {
        self.execution.physical = 32;
        self.execution.target = target;
        self.execution.target_word = 0;
        self.execution.transition(CpuPhase::Family75);
    }

    fn plan<W: CpuTaskWorld>(
        &mut self,
        world: &mut W,
        context: CpuTaskContext,
        out: &mut CpuTaskOutput,
    ) -> Result<(), CpuTaskError<W::Error>> {
        if world.unsafe_registry()
            && self.refresh(world, context, false)?
            && let Some(index) = world.choose_movement(self.navigation.candidates(), [0; 2], 0)
        {
            return self.follow(false, index, CpuPhase::Initialize);
        }
        if !context.pending_debit
            && context.planning
            && context.special_actions
            && (context.actor.position[1] >> 16)
                >= world.lower_limit() - 5 * i32::from(context.water_rise)
            && let Some(target) = self.teleport(world)?
            && target[1] < context.actor.position[1]
        {
            self.start_teleport(target);
            return Ok(());
        }
        if !self.execution.phase_latch {
            self.execution.phase_latch = true;
            // No shot to weigh (after firing, say): only a nearby crate is
            // looked for, so no pause for thought.
            self.execution.delay = if context.planning {
                super::execution::CPU_THINKING_DELAY
            } else {
                0
            };
            out.thinking = true;
            return Ok(());
        }
        let worm = context.actor.worm;
        let revisit = self.first_worm == Some(worm);
        if self.first_worm.is_none() {
            self.first_worm = Some(worm);
        }
        if !revisit && !(self.execution.profile.skill() < 50 && self.best.is_some()) {
            self.last_planned = Some(worm);
            let refreshed = self.refresh(world, context, false)?;
            if refreshed {
                let mut nearest = None;
                for (index, candidate) in self.navigation.candidates().iter().enumerate() {
                    let Some(distance) =
                        world.nearest(candidate.position.map(|v| i32::from(v) << 16), 0x4000)
                    else {
                        break;
                    };
                    if distance <= 0x1c0000
                        && nearest.is_none_or(|(_, previous)| distance < previous)
                    {
                        nearest = Some((index, distance));
                    }
                }
                if let Some((index, _)) = nearest {
                    return self.follow(false, index, CpuPhase::Initialize);
                }
            }
            // After its shot the team has nothing left to choose a worm for,
            // so it stays with the worm that fired. The original went on to
            // step through every other worm before retreating this one,
            // which looked like dithering.
            //Not original: a worm partway through its weapon (the Shotgun's
            //second shot) plans only for itself. The original4554f9 still
            //steps on through the team, and407500's416 then spends the
            //unused shot (41baef), so a CPU team never took its second shot.
            if context.planning {
                if refreshed {
                    self.choose_weapon(world, context)?;
                }
                if !context.pending_debit {
                    self.cycle(CpuPhase::Plan);
                    return Ok(());
                }
            }
        }
        if (revisit || !context.planning) && self.best.is_none() {
            if self.living_worms != 1 {
                //4555b4 advances1138 even though the following XOR makes the
                //nearby-jump branch false. Never erase this consumed draw.
                world.shared_random_draw();
            } else if world.nearby_worm_above(context.actor.position) && self.nearby_jumps < 5 {
                self.nearby_jumps += 1;
                self.execution.continuation = CpuPhase::Initialize;
                self.execution.transition(CpuPhase::WaitStanding);
                out.action = Some(CpuAction {
                    code: 0x65,
                    ..CpuAction::default()
                });
                return Ok(());
            }
        }
        if let Some(best) = self.best {
            if best.damage.enemy == 0 && !context.pending_debit && context.planning {
                self.draw_local();
            }
            self.execution.transition(CpuPhase::ExecutePlan);
            return Ok(());
        }
        if !context.pending_debit
            && context.planning
            && let Some(target) = self.teleport(world)?
            && self.draw_local() & 0x10000 != 0
        {
            self.start_teleport(target);
            return Ok(());
        }
        if self.refresh(world, context, false)?
            && let Some(index) = world.choose_movement(self.navigation.candidates(), [0; 2], 0)
        {
            self.follow(false, index, CpuPhase::EndTurn)?;
        } else {
            self.execution.transition(CpuPhase::EndTurn);
        }
        Ok(())
    }

    fn execute_plan<W: CpuTaskWorld>(
        &mut self,
        world: &mut W,
        context: CpuTaskContext,
        out: &mut CpuTaskOutput,
    ) -> Result<(), CpuTaskError<W::Error>> {
        let Some(best) = self.best else {
            self.execution.transition(CpuPhase::Initialize);
            return Ok(());
        };
        if best.owner != context.actor.worm {
            self.cycle(CpuPhase::ExecutePlan);
            return Ok(());
        }
        if self.last_planned != Some(context.actor.worm) {
            if !self.execution.phase_latch {
                self.execution.phase_latch = true;
                self.execution.delay = super::execution::CPU_THINKING_DELAY;
                out.thinking = true;
                return Ok(());
            }
            self.last_planned = Some(context.actor.worm);
            if !self.refresh(world, context, false)? {
                self.cycle(CpuPhase::EndTurn);
                return Ok(());
            }
            self.execution.local_random = best.saved_seed;
            self.best = None;
            self.choose_weapon(world, context)?;
        }
        let Some(best) = self.best else {
            self.execution.transition(CpuPhase::Initialize);
            return Ok(());
        };
        let index = best.candidate().ok_or(CpuTaskError::MissingCandidate)?;
        let continuation = best.prepare_execution(&mut self.execution);
        self.follow(false, index, continuation)
    }

    fn best_is_clean(&self) -> bool {
        self.best
            .is_some_and(|plan| plan.damage.friendly == 0 && plan.damage.enemy != 0)
    }

    fn draw_local(&mut self) -> u32 {
        let mut random = GameRandom::new(self.execution.local_random);
        let value = random.next_u32();
        self.execution.local_random = random.state();
        value
    }

    fn choose_weapon<W: CpuTaskWorld>(
        &mut self,
        world: &mut W,
        context: CpuTaskContext,
    ) -> Result<(), CpuTaskError<W::Error>> {
        let seed = self.execution.local_random;
        if !context.planning {
            return Ok(());
        }
        if context.pending_debit {
            let physical = context.actor.observation.selected_physical;
            if let Ok(physical) = u8::try_from(physical) {
                self.evaluate(world, physical, seed)?;
            }
            return Ok(());
        }
        let first = self.draw_local() & 0x10000 != 0;
        for group in if first {
            [&[1][..], &[5][..], &[17, 18][..], &[9][..]]
        } else {
            [&[5][..], &[1][..], &[17, 18][..], &[9][..]]
        } {
            self.group(world, group, seed)?;
        }
        let clean = self.best_is_clean();
        let safety = world.safety_pair(context.actor.position.map(|v| v >> 16));
        if !clean || safety[0].wrapping_add(safety[1]) > 0x10000 {
            self.group(world, &[13], seed)?;
        } else {
            world.shared_random_draw();
        }
        if !self.best_is_clean() {
            self.draw_local();
        }
        if context.special_actions {
            self.group(world, &[21], seed)?;
        }
        if self.best.is_some_and(|plan| plan.damage.enemy == 0) {
            //456041 consumes1138 before XOR EAX,EAX keeps the plan intact.
            world.shared_random_draw();
        }
        if !self.best_is_clean() {
            self.group(
                world,
                &[
                    11, 9, 10, 12, 13, 1, 5, 37, 6, 7, 34, 38, 17, 18, 44, 36, 21, 40, 39, 24, 23,
                ],
                seed,
            )?;
        }
        Ok(())
    }

    fn evaluate<W: CpuTaskWorld>(
        &mut self,
        world: &W,
        physical: u8,
        seed: u32,
    ) -> Result<bool, CpuTaskError<W::Error>> {
        if CpuPlanFamily::for_physical(physical).is_none() {
            return Ok(false);
        }
        let mut random = GameRandom::new(self.execution.local_random);
        let plan = world
            .evaluate(
                physical,
                self.execution.profile,
                seed,
                &mut random,
                &mut self.navigation,
            )
            .map_err(CpuTaskError::World)?;
        self.execution.local_random = random.state();
        let Some(mut plan) = plan else {
            return Ok(false);
        };
        let Some(damage) = plan.damage.admit(self.execution.profile, self.living_worms) else {
            return Ok(false);
        };
        plan.damage = damage;
        if self
            .best
            .is_none_or(|current| plan.preferred_to(current, self.execution.profile))
        {
            self.best = Some(plan);
        }
        Ok(true)
    }

    fn group<W: CpuTaskWorld>(
        &mut self,
        world: &W,
        group: &[u8],
        seed: u32,
    ) -> Result<(), CpuTaskError<W::Error>> {
        let mut pool = CpuWeaponPool::new(group, &world.inventory(), &world.weapon_weights())
            .map_err(CpuTaskError::Pool)?;
        for _ in 0..super::CPU_GROUP_ATTEMPTS {
            let mut random = GameRandom::new(self.execution.local_random);
            let physical = pool.take(&mut random).map_err(CpuTaskError::Pool)?;
            self.execution.local_random = random.state();
            let Some(physical) = physical else {
                break;
            };
            //The first admitted evaluation ends this group, even when its
            //comparison retains a better plan from a preceding group.
            if self.evaluate(world, physical, seed)? {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    use crate::ai::{CpuDamageScore, CpuPlanFamily};
    use crate::ground_step::GroundStep;
    use core::cell::Cell;

    /// A supported Artillery landscape still has one grounded escape origin.
    /// Query counters distinguish a mode guard from a failed ground query and
    /// preserve the original refresh-before-selection boundary.
    type Selection = ([i32; 2], u8, usize);

    struct EscapeWorld {
        context: CpuTaskContext,
        supported: bool,
        chosen: Option<usize>,
        queries: Cell<usize>,
        selection: Cell<Option<Selection>>,
    }

    impl CpuNavigationWorld for EscapeWorld {
        type Error = ();
        fn ground(&self, _: GroundPosition, _: i32, _: i32) -> Result<GroundStep, ()> {
            panic!("Artillery must not speculate walking");
        }
        fn blocked(&self, _: GroundPosition) -> Result<bool, ()> {
            self.queries.set(self.queries.get() + 1);
            Ok(self.supported)
        }
        fn hazard_near(&self, _: GroundPosition, _: i32) -> bool {
            false
        }
        fn coefficients(&self, _: i32) -> Result<[i32; 2], ()> {
            panic!("Artillery must not speculate jumping");
        }
        fn gravity(&self) -> i32 {
            0x3d70
        }
        fn lower_limit(&self) -> i32 {
            100
        }
        fn fall_search_limit(&self) -> i32 {
            8
        }
    }

    impl CpuTaskWorld for EscapeWorld {
        fn context(&self) -> Option<CpuTaskContext> {
            Some(self.context)
        }
        fn inventory(&self) -> [i32; 49] {
            panic!("escape does not replan stock")
        }
        fn weapon_weights(&self) -> [i32; 49] {
            panic!("escape does not replan weapons")
        }
        fn fuse_selectable(&self, _: u32) -> bool {
            false
        }
        fn can_occupy(&self, _: [i32; 2]) -> Result<bool, ()> {
            Ok(true)
        }
        fn unsafe_registry(&self) -> bool {
            panic!("escape does not enter main planning")
        }
        fn nearest(&self, _: [i32; 2], _: u32) -> Option<i32> {
            unreachable!()
        }
        fn nearby_worm_above(&self, _: [i32; 2]) -> bool {
            unreachable!()
        }
        fn choose_movement(
            &self,
            candidates: &[NavigationCandidate],
            target: [i32; 2],
            flags: u8,
        ) -> Option<usize> {
            self.selection.set(Some((target, flags, candidates.len())));
            self.chosen
        }
        fn safety_pair(&self, _: [i32; 2]) -> [i32; 2] {
            unreachable!()
        }
        fn shared_random_draw(&mut self) -> u32 {
            panic!("escape must not draw shared RNG")
        }
        fn teleport(&self, _: &mut GameRandom) -> Result<Option<[i32; 2]>, ()> {
            unreachable!()
        }
        fn evaluate(
            &self,
            _: u8,
            _: CpuProfile,
            _: u32,
            _: &mut GameRandom,
            _: &mut CpuNavigation,
        ) -> Result<Option<CpuPlan>, ()> {
            unreachable!()
        }
    }

    fn world(mode: u32) -> EscapeWorld {
        EscapeWorld {
            context: CpuTaskContext {
                actor: CpuTaskActor {
                    worm: 2,
                    position: [20 << 16, 30 << 16],
                    facing: -1,
                    observation: CpuActorObservation {
                        mode,
                        angle: 0,
                        power: 0,
                        selected_physical: 1,
                    },
                },
                blocked: false,
                planning: false,
                pending_debit: false,
                special_actions: false,
                water_rise: 0,
                artillery: true,
            },
            supported: true,
            chosen: Some(0),
            queries: Cell::new(0),
            selection: Cell::new(None),
        }
    }

    fn task(phase: CpuPhase) -> CpuTask {
        let mut task = CpuTask::new(CpuProfile::new(100, 25), 0x12345678, 2);
        task.execution.phase = phase;
        task.execution.delay = 0;
        task.best = Some(CpuPlan {
            owner: 2,
            physical: 1,
            saved_seed: 0x87654321,
            family: CpuPlanFamily::Ballistic,
            damage: CpuDamageScore {
                enemy: 20,
                friendly: 0,
            },
            details: core::array::from_fn(|i| 1000 + i as i32),
        });
        task
    }

    #[test]
    fn post_action_escape_keeps_refresh_selection_flags_and_following_on_the_same_path_buffer() {
        // The common4058d0 target/flags cells are populated by each actual
        // weapon continuation. They must not all become a generic origin.
        for (phase, target, flags) in [
            (CpuPhase::Escape, [1008, 1009], 3),
            (CpuPhase::Family6e, [1007, 1008], 3),
            (CpuPhase::Family74, [1006, 1007], 3),
            (CpuPhase::Family7a, [1005, 1006], 0),
        ] {
            let mut task = task(phase);
            let mut world = world(0x65);
            assert!(
                task.navigation
                    .search(
                        &world,
                        0x65,
                        GroundPosition::new(20 << 16, 30 << 16),
                        -1,
                        true
                    )
                    .unwrap()
            );
            let planning = task.navigation.candidates()[0];
            let old_bytes = task.navigation.paths().len();
            let seed = task.execution.local_random;
            assert_eq!(task.visit(&mut world).unwrap(), CpuTaskOutput::default());
            assert_eq!(world.selection.get(), Some((target, flags, 1)));
            assert_eq!(world.queries.get(), 2);
            assert_eq!(task.navigation.candidates(), &[planning]);
            assert_eq!(
                task.navigation.escape_candidates()[0].path_offset,
                old_bytes
            );
            assert_eq!(task.execution.phase, CpuPhase::Move);
            assert_eq!(task.execution.continuation, CpuPhase::Initialize);
            assert_eq!(task.execution.delay, 10);
            assert_eq!(task.execution.local_random, seed);
            assert_eq!(task.follower.unwrap().target, [20, 30]);
        }
    }

    #[test]
    fn post_action_escape_ignores_airborne_modes_and_restarts_only_after_admitted_search_failure() {
        for mode in [0, 0x64, 0x68, 0x165, u32::MAX] {
            let mut task = task(CpuPhase::Family7a);
            let before = task.clone();
            let mut world = world(mode);
            task.visit(&mut world).unwrap();
            assert_eq!(task, before);
            assert_eq!(world.queries.get(), 0);
            assert_eq!(world.selection.get(), None);
        }
        // Mode66 passes4058d0's range guard but456140 rejects its current
        // physical mode before any ground query; mode65/67 query support.
        for mode in [0x65, 0x66, 0x67] {
            for supported in [false, true] {
                let mut task = task(CpuPhase::Family7a);
                let mut world = world(mode);
                world.supported = supported;
                world.chosen = None;
                task.visit(&mut world).unwrap();
                assert_eq!(task.execution.phase, CpuPhase::Initialize);
                assert_eq!(task.execution.delay, 10);
                assert_eq!(task.follower, None);
                assert_eq!(world.queries.get(), usize::from(mode != 0x66));
                assert_eq!(world.selection.get().is_some(), supported && mode != 0x66);
            }
        }
    }

    #[test]
    fn team_dispatcher_constructor_copies_seed_and_living_count_then_blocked_visits_keep_its_delay()
    {
        let mut task = CpuTask::new(CpuProfile::new(200, -1), 0xdeadbeef, 6);
        assert_eq!(task.execution.profile.skill(), 100);
        assert_eq!(task.execution.profile.secondary(), 0);
        assert_eq!(task.execution.local_random, 0xdeadbeef);
        assert_eq!(task.living_worms, 6);
        assert_eq!(task.execution.phase, CpuPhase::Initialize);
        assert_eq!(task.execution.delay, 10);
        assert!(task.best.is_none() && task.follower.is_none());
        assert!(task.navigation.candidates().is_empty());
        let mut world = world(0x65);
        world.context.blocked = true;
        let before = task.clone();
        for _ in 0..20 {
            task.visit(&mut world).unwrap();
        }
        assert_eq!(task, before);
        world.context.blocked = false;
        for expected in (0..10).rev() {
            task.visit(&mut world).unwrap();
            assert_eq!(task.execution.delay, expected);
            assert_eq!(task.execution.phase, CpuPhase::Initialize);
        }
        task.visit(&mut world).unwrap();
        assert_eq!(task.execution.phase, CpuPhase::Plan);
        assert_eq!(task.execution.local_random, 0xdeadbeef);
    }
}
