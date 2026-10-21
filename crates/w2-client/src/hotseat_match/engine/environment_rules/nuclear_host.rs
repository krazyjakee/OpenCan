//! Nuclear's actual borrowed actor/controller receiver in the normal match.
//! No alternate inventory, countdown, actor state, environment or random stream.
use super::super::{
    CheckedHotseatSetup, MatchControls, PreparedMatchResources, TurnState,
    request_journal::MatchRequestJournal,
    special_weapons::{NormalNuclearActor, NuclearSettings},
};
use super::EnvironmentController;
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    environment_rules::EnvironmentRules,
    ground_step::GroundPosition,
    hotseat_match::ShotPhase,
    worm_movement::{MovementMatchServices, MovementRequest},
};

pub(in crate::hotseat_match::engine) struct NormalNuclearContext<'a> {
    pub settings: NuclearSettings,
    pub configuration: &'a CheckedHotseatSetup,
    pub resources: &'a PreparedMatchResources,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub rules: &'a mut EnvironmentRules,
    pub controller: &'a mut EnvironmentController,
    pub action_pending: &'a mut u32,
    pub marker: &'a mut [u32; 5],
    pub journal: &'a mut MatchRequestJournal,
    pub finished: &'a mut bool,
}

impl NormalNuclearContext<'_> {
    fn flush(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    ) -> Result<(), String> {
        self.journal.flush(services).string_err()
    }
    fn acknowledge_finished(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        let old = self.controls.animal_actor[slot].selected_168;
        if old == 0 && !self.controls.ammo_pending[slot] {
            return Ok(());
        }
        self.flush(services)?;
        let entry = services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let cells = &mut self.controls.animal_actor[slot];
        cells.selected_168 = 0;
        cells.uses_258 = 0;
        cells.limit_25c = 0;
        services.set_match_herd_total(slot, 0).string_err()?;
        self.controls.finish_ammunition(slot);
        self.controls.shooting[slot].interrupt();
        self.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x425,
                    words: [entry.word_134, entry.word_138, old],
                },
            )
            .string_err()?;
        *self.finished = true;
        Ok(())
    }

    ///One42542d factory, shared by the standing action and the direct
    ///attached4232d0 path. The caller has emitted its sole424 notification.
    ///Adopt the actual incremented258 into this continuing Nuclear principal
    ///before synchronous73 entry; no old mobility counter is read afterward.
    pub(in crate::hotseat_match::engine) fn fire_factory(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        uses: i32,
        limit: i32,
    ) -> Result<(), String> {
        self.controls.animal_actor[slot].uses_258 = uses as u32;
        self.controls.animal_actor[slot].limit_25c = limit;
        self.controls.ammo_pending[slot] = true;
        //Nuclear Bomb47 stores descriptor5c=0.
        self.turn.record_firing_sequence(uses, limit, false);
        self.turn.record_weapon_retirement(
            self.settings.retirement_ms,
            self.turn
                .active
                .map(super::super::super::controls::physical_slot)
                == Some(slot)
                && services
                    .actor(slot)
                    .string_err()?
                    .health()
                    .is_some_and(|health| health.current > 0),
        );
        let settings = self.settings;
        NormalNuclearActor {
            services,
            receiver: self,
            slot,
        }
        .fire(settings)?;
        Ok(())
    }
}

