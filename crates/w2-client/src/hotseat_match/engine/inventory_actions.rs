//! Physical45/46 class4 actions in the existing normal match transaction.
//! The inventory child supplies family decisions; this host borrows the sole
//! actor, stock, turn, services and ordered request journal.
use super::super::controls::{
    inventory::{
        selection, utility,
        utility_action::{self, UtilityAction, UtilitySettings},
    },
    physical_slot,
};
use super::{
    CheckedHotseatSetup, MatchControls, PreparedMatchResources, TurnState,
    request_journal::MatchRequestJournal,
};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    hotseat_match::ShotPhase,
    worm_movement::{MovementMatchServices, MovementRequest, MovementTerrain},
};

///The actual actor414 receiver, synchronous with the controller's first414.
///Its virtualEC is the full104 getter, not F4 or the unrelated roster word.
///Only a recovering caller needs the current staged terrain; unavailable
///geometry rejects the enclosing transaction rather than using old terrain.
pub(super) fn actor_controls_414(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    terrain: Option<MovementTerrain<'_>>,
    slot: usize,
) -> Result<(), String> {
    services.set_match_tool_word_140(slot, 1).string_err()?;
    if services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_104
        != 0
    {
        let terrain = terrain.ok_or(
            "Actor414 virtualEC recovery requires the current staged terrain; the complete action is rolled back.",
        )?;
        services.enter_mode(slot, terrain, 0x7d).string_err()?;
    }
    Ok(())
}

///The settled actor415 receiver.45cc70 replaces the shared focus region and
///clears3130; its caller adopts the returned five words in that SAME region.
///The registry rank changes before140 clears, without a tick or random draw.
pub(super) fn actor_controls_415(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    journal: &mut MatchRequestJournal,
    slot: usize,
) -> Result<[u32; 5], String> {
    let position = services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .position;
    let entity = super::common_registry::RegistryEntity::Actor {
        slot: u8::try_from(slot).map_err(|_| "Actor415 physical slot is out of range.")?,
    };
    let rank = journal
        .common_registry
        .physical_entries()
        .find(|entry| entry.entity == entity)
        .map(|entry| entry.rank)
        .ok_or("Actor415 has no registered physical identity.")?;
    journal.camera_quiet_reset = true;
    if rank != 0 {
        journal.promote_entity(entity)?;
    }
    services.set_match_tool_word_140(slot, 0).string_err()?;
    Ok(w2_sim::animal_weapons::animal_phase_marker(position))
}

///439c80/424 sends414 only on the first false-to-true4a0 transition.
///The firing owner supplies its current staged collision rows, never an old
///resource snapshot. A full equal-use pair and repeated424 emit no414.
pub(super) fn record_team_firing_sequence(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    turn: &mut TurnState,
    resources: &PreparedMatchResources,
    collision: Option<&[u8]>,
    slot: usize,
    sequence: [i32; 2],
    counts_attack: bool,
) -> Result<(), String> {
    let previous = turn.controls_ended;
    turn.record_firing_sequence(sequence[0], sequence[1], counts_attack);
    if !previous && turn.controls_ended {
        let terrain = collision
            .map(|rows| {
                w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), rows)
                    .map(|mask| {
                        MovementTerrain::new(
                            mask,
                            resources.worm.mask(),
                            resources.worm.offset.0,
                            resources.worm.offset.1,
                        )
                    })
                    .string_err()
            })
            .transpose()?;
        actor_controls_414(services, terrain, slot)?;
    }
    Ok(())
}

///The actual controller's7d4 word2 after synchronous registry visits.406cd0
///starts the counter at0;435b40 sends427 on construction and435f50 sends429
///on destruction. At this observation it equals the live notifying entries.
///No category, current packet mutation, timer, ammo arm or second state is used.
pub(super) fn team_task_count(entries: &[Option<super::MatchProjectile>]) -> u32 {
    entries
        .iter()
        .flatten()
        .filter(|entry| entry.team_task_notification)
        .fold(0_u32, |count, _| count.wrapping_add(1))
}

