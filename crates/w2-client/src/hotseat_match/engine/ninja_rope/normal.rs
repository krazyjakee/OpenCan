use super::super::rope_host::{self, RopeFamilies};
use super::super::{PreparedMatchResources, request_journal::MatchRequestJournal};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ninja_rope::{
        ACTOR_MODE, RopeAirborneHost, RopeEntryHost, RopeEntryInput, RopeField, RopeWords,
        enter_rope, refire_airborne,
    },
    provider_phase::ProviderPhaseEntry,
    worm_movement::MovementMatchServices,
};

///The outer MatchCore transaction borrows its sole actor/provider/request
///owner. RopeState is accessed in the SAME controls.rope slot, never copied
///beside controls where an immediate foreign receiver could miss its updates.
pub(in crate::hotseat_match::engine) struct NormalRopeContext<'a, 'session, 'families> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub journal: &'a mut MatchRequestJournal,
    pub terrain: &'a super::super::homing::StagedTerrain,
    pub configuration: &'a super::super::CheckedHotseatSetup,
    pub controls: &'a mut super::super::MatchControls,
    pub families: &'a mut RopeFamilies<'families>,
}

struct EntryHost<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
    pose: Option<ProviderPhaseEntry>,
}

impl RopeEntryHost for EntryHost<'_, '_, '_, '_> {
    type Error = String;

    fn provider(&mut self, resource: u32, aim: i32) -> Result<(), String> {
        let pose = self
            .pose
            .ok_or("A rope re-fire must not clear its provider.")?;
        debug_assert_eq!((resource, aim as u32), (pose.resource_8, pose.phase_c));
        self.context
            .services
            .set_match_provider(self.slot, true, &[pose])
            .string_err()
    }

    fn request_turn_busy(&mut self) -> Result<(), String> {
        self.context.families.request_turn_busy()
    }

    fn publish_word(&mut self, field: RopeField, value: i32) -> Result<(), String> {
        self.context.commit_word(self.slot, field, value)
    }

    fn firing_sound(&mut self) -> Result<(), String> {
        self.context
            .services
            .emit_match_effect_kind(self.slot, 0x36, 3)
            .string_err()?;
        self.context
            .journal
            .flush(self.context.services)
            .string_err()
    }
}

impl RopeAirborneHost for EntryHost<'_, '_, '_, '_> {
    fn stop_sound(&mut self) -> Result<(), String> {
        self.context.stop_sound(self.slot)
    }
}

///Actual mode70 entry adapter, after ROOT's common mode entry and before the
///one principal visit. Resolve actual resource metadata; missing sprites fail
///the outer transaction instead of supplying synthetic provider defaults.
pub(in crate::hotseat_match::engine) fn normal_enter(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    aim: i32,
    settings: super::RopeSettings,
) -> Result<(), String> {
    let actor = context.services.actor(slot).string_err()?;
    let actor_words = actor.words();
    if actor_words.body.contact.landing.entry.word_8c != ACTOR_MODE {
        return Err("The rope entry requires the actual actor mode70.".to_owned());
    }
    let input = RopeEntryInput {
        aim_220: aim,
        facing_1a0: actor_words.body.contact.word_1a0 as i32,
        repeat_setting: settings.repeat_setting,
    };
    let pose = context
        .resources
        .pose(w2_sim::ninja_rope::ENTRY_RESOURCE, aim as u32)?;
    context.journal.flush(context.services).string_err()?;
    let mut words = context.snapshot(slot)?;
    enter_rope(
        &mut words,
        input,
        &mut EntryHost {
            context,
            slot,
            pose: Some(pose),
        },
    )
}

///The original input owner supplies actual168/260 and routes only its current
///checked physical29 descriptor here. No inferred keyboard edge, aiming mode
///restriction or invented stock decrement is substituted for these words.
pub(in crate::hotseat_match::engine) fn normal_refire(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    aim: i32,
    settings: super::RopeSettings,
    selected_168: u32,
    input_260: u32,
) -> Result<bool, String> {
    if selected_168 == 0 || input_260 == 0 {
        return Ok(false);
    }
    let actor = context.services.actor(slot).string_err()?;
    let input = RopeEntryInput {
        aim_220: aim,
        facing_1a0: actor.words().body.contact.word_1a0 as i32,
        repeat_setting: settings.repeat_setting,
    };
    context.journal.flush(context.services).string_err()?;
    let mut words = context.snapshot(slot)?;
    refire_airborne(
        &mut words,
        input,
        &mut EntryHost {
            context,
            slot,
            pose: None,
        },
    )
}