/// Common primitives only. The actual64 receivers own430/431/environmental
/// state; existing actor/service/turn owners own transitions, labels and64(1).
/// Every operation runs inside this same transaction and can fail it atomically.
impl NormalNuclearContext<'_> {
    ///Current selected168/action260 and actual415ed0 result, without deciding
    ///family admission or replacing the retained inventory/physical owner.
    pub(in crate::hotseat_match::engine) fn admission_words(
        &self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(u32, u32, i32), String> {
        Ok((
            self.controls.animal_actor[slot].selected_168,
            self.controls.animal_actor[slot].input_260,
            i32::from(!super::super::super::controls::ready(
                services.actor(slot).string_err()?,
            )),
        ))
    }
    ///Shared423490 pre-branch bookkeeping: enter67 if needed, incrementmanual
    ///action, label, zerocharge/ordinal1/total1 and45bee0. No class1 voice draw.
    pub(in crate::hotseat_match::engine) fn begin_common_action(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        let mode = services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        if mode != 0x67 {
            self.enter_state(services, slot, 0x67)?;
        }
        let cells = &mut self.controls.animal_actor[slot];
        cells.selected_168 = 47;
        cells.uses_258 = cells.uses_258.wrapping_add(1);
        cells.limit_25c = self.settings.actions;
        cells.ordinal_264 = 1;
        cells.total_268 = 1;
        self.publish_actor_label(services, slot)?;
        self.controls.shooting[slot].charge = 0;
        //45bee0 updates source ownership/presentation, not a charging voice.
        //The current normal command/turn owner is already the admitted source.
        Ok(())
    }
    pub(in crate::hotseat_match::engine) fn water_request(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _: usize,
        mode: u32,
        coefficient: u32,
    ) -> Result<(), String> {
        self.rules
            .request_water(services.environment().waterline, mode, coefficient);
        *self.action_pending = 12;
        Ok(())
    }
    pub(in crate::hotseat_match::engine) fn environmental_request(
        &mut self,
        _: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _: usize,
        value: u32,
    ) -> Result<(), String> {
        self.rules.request_environment(value);
        Ok(())
    }
    pub(in crate::hotseat_match::engine) fn effect(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        effect: u32,
    ) -> Result<(), String> {
        self.flush(services)?;
        services
            .emit_match_effect_kind(slot, effect, 3)
            .string_err()?;
        self.flush(services)
    }
    ///Lookup1,0 /3f7, parameter0/nullpayload. Use the actual common receiver
    ///which clears shared30b8 before forwarding; shared278 is a distinct pending word.
    pub(in crate::hotseat_match::engine) fn begin_environmental_action(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _: usize,
    ) -> Result<(), String> {
        self.controller.inactivity = 0;
        //Core428650 BASE forwarding is synchronous. The actor receiver has no
        //3f7 health branch;419 is the separately recovered energy operation.
        self.flush(services)?;
        self.journal.camera_quiet_reset = true;
        Ok(())
    }
    ///Same draw-free45cc70 shared focus-bounds primitive used by57 animals.
    pub(in crate::hotseat_match::engine) fn focus_marker(
        &mut self,
        _: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _: usize,
        position: GroundPosition,
    ) -> Result<(), String> {
        *self.marker = [
            1,
            position.x as u32,
            position.y as u32,
            position.x as u32,
            position.y as u32,
        ];
        Ok(())
    }
    ///Checked current selected profile, sampled after the shared marker.
    pub(in crate::hotseat_match::engine) fn selected_nuclear_mode(
        &self,
        slot: usize,
    ) -> Result<u32, String> {
        if self.configuration.weapons[self.controls.selected_weapons[slot]]
            .id
            .value()
            != 47
        {
            return Err("The retained Nuclear action lost its checked physical selection.".into());
        }
        Ok(self.settings.mode)
    }
    /// Enter the actual4194f0 COMMON state. The child runs its own73 entry
    ///after this returns; this primitive must not recursively run family entry.
    pub(in crate::hotseat_match::engine) fn enter_state(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
        mode: u32,
    ) -> Result<(), String> {
        self.flush(services)?;
        let actor = services.actor(slot).string_err()?;
        let previous = actor.words().body.contact.landing.entry.word_8c;
        let current_resource = actor.words().provider.current.resource_8;
        let aim = self.controls.shooting[slot].aim as u32;
        //4238f0 returns DECIMAL100 (0x64) for kind4/subkind15.
        //73/6a/6b do not substitute a made-up sprite or clear this provider.
        let poses = if mode == 0x67 && previous != 0x6b {
            vec![self.resources.pose(100, 0)?]
        } else if mode == 0x69 && current_resource != 100 {
            vec![self.resources.pose(100, aim)?]
        } else {
            Vec::new()
        };
        let clear = !poses.is_empty();
        if actor.words().body.contact.landing.entry.word_104 != 0 {
            services
                .set_match_fall_context(slot, u32::from(self.configuration.fall_damage_percent))
                .string_err()?;
            super::super::mobility_tools::borrowed_constraint_release(services, slot)?;
        }
        services
            .enter_match_pose(slot, mode, clear, &poses)
            .string_err()?;
        if mode == 0x69 && current_resource == 100 {
            services.set_match_phase(slot, aim).string_err()?;
        }
        let count = self.controls.shooting[slot].remaining();
        match mode {
            0x69 => self.controls.shooting[slot].set_action_phase(ShotPhase::BeforeLaunch, count),
            0x6a => self.controls.shooting[slot].set_action_phase(ShotPhase::AfterLaunch, count),
            0x6b => self.controls.shooting[slot].set_action_phase(ShotPhase::Finishing, count),
            0x65 | 0x67 => self.controls.shooting[slot].set_action_phase(ShotPhase::Aiming, count),
            _ => {}
        }
        let cells = self.controls.animal_actor[slot];
        if ((0x68..=0x71).contains(&previous) || previous == 0x73)
            && !((0x68..=0x71).contains(&mode) || mode == 0x73)
            && cells.uses_258 == cells.limit_25c as u32
            && previous != 0x70
            && services
                .actor(slot)
                .string_err()?
                .words()
                .body
                .contact
                .landing
                .entry
                .word_2a0
                == 0
        {
            self.acknowledge_finished(services, slot)?;
        }
        self.flush(services)
    }
    /// Common4254ae virtual64(1), distinct from stock/action retirement.
    pub(in crate::hotseat_match::engine) fn finish_factory(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        services.set_match_enabled(slot, 1).string_err()
    }
    /// Exact45cd10 reads the actual shared278 word. It is not an adapter timer.
    pub(in crate::hotseat_match::engine) fn shared_action_pending(&self) -> bool {
        *self.action_pending != 0
    }
    /// Existing418a80 actor-label operation, including its actual45caa0 route.
    pub(in crate::hotseat_match::engine) fn publish_actor_label(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _: usize,
    ) -> Result<(), String> {
        //The normal renderer reads the committed physical actor and bound
        //health directly. No original label texture or hidden health cache is
        //synthesized; preserve the immediate notification boundary.
        self.flush(services)
    }
    ///The actual selected actor278 word, retained by the common action owner.
    pub(in crate::hotseat_match::engine) fn actor_countdown(&self, slot: usize) -> i32 {
        self.controls.shooting[slot].remaining()
    }
    pub(in crate::hotseat_match::engine) fn set_actor_countdown(
        &mut self,
        slot: usize,
        value: i32,
    ) {
        let phase = self.controls.shooting[slot].phase;
        self.controls.shooting[slot].set_action_phase(phase, value);
    }
    ///Actual retained2a0, shared with57's herd action; no duplicate herd state.
    pub(in crate::hotseat_match::engine) fn retained_herd_pending(
        &self,
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> bool {
        services.actors()[slot]
            .is_some_and(|actor| actor.words().body.contact.landing.entry.word_2a0 != 0)
    }
    ///The normal424/425 action/factory route at the current actor visit.
    ///Its factory consumes NormalNuclearActor::fire; this is not a second Fire.
    pub(in crate::hotseat_match::engine) fn dispatch_current(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        self.flush(services)?;
        let entry = services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        self.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [entry.word_134, entry.word_138, 47],
                },
            )
            .string_err()?;
        let sequence = self.controls.animal_actor[slot];
        self.fire_factory(services, slot, sequence.uses_258 as i32, sequence.limit_25c)
    }
    ///Common424330/421c90/419480 completion, with existing action/ammo/turn
    ///ownership. This includes actual repeat eligibility, not a stock shortcut.
    pub(in crate::hotseat_match::engine) fn finish_current(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        slot: usize,
    ) -> Result<(), String> {
        let cells = self.controls.animal_actor[slot];
        //420df0: an action limit permits another human action, rather than
        //automatically firing or charging a second inventory debit.
        let mode = if cells.input_260 != 0 && (cells.uses_258 as i32) < cells.limit_25c {
            0x67
        } else {
            0x65
        };
        self.enter_state(services, slot, mode)
    }
}