///439210 releases the actual retained actor for every selected family. The
///same415ad0 word proves ownership; a weapon kind is not a controller guard.
pub(super) fn retained_owner_slot(controls: &MatchControls, turn: &TurnState) -> Option<usize> {
    let owner = turn.active?;
    let slot = super::physical_slot(owner);
    (controls.inventory_active_worms[slot / 8] == u32::from(owner.1)).then_some(slot)
}

///Only the actual retained controller owner and its checked selected utility
///can consume this receiver. Physical identity is resolved before borrowing it;
///neither a current mode nor an ammo flag substitutes for the owner words.
pub(super) fn retained_utility_slot(
    controls: &MatchControls,
    configuration: &CheckedHotseatSetup,
    turn: &TurnState,
) -> Option<usize> {
    let slot = retained_owner_slot(controls, turn)?;
    let index = controls.selected_profile(slot)?;
    UtilityAction::from_physical(configuration.weapons.get(index)?.id.value())?;
    Some(slot)
}

pub(in crate::hotseat_match) struct NormalUtilityContext<'a, 'session> {
    pub(super) services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub(super) configuration: &'a CheckedHotseatSetup,
    pub(super) resources: &'a PreparedMatchResources,
    pub(super) elapsed_ms: u32,
    ///The caller's current staged collision rows, for actor416's7d recovery.
    pub(super) collision: Option<&'a [u8]>,
    pub(super) controls: &'a mut MatchControls,
    pub(super) turn: &'a mut TurnState,
    pub(super) journal: &'a mut MatchRequestJournal,
    pub(super) slot: usize,
    pub(super) finished: &'a mut bool,
}

impl NormalUtilityContext<'_, '_> {
    pub fn settings(&self) -> Result<UtilitySettings, String> {
        let index = self
            .controls
            .selected_profile(self.slot)
            .ok_or("The utility action lost its current physical selection.")?;
        let profile = self
            .configuration
            .weapons
            .get(index)
            .ok_or("The utility action lost its prepared capability.")?;
        let action = UtilityAction::from_physical(profile.id.value())
            .ok_or("The selected physical weapon is not a utility action.")?;
        if self.configuration.weapon_discriminators[profile.id.index()] != [4, action.subkind(), 0]
        {
            return Err("The retained utility descriptor changed.".into());
        }
        Ok(UtilitySettings {
            action,
            actions: self.configuration.weapon_action_limits[profile.id.index()],
            retirement_ms: profile.fire_retreat_ms,
        })
    }
    pub fn begin(&mut self) -> Result<bool, String> {
        let settings = self.settings()?;
        utility_action::begin(self, settings)
    }
    pub fn control(&mut self) -> Result<bool, String> {
        let settings = self.settings()?;
        utility_action::control(self, settings)
    }
    ///439210 calls the actual416 receiver before clearing its controller
    ///owner. A physical action's mode is not permission to skip that receiver.
    pub fn release_owner(&mut self) -> Result<(), String> {
        //The actual caller has no second439210 owner after415ad0 cleared
        //this word. Do not manufacture another416/425 for a dormant or
        //different slot merely because its prepared utility remains selected.
        if retained_utility_slot(self.controls, self.configuration, self.turn) != Some(self.slot) {
            return Ok(());
        }
        self.release_team_416()?;
        self.turn.finish_owner();
        Ok(())
    }

    ///43aa40's actual acknowledged/full-roster-zero branch forwards TEAM421
    ///before41a. Its actor conditionally leaves aimed67, then clears260.
    pub fn acknowledged_team_421(&mut self) -> Result<(), String> {
        self.controls.inventory_team_planning[self.slot / 8] = false;
        if self.mode() == 0x67 {
            self.retirement_idle_entry()?;
        }
        self.controls.animal_actor[self.slot].input_260 = 0;
        Ok(())
    }

