//! Typed provider/mode operations for the enclosing ordinary match controller.

use super::{PreparedControl, PreparedControlError};
use crate::provider_phase::{
    ProviderPhaseEntry, provider_phase_clear, provider_phase_enqueue, provider_phase_step,
};
use crate::worm_movement::WormMovementError;

fn error(name: &'static str) -> PreparedControlError {
    PreparedControlError::unsupported(name)
}

impl PreparedControl {
    /// Original41cc20 runs this before provider/principal work on each entity
    /// visit. The notice is a gameplay readiness gate, independent of drawing
    /// the interpolated health label.
    pub fn advance_match_health_notice(&mut self) {
        if let Some(health) = &mut self.health
            && health.word_17c != 0
        {
            health.word_178 = health.word_178.wrapping_add(0x395);
            if (health.word_178 as i32) > 0xffff {
                health.word_178 = 0;
                health.word_17c = 0;
            }
        }
    }

    /// Append resolved metadata without replacing the current provider/mode.
    pub fn enqueue_match_pose(
        &mut self,
        pose: ProviderPhaseEntry,
    ) -> Result<(), PreparedControlError> {
        if pose.resource_8 == 0 || pose.divisor_18 <= 0 {
            return Err(error("ordinary match provider metadata"));
        }
        let mut staged = *self;
        staged.movement.emit(3, [pose.resource_8, 0, 0])?;
        if !provider_phase_enqueue(&mut staged.movement.words.provider, pose)
            .map_err(PreparedControlError::Provider)?
        {
            return Err(error("ordinary match provider queue full"));
        }
        *self = staged;
        Ok(())
    }

    ///Current415dd0 result borrowed from the enclosing team's sole flag.
    ///The existing41fd10 service reads this word on the same accepted visit.
    pub fn set_match_idle_team_gate(&mut self, value: u32) {
        self.movement.idle_team_gate = value;
    }

    pub fn set_match_phase(&mut self, phase: u32) {
        if self.movement.words.provider.current.rate_10 == 0 {
            self.movement.words.provider.current.phase_c = phase;
        }
    }
    /// The match supplies already resolved original SPR metadata and the exact
    /// selected entry's clear/enqueue sequence. Body/provider/request ownership
    /// stays here, with no independently retained presentation pose.
    pub fn enter_match_pose(
        &mut self,
        mode: u32,
        clear: bool,
        poses: &[ProviderPhaseEntry],
    ) -> Result<(), PreparedControlError> {
        self.enter_match_pose_inner(mode, clear, poses, None)
    }

