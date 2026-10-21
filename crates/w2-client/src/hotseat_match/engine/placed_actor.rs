//! Common actor/factory primitives lent to55's owned normal action adapter.
use super::placed_explosives::{NormalDropContext, PlacedSettings};
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::placed_explosives::{Class2DropWords, DeploymentInput};
use w2_sim::worm_movement::MovementMatchServices;

pub(super) struct NormalPlacedActorContext<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut terrain_changes::TerrainChanges,
    pub journal: &'a mut request_journal::MatchRequestJournal,
    pub launches: &'a mut Vec<(usize, [u32; 11])>,
    pub slot: usize,
}
impl NormalPlacedActorContext<'_, '_> {
    pub fn settings(&self) -> Result<PlacedSettings, String> {
        self.configuration.weapons[self.controls.selected_weapons[self.slot]]
            .placed
            .ok_or_else(|| "The selected actor has no checked placed profile.".into())
    }
    pub fn mode(&self) -> Result<u32, String> {
        Ok(self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c)
    }
    pub fn counter(&self) -> i32 {
        self.controls.shooting[self.slot].remaining()
    }
    pub fn set_phase(&mut self, phase: w2_sim::hotseat_match::ShotPhase, count: i32) {
        self.controls.shooting[self.slot].set_action_phase(phase, count);
    }
    pub fn pose(
        &self,
        resource: u32,
        phase: u32,
    ) -> Result<w2_sim::provider_phase::ProviderPhaseEntry, String> {
        self.resources.pose(resource, phase)
    }
    pub fn enter(
        &mut self,
        mode: u32,
        clear: bool,
        poses: &[w2_sim::provider_phase::ProviderPhaseEntry],
    ) -> Result<(), String> {
        self.journal.flush(self.services).string_err()?;
        //An ordinary65 entry also runs41fd10's table row.
        let idle = if mode == 0x65 && !clear && poses.is_empty() {
            let actor = self.services.actor(self.slot).string_err()?;
            Some(
                super::idle_pose::entry(actor, &self.controls.surrendered, self.resources)
                    .string_err()?,
            )
        } else {
            None
        };
        let (clear, poses) = match &idle {
            Some((clear, poses)) => (*clear, poses.as_slice()),
            None => (clear, poses),
        };
        self.services
            .enter_match_pose(self.slot, mode, clear, poses)
            .string_err()?;
        self.journal.flush(self.services).string_err()
    }
    pub fn deployment_input(&self) -> Result<DeploymentInput, String> {
        let settings = self.settings()?;
        let words = self.services.actor(self.slot).string_err()?.words();
        let actor = words.body.contact.landing;
        let shooting = self.controls.shooting[self.slot];
        Ok(DeploymentInput {
            family: settings.family,
            position: actor.position,
            facing: words.body.contact.word_1a0 as i32,
            identity: [actor.entry.word_134, actor.entry.word_138],
            auxiliary: self.controls.targets[self.slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            fixed_power_percent: settings.shared_fixed_power_percent.unwrap_or(0),
            fuse_selector: i32::from(shooting.fuse),
            bounce_selector: i32::from(shooting.high_bounce),
        })
    }
    pub fn construct(&mut self, packet: [u32; 11]) -> Result<(), String> {
        let mut world = FactoryWorld {
            resources: self.resources,
            turn: self.turn,
            projectiles: self.projectiles,
            sequence: self.sequence,
            graves: self.graves,
            changes: self.changes,
            launches: self.launches,
        };
        world.dispatch(
            self.services,
            self.configuration,
            self.controls,
            self.journal,
            self.slot,
            packet,
        )
    }
    pub fn finish(&mut self) -> Result<(), String> {
        finish(self.services, self.controls, self.journal, self.slot)
    }
    ///Both wrappers borrow this SAME factory; the child distinguishes whether
    ///its caller has already executed45bee0. There is no second producer.
    pub fn airborne_drop(&mut self, direct: bool) -> Result<bool, String> {
        let settings = self.settings()?;
        //Bind the current human selection at this actual action boundary,
        //as the grounded adapter does. Do not require an earlier ground Fire.
        self.controls.animal_actor[self.slot].selected_168 = settings.family.physical_id();
        let mut world = FactoryWorld {
            resources: self.resources,
            turn: self.turn,
            projectiles: self.projectiles,
            sequence: self.sequence,
            graves: self.graves,
            changes: self.changes,
            launches: self.launches,
        };
        let mut context = NormalDropContext {
            services: self.services,
            configuration: self.configuration,
            controls: self.controls,
            journal: self.journal,
            world: &mut world,
        };
        if direct {
            placed_explosives::normal_deploy_class2(&mut context, self.slot, settings)
        } else {
            placed_explosives::normal_airborne_drop(&mut context, self.slot, settings)
        }
    }
}

pub(super) struct FactoryWorld<'a> {
    resources: &'a PreparedMatchResources,
    turn: &'a mut TurnState,
    projectiles: &'a mut ProjectilePool,
    sequence: &'a mut u64,
    graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &'a mut terrain_changes::TerrainChanges,
    launches: &'a mut Vec<(usize, [u32; 11])>,
}
impl FactoryWorld<'_> {
    ///The common registry/terrain/turn owner is captured by this borrowed host,
    ///so dispatch can reach the actual factory without global state or a second
    ///registry. This method is only the existing synchronous423b70 consumer.
    pub(super) fn dispatch(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
        packet: [u32; 11],
    ) -> Result<(), String> {
        let index = controls.selected_weapons[slot];
        let weapon = configuration.weapons[index];
        let entry = services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        journal.flush(services).string_err()?;
        journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [entry.word_134, entry.word_138, weapon.id.value()],
                },
            )
            .string_err()?;
        controls.ammo_pending[slot] = true;
        let sequence = controls.animal_actor[slot];
        let terrain = self.changes.stage(self.resources)?;
        inventory_actions::record_team_firing_sequence(
            services,
            self.turn,
            self.resources,
            Some(&terrain.collision),
            slot,
            [sequence.uses_258 as i32, sequence.limit_25c],
            weapon.counts_attack(),
        )?;
        self.turn.record_weapon_retirement(
            weapon.fire_retreat_ms,
            self.turn.active.map(physical_slot) == Some(slot)
                && services
                    .actor(slot)
                    .string_err()?
                    .health()
                    .is_some_and(|health| health.current > 0),
        );
        let mask = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            &terrain.collision,
        )
        .string_err()?;
        launch_into(
            configuration,
            self.resources,
            services.actors(),
            self.projectiles,
            self.sequence,
            Some(mask),
            index,
            packet,
            journal,
        )?;
        self.launches.push((index, packet));
        let journal = std::cell::RefCell::new(journal);
        let resources = self.resources;
        let turn = &mut *self.turn;
        let graves = &mut *self.graves;
        homing::finish_constructors(
            configuration,
            resources,
            services,
            self.projectiles,
            self.sequence,
            self.changes,
            &mut |services, blast, rows, projectiles| {
                settle_registered_blast(
                    blast,
                    services,
                    resources,
                    rows,
                    controls,
                    turn,
                    graves,
                    &mut journal.borrow_mut(),
                    configuration,
                    projectiles,
                )
            },
            &mut |_, _, _, _, _, _| Err("A placed explosive cannot emit a Petrol root.".into()),
            &journal,
        )
    }
}