    ///The actual TEAM416 forwards actor416, completes any armed TEAM98
    ///debit, then clears98. Manual407500 calls only actor416 and retains98.
    pub fn release_team_416(&mut self) -> Result<(), String> {
        self.release_actor_416()?;
        self.controls.finish_ammunition(self.slot);
        self.controls.inventory_team_weapons[self.slot / 8] = 0;
        Ok(())
    }

    ///The selected controller caller owns admission/order. This is the same
    ///actor's416, not a synthesized ControlsEnded/mode65/ammunition callback.
    pub fn release_actor_416(&mut self) -> Result<(), String> {
        super::selection_pause::clear_team(self.turn, self.journal, self.slot).string_err()?;
        self.services
            .with_actor(self.slot, |actor, _| {
                super::surrender_pose::bind(actor, self.controls)
            })
            .string_err()?;
        self.retire_actor_416_prefix()?;
        //41bc69..41bc94 uses the actual413 stamp and SAME staged274.
        //Missing activation is an invalid caller state, not permission to use
        //zero, registry268, remaining turn time or a host clock.
        let started=self.controls.inventory_started_at[self.slot]
            .ok_or("Actor416 accounting requires its actual413 activation stamp; the retirement is rolled back.")?;
        self.controls.inventory_retired_at[self.slot] = Some(self.elapsed_ms);
        utility_action::record_elapsed(
            &mut self.controls.utility_accounting[self.slot],
            started,
            self.elapsed_ms,
        );
        Ok(())
    }