    pub(super) fn enter_match_pose_inner(
        &mut self,
        mode: u32,
        clear: bool,
        poses: &[ProviderPhaseEntry],
        tool: Option<&super::tools::ToolEntryPlan<'_>>,
    ) -> Result<(), PreparedControlError> {
        if (!matches!(mode, 0x65 | 0x67..=0x6e | 0x71 | 0x73 | 0x7e | 0x81..=0x84)
            && !(tool.is_some() && matches!(mode, 0x6f | 0x70 | 0x72 | 0x78..=0x7a)))
            || poses.len() > 2
            || poses
                .iter()
                .any(|pose| pose.resource_8 == 0 || pose.divisor_18 <= 0)
        {
            return Err(error("ordinary match mode/provider"));
        }
        let mut staged = *self;
        let mut words = *staged.words();
        let entry = &mut words.body.contact.landing.entry;
        if tool.is_none() && (entry.word_104 != 0 || entry.word_130 != 0) {
            return Err(error("ordinary match entry tail"));
        }
        staged.movement.emit(
            1,
            [
                words.provider.current.resource_8,
                words.provider.current.phase_c,
                0,
            ],
        )?;
        let category = if matches!(mode, 0x72 | 0x78 | 0x79) {
            12
        } else if matches!(mode, 0x6c..=0x6e | 0x71 | 0x7e | 0x81..=0x83) {
            10
        } else {
            9
        };
        if entry.word_78 != category {
            staged
                .movement
                .emit(4, [entry.word_134, entry.word_138, entry.word_78])?;
            entry.word_78 = category;
            staged
                .movement
                .emit(5, [entry.word_134, entry.word_138, entry.word_78])?;
        }
        let previous = entry.word_8c;
        if previous == 0x76 && mode != 0x76 {
            words.body.contact.response_word_88 = 1;
        }
        //4194f0 OLD7a exit applies to ordinary recovery/death entries too,
        //not only family ToolEntryPlan calls.
        if previous == 0x7a && mode != 0x7a {
            words.body.word_a4 = 0;
        }
        //4194f0 uses raw virtual64/6c/78; captured40a680/40a6a0
        //bind enabled84 and body90. Saved actor248 is the constructor's
        //literal e46200 (cached4182a0/query266+267), not the melee mask.
        if previous == 0x6c && mode != 0x6c {
            words.body.word_7c |= 0x200;
        }
        if mode == 0x6c {
            words.body.word_7c &= !0x200;
        }
        if previous == 0x6d && mode != 0x6d {
            words.body.word_90 = 0;
            words.body.word_84 = 1;
            words.body.word_7c = 0xe46200;
        }
        if mode == 0x6d {
            words.body.word_90 = 1;
            words.body.word_84 = 0;
            words.body.word_7c = 0x400000;
        }
        let entry = &mut words.body.contact.landing.entry;
        entry.word_a0 = if mode == 0x7a { 0xcccc } else { 65536 };
        //4194f0 restores physical stepping on EVERY old6f exit, including
        //ordinary recovery7e without a ToolEntryPlan. Preserve incoming motion;
        //later principal entry (e.g. death81/82) may set held90 again.
        if previous == 0x6f && mode != 0x6f {
            words.body.word_90 = 0;
            words.body.word_84 = 1;
        }
        entry.word_210 = 0;
        if mode == 0x65 {
            entry.word_154 = 0;
            entry.word_18c = 1;
            words.control.word_214 = 0;
            words.control.word_218 = 0;
        }
        if matches!(mode, 0x81 | 0x82) {
            words.body.contact.landing.velocity_x = 0;
            words.body.contact.landing.entry.velocity_y = 0;
            words.body.contact.landing.angular_velocity_e0 = 0;
            words.body.word_90 = 1;
        }
        if mode == 0x82 {
            words.body.word_7c = 0x40000;
        }
        if mode == 0x83 {
            words.body.word_7c = 0x400000;
        }
        if let Some(plan) = tool {
            let coefficients =
                crate::mobility_tools::mode_coefficients(previous, mode, plan.parachute_6c);
            if let Some(value) = coefficients.virtual_a4 {
                staged.tools.word_2ac = 0;
                staged.tools.coefficient_c0 = Some(value);
            }
            if let Some(value) = coefficients.virtual_ac {
                words.body.word_a4 = value;
            }
            if mode == 0x6f {
                words.body.word_90 = 1;
                words.body.word_84 = 0;
                words.body.contact.landing.velocity_x = 0;
                words.body.contact.landing.entry.velocity_y = 0;
            }
            if mode == 0x72 {
                words.body.contact.landing.angle_d4 = 0;
            }
            if let Some(value) = plan.roster_before_provider {
                staged.tools.roster_f00 = value;
            }
        }
        if clear {
            staged.movement.emit(2, [0; 3])?;
            provider_phase_clear(&mut words.provider);
        }
        for pose in poses {
            staged.movement.emit(3, [pose.resource_8, 0, 0])?;
            if !provider_phase_enqueue(&mut words.provider, *pose)
                .map_err(PreparedControlError::Provider)?
            {
                return Err(error("ordinary match provider queue full"));
            }
        }
        if let Some(value) = tool.and_then(|plan| plan.coefficient_c8_after_provider) {
            staged.tools.coefficient_c8 = Some(value);
        }
        words.body.contact.landing.entry.word_8c = mode;
        let entry = words.body.contact.landing.entry;
        staged
            .movement
            .emit(7, [entry.word_134, entry.word_138, mode])?;
        //4194f0 always sends415f00 after its real mode/provider tail,
        //including ordinary firing entries without a ToolEntryPlan. This is
        //the retained FULL415ed0 observation, not ready() or ammo_pending.
        let busy = u32::from(
            matches!(mode, 0x68..=0x71 | 0x73) || entry.word_22c != 0 || entry.word_2a0 != 0,
        );
        staged.tools.roster_f00 = busy;
        staged
            .movement
            .emit(8, [entry.word_134, entry.word_138, busy])?;
        staged.movement.words = words;
        *self = staged;
        Ok(())
    }

    ///Actual animal herd2a0, read by the shared4194f0 action/retirement tail.
    pub fn set_match_herd_total(&mut self, total: i32) {
        self.movement.words.body.contact.landing.entry.word_2a0 = total as u32;
    }

    ///41a9a0's frame tail after a nonzero41d3c0 (41acc5..41ad3a): outside
    ///68..71/73, a still-set415ed0 word is released with415f00(0) once22c and
    ///the herd2a0 are both clear. 4194f0 latched it on a65 entry made while a
    ///herd was retained; 425520/419480 clear2a0 without another mode entry.
    ///Returns whether the word changed. No mode, record or provider changes.
    pub fn release_match_roster(&mut self) -> bool {
        let entry = self.movement.words.body.contact.landing.entry;
        if matches!(entry.word_8c, 0x68..=0x71 | 0x73)
            || self.tools.roster_f00 == 0
            || entry.word_22c != 0
            || entry.word_2a0 != 0
        {
            return false;
        }
        self.tools.roster_f00 = 0;
        true
    }

    /// Update only the existing provider for a same-mode principal. This
    /// must not repeat4194f0 entry flags, category or launch initialization.
    pub fn set_match_provider(
        &mut self,
        clear: bool,
        poses: &[ProviderPhaseEntry],
    ) -> Result<(), PreparedControlError> {
        if poses.len() > 2 {
            return Err(error("match provider append count"));
        }
        let mut staged = *self;
        if clear {
            staged.movement.emit(2, [0; 3])?;
            provider_phase_clear(&mut staged.movement.words.provider);
        }
        for pose in poses {
            staged.enqueue_match_pose(*pose)?;
        }
        *self = staged;
        Ok(())
    }