fn finish(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    controls: &mut MatchControls,
    journal: &mut request_journal::MatchRequestJournal,
    slot: usize,
) -> Result<(), String> {
    let old = controls.animal_actor[slot].selected_168;
    if old == 0 && !controls.ammo_pending[slot] {
        return Ok(());
    }
    journal.flush(services).string_err()?;
    let entry = services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    controls.animal_actor[slot].selected_168 = 0;
    controls.animal_actor[slot].uses_258 = 0;
    controls.animal_actor[slot].limit_25c = 0;
    services.set_match_herd_total(slot, 0).string_err()?;
    controls.finish_ammunition(slot);
    controls.shooting[slot].interrupt();
    journal
        .retain_detached(
            slot,
            MovementRequest {
                tag: 0x425,
                words: [entry.word_134, entry.word_138, old],
            },
        )
        .string_err()
}
///Common synchronous actor-word/command/factory receivers. The child owns
///the complete class2/drop algorithm and packet; ROOT only binds its existing
///actual actor storage, physical registry and accepted424/425 transaction.
pub(super) fn drop_words(
    ctx: &NormalDropContext<'_, '_, '_>,
    slot: usize,
) -> Result<Class2DropWords, String> {
    let cells = ctx.controls.animal_actor[slot];
    let weapon = ctx.configuration.weapons[ctx.controls.selected_weapons[slot]];
    let settings = weapon
        .placed
        .ok_or("The actual drop has no checked placed profile.")?;
    let descriptor = settings.family.discriminators();
    Ok(Class2DropWords {
        selected_168: cells.selected_168,
        input_260: cells.input_260,
        descriptor_64: descriptor[0],
        descriptor_68: descriptor[1],
        word_298: cells.quantity_298 as u32,
        aim_lock_23c: ctx.controls.rope[slot].word_23c as u32,
        charge_21c: ctx.controls.shooting[slot].charge,
        uses_258: cells.uses_258,
        word_264: cells.ordinal_264 as u32,
        word_268: cells.total_268 as u32,
    })
}
pub(super) fn publish_drop(
    ctx: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
    words: Class2DropWords,
) -> Result<(), String> {
    ctx.controls.rope[slot].word_23c = words.aim_lock_23c as i32;
    ctx.controls.shooting[slot].charge = words.charge_21c;
    let cells = &mut ctx.controls.animal_actor[slot];
    cells.uses_258 = words.uses_258;
    cells.ordinal_264 = words.word_264 as i32;
    cells.total_268 = words.word_268 as i32;
    Ok(())
}
pub(super) fn stop_drop(
    ctx: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.controls.firearm_loop[slot] = false;
    Ok(())
}
pub(super) fn repeat_drop(
    ctx: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
    selected: u32,
    count: u32,
) -> Result<(), String> {
    let cells = &mut ctx.controls.animal_actor[slot];
    cells.retained_2a8 = selected;
    cells.next_29c = 2;
    cells.delay_2a4 = 500;
    ctx.services
        .set_match_herd_total(slot, count as i32)
        .string_err()
}
pub(super) fn finish_drop(
    ctx: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
) -> Result<(), String> {
    finish(ctx.services, ctx.controls, ctx.journal, slot)
}