///One actual422030 principal after the existing shared prefix. ROOT applies
///the returned common4194f0 transition at this point using its one actor owner.
///A preceding synchronous receiver's changed mode is never overwritten.
pub(in crate::hotseat_match::engine) fn normal_principal(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<(), String> {
    let actor = context.services.actor(slot).string_err()?;
    let words = actor.words();
    let mode = words.body.contact.landing.entry.word_8c;
    let facing = words.body.contact.word_1a0 as i32;
    let word_13c = words.control.word_13c;
    let aux = rope_host::auxiliary(context, slot)?;
    if mode == ACTOR_MODE {
        if let Some(next) = context.snapshot(slot)?.principal_mode(aux.selected_168) {
            rope_host::common_entry(context, slot, next, false, &[])?;
        }
    } else if mode == 0x78 {
        //One proved61export; phase, coefficient, conditionalentry in order.
        let next =
            w2_sim::mobility_tools::hang_principal(aux.angle_104, facing, word_13c, aux.word_140);
        context
            .services
            .set_match_phase(slot, next.phase as u32)
            .string_err()?;
        rope_host::coefficient_a8(context.services, slot, next.coefficient_a8)?;
        if next.leave {
            rope_host::common_entry(context, slot, 0x65, false, &[])?;
        }
    }
    context.journal.flush(context.services).string_err()
}

impl NormalRopeContext<'_, '_, '_> {
    fn state(&self, slot: usize) -> Result<&super::RopeState, String> {
        self.controls
            .rope
            .get(slot)
            .ok_or_else(|| "The rope actor slot is unavailable.".to_owned())
    }
    fn state_mut(&mut self, slot: usize) -> Result<&mut super::RopeState, String> {
        self.controls
            .rope
            .get_mut(slot)
            .ok_or_else(|| "The rope actor slot is unavailable.".to_owned())
    }
    fn stop_sound(&mut self, slot: usize) -> Result<(), String> {
        self.families
            .stop_sound(self.services, self.controls, self.journal, slot)
    }
    fn snapshot(&self, slot: usize) -> Result<RopeWords, String> {
        Ok(self
            .state(slot)?
            .snapshot(self.services.actor(slot).string_err()?))
    }
    fn commit_word(&mut self, slot: usize, field: RopeField, value: i32) -> Result<(), String> {
        match field {
            RopeField::Word224 | RopeField::Word228 | RopeField::Word22c => {
                rope_host::actor_word(self.services, slot, field, value)?
            }
            RopeField::Word230 => self.state_mut(slot)?.word_230 = value,
            RopeField::Word238 => self.state_mut(slot)?.word_238 = value,
            RopeField::Word23c => self.state_mut(slot)?.word_23c = value,
        }
        Ok(())
    }
}

///Same actor event prefix, after424330 and before425520. The current physical
///mode and current geometry are read even after the player switches weapons.
pub(in crate::hotseat_match::engine) fn normal_prefix(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<w2_sim::ninja_rope::RopeFlightOutcome, String> {
    let mut words = context.snapshot(slot)?;
    w2_sim::ninja_rope::advance_flying_head(context, slot, &mut words)
}

mod control;
mod world;
pub(in crate::hotseat_match::engine) use control::{normal_aim, normal_fire};
mod steering;
pub(in crate::hotseat_match::engine) use steering::{normal_aim_input, normal_hang_control};
mod attached;
mod attached_throw;
pub(in crate::hotseat_match::engine) use attached::{
    NormalAttachedWorld, normal_attached_fire, normal_rope_attached_fire,
};
mod detach;
pub(in crate::hotseat_match::engine) use detach::normal_detach;
mod constraint;
pub(in crate::hotseat_match::engine) use constraint::{
    normal_attach_c8, normal_release_constraint, normal_update_d4, normal_value_d0,
};

mod class2_drop;
pub(in crate::hotseat_match::engine) use class2_drop::normal_deploy_current_class2;