    pub(super) fn advance_match_provider_with_health(
        &mut self,
        terrain: crate::worm_movement::MovementTerrain<'_>,
    ) -> Result<(), PreparedControlError> {
        if !matches!(self.words().body.contact.landing.entry.word_8c,
            0x65 | 0x67..=0x6e | 0x71 | 0x73 | 0x81..=0x83)
        {
            return Err(error("match control mode"));
        }
        let mut staged = *self;
        provider_phase_step(
            &mut staged.movement.words.provider,
            crate::worm_movement::CONTROL_PHASE_DELTA,
        )
        .map_err(PreparedControlError::Provider)?;
        let fall_context = staged.movement.context_9d1d;
        let mut words = *staged.words();
        staged
            .movement
            .transact(&mut words, terrain, |words, services| {
                let mode = words.body.contact.landing.entry.word_8c;
                let velocity_y = words.body.contact.landing.entry.velocity_y;
                if let Some(health) = &mut staged.health {
                    super::fall::fall_prefix(words, health, services)?;
                }
                //41d3c0 includes6c in the common fast-fall switch, before
                //the firing principal. Reread the actual post-entry mode.
                if mode == 0x6c {
                    words.body.contact.landing.entry.word_154 = u32::from(fall_context);
                    if velocity_y >= 0x80000 {
                        if staged.health.is_none() || words.control.word_13c != 0 {
                            return Err(PreparedControlError::Movement(
                                WormMovementError::FastFallContinuation,
                            ));
                        }
                        crate::worm_movement::WormMovementServices::enter(services, words, 0x7d)?;
                    }
                }
                Ok::<_, PreparedControlError>(())
            })?;
        let common = &mut staged.common;
        if common.word_1a8 > 0 {
            common.word_1a8 -= 1;
        }
        if common.word_1ac > 0 {
            common.word_1ac -= 1;
        }
        if common.word_1c4 == 0 && common.word_1a8 < 0 {
            common.word_1a8 = 0;
        }
        if common.word_1c8 == 0 && common.word_1ac < 0 {
            common.word_1ac = 0;
        }
        common.word_1c4 = 0;
        common.word_1c8 = 0;
        common.word_1d0 = 0;
        staged.movement.words.control.word_1cc = 0;
        *self = staged;
        Ok(())
    }

    /// Preserve the existing source-bound voice request DTO for a match call.
    pub fn emit_match_voice(&mut self, cue: u32) -> Result<(), PreparedControlError> {
        self.emit_match_cue(cue, true)
    }

    /// Internal receipt for a source-bound45c000 call with frequency/gain10000
    /// and final word0. Priority is retained in full; this is independent of
    /// the replay/input CycleWorm tag20 and does not dispatch a game input.
    pub fn emit_match_queued_cue(
        &mut self,
        cue: u32,
        priority: u32,
        banked: bool,
    ) -> Result<(), PreparedControlError> {
        self.movement
            .emit(20, [cue, priority, u32::from(banked)])
            .map_err(PreparedControlError::from)
    }

    /// Original41d050: release this actor's retained314 sound, then start
    /// `45bf60(cue,3,10000,10000,0)` and retain its handle in314. Tag25
    /// carries `[team,cue,0]`; the committed audio owner owns the handle.
    pub fn emit_match_tool_cue(&mut self, cue: u32) -> Result<(), PreparedControlError> {
        self.movement
            .emit(
                25,
                [self.words().body.contact.landing.entry.word_134, cue, 0],
            )
            .map_err(PreparedControlError::from)
    }

    /// Original41d090: stop and clear this actor's retained314 sound, if any.
    pub fn emit_match_tool_stop(&mut self) -> Result<(), PreparedControlError> {
        self.movement
            .emit(26, [self.words().body.contact.landing.entry.word_134, 0, 0])
            .map_err(PreparedControlError::from)
    }

    /// An already resolved global effect, distinct from a bank speech ordinal.
    pub fn emit_match_effect(&mut self, cue: u32) -> Result<(), PreparedControlError> {
        self.emit_match_cue(cue, false)
    }

    /// Presentation-only original45c000 effect kind, separate from bank9.
    /// Kind5 is used by Dragon Ball; its water17 request has scale2/1.
    pub fn emit_match_effect_kind(
        &mut self,
        cue: u32,
        kind: u32,
    ) -> Result<(), PreparedControlError> {
        if !matches!(kind, 1 | 3 | 5) {
            return Err(error("match effect sound kind"));
        }
        self.movement
            .emit(
                12,
                [self.words().body.contact.landing.entry.word_134, cue, kind],
            )
            .map_err(PreparedControlError::from)
    }

    fn emit_match_cue(&mut self, cue: u32, banked: bool) -> Result<(), PreparedControlError> {
        self.movement
            .emit(
                9,
                [
                    self.words().body.contact.landing.entry.word_134,
                    cue,
                    u32::from(banked),
                ],
            )
            .map_err(PreparedControlError::from)
    }
}