    ///All modeled writes before the separate unproved accounting tail, in
    ///the complete cached41a9a0 event416 order. Used by the actual receiver
    ///above; the enclosing MatchCore transaction owns rollback of every write.
    fn retire_actor_416_prefix(&mut self) -> Result<(), String> {
        self.flush()?;
        let entry = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let old = self.controls.animal_actor[self.slot];
        if self.controls.retire_between_actions(self.slot) || old.uses_258 != 0 {
            //41baf9 snapshots this payload BEFORE selected168 is cleared.
            //The zero-uses branch below never invents this explicit425.
            let cells = &mut self.controls.animal_actor[self.slot];
            cells.uses_258 = 0;
            cells.limit_25c = 0;
            cells.selected_168 = 0;
            if entry.word_2a0 != 0 {
                self.services
                    .set_match_herd_total(self.slot, 0)
                    .string_err()?;
            }
            self.controls.finish_ammunition(self.slot);
            self.journal
                .retain_detached(
                    self.slot,
                    MovementRequest {
                        tag: 0x425,
                        words: [entry.word_134, entry.word_138, old.selected_168],
                    },
                )
                .string_err()?;
            *self.finished = true;
        } else if old.selected_168 != 0 {
            //Only old258==0 takes this conditional virtual80(65). Enter uses
            //the existing4194f0 exit/acknowledgement owner and its exact guards.
            if matches!(self.mode(), 0x67..=0x71 | 0x73) {
                self.retirement_idle_entry()?;
            }
            self.controls.animal_actor[self.slot].selected_168 = 0;
            self.controls.rope[self.slot].word_23c = 0;
        }
        //41bba0 performs these writes after EITHER branch. In particular the
        //old nonzero branch does not unconditionally force the actor to65 or
        //erase its retained counter278, charge, aim, fuse or high-bounce word.
        let cells = &mut self.controls.animal_actor[self.slot];
        cells.uses_258 = u32::MAX;
        cells.limit_25c = -1;
        if self.mode() == 0x67 {
            self.retirement_idle_entry()?;
        }
        self.controls.animal_actor[self.slot].input_260 = 0;
        self.services
            .set_match_tool_word_140(self.slot, 0)
            .string_err()?;
        self.services
            .set_match_controlled(self.slot, false)
            .string_err()?;
        self.controls.actor_draw[self.slot].retire();
        selection::retain_active_worm(&mut self.controls.inventory_active_worms, entry.word_134, 0)
            .string_err()?;
        if self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_104
            != 0
        {
            //Cached worm vtable268 binds virtualEC to40a8b0, whose saved
            //getter reads full104 (E8/40a8a0 reads EC instead).41bc30 then
            //takes virtual80(7d), the same recovery as actor414: a worm still
            //on the rope when its turn ends drops from it.
            let rows = self.collision.ok_or(
                "Actor416 virtualEC recovery requires the current staged terrain; the complete retirement is rolled back.",
            )?;
            let mask = w2_sim::terrain::MonoMask::new(self.resources.terrain.mask().layout(), rows)
                .string_err()?;
            let terrain = MovementTerrain::new(
                mask,
                self.resources.worm.mask(),
                self.resources.worm.offset.0,
                self.resources.worm.offset.1,
            );
            self.services
                .enter_mode(self.slot, terrain, 0x7d)
                .string_err()?;
        }
        self.services
            .set_match_rope_word(self.slot, w2_sim::ninja_rope::RopeField::Word224, 0)
            .string_err()?;
        self.services
            .set_match_rope_word(self.slot, w2_sim::ninja_rope::RopeField::Word22c, 0)
            .string_err()?;
        self.flush()
    }
    fn retirement_idle_entry(&mut self) -> Result<(), String> {
        //Cached complete41fd10/query262 and the4194f0 tail do not store278.
        //Reuse the existing actual entry/provider/ack owner, while preserving
        //the raw counter rather than treating416 as a shooting interrupt.
        let counter = self.counter();
        let utility = self
            .controls
            .selected_profile(self.slot)
            .is_some_and(|index| {
                UtilityAction::from_physical(self.configuration.weapons[index].id.value()).is_some()
            });
        if utility {
            self.enter(0x65)?;
        } else {
            //The same416 is used by manual407500 for ordinary weapons. Its
            //idle65 entry does not require a utility descriptor or its poses.
            //Manual admission excludes an already firing action sequence.
            self.flush()?;
            let actor = self.services.actor(self.slot).string_err()?;
            let (clear, poses) =
                super::idle_pose::entry(actor, &self.controls.surrendered, self.resources)
                    .string_err()?;
            self.services
                .enter_match_pose(self.slot, 0x65, clear, &poses)
                .string_err()?;
            self.controls.shooting[self.slot].set_action_phase(ShotPhase::Aiming, counter);
            self.flush()?;
        }
        self.set_counter(counter);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        self.journal.flush(self.services).string_err()
    }
    fn acknowledge(&mut self) -> Result<(), String> {
        let old = self.controls.animal_actor[self.slot].selected_168;
        if old == 0 && !self.controls.ammo_pending[self.slot] {
            return Ok(());
        }
        self.flush()?;
        let entry = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let cells = &mut self.controls.animal_actor[self.slot];
        cells.selected_168 = 0;
        cells.uses_258 = 0;
        cells.limit_25c = 0;
        self.controls.finish_ammunition(self.slot);
        self.controls.shooting[self.slot].interrupt();
        self.journal
            .retain_detached(
                self.slot,
                MovementRequest {
                    tag: 0x425,
                    words: [entry.word_134, entry.word_138, old],
                },
            )
            .string_err()?;
        *self.finished = true;
        Ok(())
    }
}

