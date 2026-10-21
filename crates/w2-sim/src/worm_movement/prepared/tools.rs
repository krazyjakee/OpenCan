//! Neutral actor/body/roster words lent to installed normal tool adapters.
use super::{MovementSessionError, match_services::MovementMatchServices};
use crate::provider_phase::ProviderPhaseEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolCoefficient {
    A0,
    C0,
    C8,
    A4,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchToolWords {
    ///417ea0 explicitly initializes140 and2ac to zero.
    pub word_140: u32,
    pub word_2ac: u32,
    ///An absent value is not a fabricated native coefficient/default. Entry
    ///writes bind these two actual destinations before their tool consumers.
    pub coefficient_c0: Option<i32>,
    pub coefficient_c8: Option<i32>,
    pub clearance_198: Option<i32>,
    ///Current common roster service outputs in this prepared profile.
    pub roster_f00: u32,
    pub roster_f80: u32,
    pub roster_60c0: u32,
}
impl MatchToolWords {
    pub const WORDS: usize = 11;
    pub const fn new() -> Self {
        Self {
            word_140: 0,
            word_2ac: 0,
            coefficient_c0: None,
            coefficient_c8: None,
            clearance_198: None,
            roster_f00: 0,
            roster_f80: 0,
            roster_60c0: 0,
        }
    }
    pub fn canonical_words(self) -> [u32; Self::WORDS] {
        [
            self.word_140,
            self.word_2ac,
            u32::from(self.coefficient_c0.is_some()),
            self.coefficient_c0.unwrap_or(0) as u32,
            u32::from(self.coefficient_c8.is_some()),
            self.coefficient_c8.unwrap_or(0) as u32,
            u32::from(self.clearance_198.is_some()),
            self.clearance_198.unwrap_or(0) as u32,
            self.roster_f00,
            self.roster_f80,
            self.roster_60c0,
        ]
    }
}

///Resolved entry body between the common4194f0 preamble and notifications.
///The caller releases the SAME constraint through its sole kernel before
///entering a mode outside78/79. This plan owns no actor or constraint state.
pub struct ToolEntryPlan<'a> {
    pub mode: u32,
    pub clear: bool,
    pub poses: &'a [ProviderPhaseEntry],
    pub roster_before_provider: Option<u32>,
    pub coefficient_c8_after_provider: Option<i32>,
    pub parachute_6c: i32,
}

impl<const N: usize> MovementMatchServices<'_, N> {
    pub fn enter_match_tool_pose(
        &mut self,
        slot: usize,
        plan: &ToolEntryPlan<'_>,
    ) -> Result<(), MovementSessionError> {
        self.on_actor(slot, |actor| {
            actor.enter_match_pose_inner(plan.mode, plan.clear, plan.poses, Some(plan))
        })
    }
    ///412/417 selected-owner lifecycle; this is the original raw13c word,
    ///not a descriptor, held button or fabricated physics admission.
    pub fn set_match_controlled(
        &mut self,
        slot: usize,
        controlled: bool,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.words.control.word_13c = u32::from(controlled);
        Ok(())
    }
    pub fn set_match_tool_word_140(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.tools.word_140 = value;
        Ok(())
    }

    pub fn set_tool_coefficient(
        &mut self,
        slot: usize,
        field: ToolCoefficient,
        value: i32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        match field {
            ToolCoefficient::A0 => {
                actor.movement.words.body.contact.landing.entry.word_a0 = value as u32
            }
            ToolCoefficient::A4 => actor.movement.words.body.word_a4 = value,
            ToolCoefficient::C0 => actor.tools.coefficient_c0 = Some(value),
            ToolCoefficient::C8 => actor.tools.coefficient_c8 = Some(value),
        }
        Ok(())
    }
    pub fn set_match_mask(&mut self, slot: usize, value: u32) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.words.body.word_7c = value;
        Ok(())
    }
    pub fn set_match_enabled(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.movement.words.body.word_84 = value;
        Ok(())
    }
    pub fn set_tool_clearance(
        &mut self,
        slot: usize,
        value: i32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.tools.clearance_198 = Some(value);
        Ok(())
    }
    pub fn set_tool_word_2ac(
        &mut self,
        slot: usize,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        self.actor_mut(slot)?.tools.word_2ac = value;
        Ok(())
    }
    pub fn set_roster_tool_word(
        &mut self,
        slot: usize,
        offset: u16,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        match offset {
            0xf00 => actor.tools.roster_f00 = value,
            0xf80 => actor.tools.roster_f80 = value,
            0x60c0 => actor.tools.roster_60c0 = value,
            _ => return Err(MovementSessionError::Bounds("tool roster service")),
        }
        Ok(())
    }
    pub fn set_match_directional_inputs(
        &mut self,
        slot: usize,
        inputs: [u32; 4],
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        actor.common.word_1c4 = inputs[0];
        actor.common.word_1c8 = inputs[1];
        actor.movement.words.control.word_1cc = inputs[2];
        actor.common.word_1d0 = inputs[3];
        Ok(())
    }
    pub fn set_match_rope_word(
        &mut self,
        slot: usize,
        field: crate::ninja_rope::RopeField,
        value: i32,
    ) -> Result<(), MovementSessionError> {
        let body = &mut self.landing_mut(slot)?;
        match field {
            crate::ninja_rope::RopeField::Word224 => body.word_224 = value as u32,
            crate::ninja_rope::RopeField::Word228 => body.word_228 = value as u32,
            crate::ninja_rope::RopeField::Word22c => body.entry.word_22c = value as u32,
            _ => return Err(MovementSessionError::Bounds("common rope scalar")),
        }
        Ok(())
    }
    pub fn clear_match_slope(&mut self, slot: usize) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        actor.reconcile.word_188 = 0;
        actor.reconcile.word_1a4 = 0;
        Ok(())
    }
}