/// Only the normal engine owns these common operations. The action-specific
/// producer calls them synchronously, including callbacks which can change
/// the current actor mode. An error propagates to the outer rollback.
impl NormalUtilityContext<'_, '_> {
    pub(in crate::hotseat_match) fn mode(&self) -> u32 {
        self.services.actors()[self.slot]
            .expect("current utility actor")
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c
    }
    pub(in crate::hotseat_match) fn selected(&self) -> u32 {
        self.controls.animal_actor[self.slot].selected_168
    }
    pub(in crate::hotseat_match) fn input_enabled(&self) -> u32 {
        self.controls.animal_actor[self.slot].input_260
    }
    /// Actual full415ed0 / PreparedControl.tools().roster_f00, not ready().
    pub(in crate::hotseat_match) fn roster_guard(&self) -> u32 {
        self.services.actors()[self.slot]
            .expect("current utility actor")
            .tools()
            .roster_f00
    }
    pub(in crate::hotseat_match) fn counter(&self) -> i32 {
        self.controls.shooting[self.slot].remaining()
    }
    pub(in crate::hotseat_match) fn set_counter(&mut self, value: i32) {
        let phase = self.controls.shooting[self.slot].phase;
        self.controls.shooting[self.slot].set_action_phase(phase, value);
    }
    pub(in crate::hotseat_match) fn retained_herd(&self) -> u32 {
        self.services.actors()[self.slot]
            .expect("current utility actor")
            .words()
            .body
            .contact
            .landing
            .entry
            .word_2a0
    }
    pub(in crate::hotseat_match) fn begin_common(
        &mut self,
        settings: UtilitySettings,
    ) -> Result<(), String> {
        if self.mode() != 0x67 {
            self.enter(0x67)?;
        }
        let cells = &mut self.controls.animal_actor[self.slot];
        cells.uses_258 = cells.uses_258.wrapping_add(1);
        cells.limit_25c = settings.actions;
        cells.ordinal_264 = 1;
        cells.total_268 = 1;
        self.controls.shooting[self.slot].charge = 0;
        //The committed renderer already reads the real actor's label. This
        //boundary preserves ordering without private text or a class1 voice.
        self.flush()
    }
    pub(in crate::hotseat_match) fn enter(&mut self, mode: u32) -> Result<(), String> {
        self.flush()?;
        let previous = self.mode();
        let settings = self.settings()?;
        let current = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .provider
            .current
            .resource_8;
        let aim = self.controls.shooting[self.slot].aim as u32;
        let poses = if mode == 0x67 && previous != 0x6b {
            let mut poses = Vec::with_capacity(2);
            if previous == 0x65 {
                poses.push(self.resources.pose(settings.action.draw_resource(), 0)?);
            }
            poses.push(self.resources.pose(settings.action.aim_resource(), 0)?);
            poses
        } else if mode == 0x69 && current != settings.action.aim_resource() {
            vec![self.resources.pose(settings.action.aim_resource(), aim)?]
        } else {
            Vec::new()
        };
        self.services
            .enter_match_pose(self.slot, mode, !poses.is_empty(), &poses)
            .string_err()?;
        if mode == 0x69 && current == settings.action.aim_resource() {
            self.services.set_match_phase(self.slot, aim).string_err()?;
        }
        let (phase, count) = match mode {
            0x69 => (ShotPhase::BeforeLaunch, 1),
            0x6a => (ShotPhase::AfterLaunch, 0),
            0x6b => (ShotPhase::Finishing, 0),
            _ => (ShotPhase::Aiming, 0),
        };
        self.controls.shooting[self.slot].set_action_phase(phase, count);
        let cells = self.controls.animal_actor[self.slot];
        if (0x68..=0x71).contains(&previous)
            && !(0x68..=0x71).contains(&mode)
            && previous != 0x70
            && cells.uses_258 == cells.limit_25c as u32
            && self.retained_herd() == 0
        {
            self.acknowledge()?;
        }
        self.flush()
    }
    /// Same424090/423b70/425060 call site; this invokes `factory` below.
    pub(in crate::hotseat_match) fn dispatch(
        &mut self,
        settings: UtilitySettings,
    ) -> Result<(), String> {
        self.flush()?;
        let actor = self.services.actor(self.slot).string_err()?;
        let entry = actor.words().body.contact.landing.entry;
        let eligible = self.turn.active.map(physical_slot) == Some(self.slot)
            && actor.health().is_some_and(|health| health.current > 0);
        self.controls.ammo_pending[self.slot] = true;
        self.journal
            .retain_detached(
                self.slot,
                MovementRequest {
                    tag: 0x424,
                    words: [entry.word_134, entry.word_138, settings.action.physical()],
                },
            )
            .string_err()?;
        let sequence = self.controls.animal_actor[self.slot];
        record_team_firing_sequence(
            self.services,
            self.turn,
            self.resources,
            None,
            self.slot,
            [sequence.uses_258 as i32, sequence.limit_25c],
            crate::hotseat_match::configuration::descriptor_counts_attack(
                settings.action.physical(),
            ),
        )?;
        self.turn
            .record_weapon_retirement(settings.retirement_ms, eligible);
        utility_action::factory(self, settings)
    }
    /// Existing420df0 repeat/finish and4194f0/419480 acknowledgement owner.
    pub(in crate::hotseat_match) fn finish(&mut self) -> Result<(), String> {
        let cells = self.controls.animal_actor[self.slot];
        self.enter(
            if cells.input_260 != 0 && (cells.uses_258 as i32) < cells.limit_25c {
                0x67
            } else {
                0x65
            },
        )
    }
    /// Existing425060 virtual68() read, then virtual64(0), in that order.
    pub(in crate::hotseat_match) fn factory_prefix(&mut self) -> Result<(), String> {
        self.flush()?;
        //40a690's getter has no side effect; virtual64(0) sets the existing
        //body84, exactly as the same common factory's final64(1) restores it.
        self.services.set_match_enabled(self.slot, 0).string_err()
    }
    /// Actual owner's team payload, delivered through the current journal and
    /// receiver. This must not enqueue a second MatchCommand or mutate health.
    pub(in crate::hotseat_match) fn team_event(&mut self, event: u32) -> Result<(), String> {
        self.flush()?;
        let entry = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        if !matches!(event, 0x409 | 0x40a) {
            return Err("The utility emitted an unsupported team event.".into());
        }
        self.journal
            .retain_detached(
                self.slot,
                MovementRequest {
                    tag: event,
                    words: [entry.word_134, 0, 0],
                },
            )
            .string_err()?;
        if event == 0x40a {
            //415df0 sets the team flag.43aa40, after the ordered actor/body
            //work and actual eligibility query, owns the later439210/416.
            //Do not retire mode69 synchronously or rename this into Skip.
            let first = self.controls.surrendered[self.slot / 8] == 0;
            utility::surrender(&mut self.controls.surrendered, entry.word_134).string_err()?;
            self.services
                .with_actor(self.slot, |actor, _| {
                    super::surrender_pose::bind(actor, self.controls)
                })
                .string_err()?;
            if first {
                self.journal.retain_surrender_reply(
                    self.services,
                    entry.word_134,
                    &self.configuration.roster.counts[..self.configuration.teams.len()],
                )?;
            }
            return Ok(());
        }
        //439f1d..439f68: an owned409 without an attacking424 (4b8) asks
        //45d0d0 for the farthest other team from retained534/538, falling
        //back to484, then queues bank9 before45cce0/439210 release.
        if let Some((team, _)) = self.turn.active
            && !self.turn.attacked
        {
            self.journal.retain_controller_reply(
                self.services,
                u32::from(team),
                9,
                &self.configuration.roster.counts[..self.configuration.teams.len()],
            )?;
        }
        self.release_owner()
    }
    /// Actual416080(team,worm,7). Its remaining source binding is explicit;
    /// this method has no default/no-op implementation.
    pub(in crate::hotseat_match) fn skip_marker(&mut self) -> Result<(), String> {
        //The shared allocation's actual REP STOSD/STOSB proves zero for
        //these16 covered cells.415520/415540 do not overwrite them. Apply
        //the FULL416080 ADD on the sole staged controls cell, never stock,
        //health, a boolean marker or a parallel per-frame counter.
        utility_action::record_skip(&mut self.controls.utility_accounting[self.slot]);
        Ok(())
    }
    /// Existing425060 final virtual64(1).
    pub(in crate::hotseat_match) fn factory_suffix(&mut self) -> Result<(), String> {
        self.flush()?;
        self.services.set_match_enabled(self.slot, 1).string_err()?;
        self.flush()
    }
}
