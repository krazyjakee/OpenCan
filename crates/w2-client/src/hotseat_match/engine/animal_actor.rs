//! Actual actor/service binding consumed by the owned57 class2 adapter.
//! No alternate actor, launch queue, health, RNG or projectile registry.
use super::animals::AnimalSettings;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::animal_weapons::{
    AnimalHerdWords, AnimalLaunchAdmission, AnimalLaunchInput, herd_member_debits_stock,
};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::MovementMatchServices;

pub(super) struct NormalAnimalActorContext<'a, 'session> {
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
impl NormalAnimalActorContext<'_, '_> {
    pub fn settings(&self) -> Result<AnimalSettings, String> {
        self.configuration.weapons[self.controls.selected_weapons[self.slot]]
            .animal
            .ok_or_else(|| "The selected actor has no checked animal profile.".to_owned())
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
    pub fn pose(
        &self,
        resource: u32,
        phase: u32,
    ) -> Result<w2_sim::provider_phase::ProviderPhaseEntry, String> {
        self.resources.pose(resource, phase)
    }
}
impl NormalAnimalActorContext<'_, '_> {
    ///Actual168 after synchronous constructor callbacks; zero means cleared.
    pub(super) fn selected_weapon(&self) -> u32 {
        self.controls.animal_actor[self.slot].selected_168
    }
    /// Actual selected quantity298, admitted by the ordinary controls owner.
    pub(super) fn selected_quantity(&self) -> i32 {
        self.controls.animal_actor[self.slot].quantity_298
    }
    /// Read/write actual2a0/29c/2a4; no adapter-owned duplicate countdown.
    pub(super) fn herd(&self) -> AnimalHerdWords {
        let cells = self.controls.animal_actor[self.slot];
        AnimalHerdWords {
            total: self
                .services
                .actor(self.slot)
                .expect("current physical actor")
                .words()
                .body
                .contact
                .landing
                .entry
                .word_2a0 as i32,
            next_ordinal: cells.next_29c,
            delay_ms: cells.delay_2a4,
        }
    }
    pub(super) fn set_herd(&mut self, words: AnimalHerdWords) {
        self.services
            .set_match_herd_total(self.slot, words.total)
            .expect("current physical actor");
        let cells = &mut self.controls.animal_actor[self.slot];
        cells.next_29c = words.next_ordinal;
        cells.delay_2a4 = words.delay_ms;
    }
    ///Actual2a8 binding written by420830 after the first subkind1 launch.
    pub(super) fn retain_herd_weapon(&mut self, physical: u32) {
        self.controls.animal_actor[self.slot].retained_2a8 = physical;
    }
    /// Writes actual264/268/21c launch ordinal/total/charge words only.
    pub(super) fn set_current_launch(&mut self, launch: AnimalLaunchAdmission) {
        let cells = &mut self.controls.animal_actor[self.slot];
        cells.ordinal_264 = launch.ordinal;
        cells.total_268 = launch.quantity;
        self.controls.shooting[self.slot].charge = launch.charge;
    }
    /// Existing69/420580 transition and selected4238f0 provider. It must not
    /// take the class1 voice draw or enter a second shooting/actor loop.
    pub(super) fn enter_before_launch(&mut self) -> Result<(), String> {
        let index = self.controls.selected_weapons[self.slot];
        let physical = self.configuration.weapons[index].id.value();
        self.controls.animal_actor[self.slot].selected_168 = physical;
        self.set_phase(w2_sim::hotseat_match::ShotPhase::BeforeLaunch, 1);
        let resource = super::super::controls::animal_aim_resource(physical)
            .ok_or("The selected class2 provider is unavailable.")?;
        let phase = self.controls.shooting[self.slot].aim as u32;
        let pose = self.pose(resource, phase)?;
        self.enter(0x69, true, &[pose])
    }
    /// Read the same actor's current position/facing/packet identity/choices.
    pub(super) fn launch_input(&self) -> AnimalLaunchInput {
        let actor = self
            .services
            .actor(self.slot)
            .expect("current animal actor");
        let words = actor.words();
        let shooting = self.controls.shooting[self.slot];
        AnimalLaunchInput {
            id: self.settings().expect("checked animal profile").id,
            position: words.body.contact.landing.position,
            facing: words.body.contact.word_1a0 as i32,
            charge: shooting.charge,
            identity: [
                words.body.contact.landing.entry.word_134,
                words.body.contact.landing.entry.word_138,
            ],
            auxiliary: [0, 0],
            fuse_choice: i32::from(shooting.fuse),
            bounce_choice: i32::from(shooting.high_bounce),
        }
    }
    /// Same ordered registry constructor and synchronous failed-placement
    /// blast/removal. No queueing across the post-call ordinal reread.
    pub(super) fn construct(&mut self, packet: [u32; 11]) -> Result<(), String> {
        let index = self.controls.selected_weapons[self.slot];
        let terrain = self.changes.stage(self.resources)?;
        let mask = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            &terrain.collision,
        )
        .string_err()?;
        self.journal.flush(self.services).string_err()?;
        self.controls.ammo_pending[self.slot] = true;
        let entry = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        self.journal
            .retain_detached(
                self.slot,
                MovementRequest {
                    tag: 0x424,
                    words: [
                        entry.word_134,
                        entry.word_138,
                        self.configuration.weapons[index].id.value(),
                    ],
                },
            )
            .string_err()?;
        let eligible = self.turn.active.map(physical_slot) == Some(self.slot)
            && self
                .services
                .actor(self.slot)
                .string_err()?
                .health()
                .is_some_and(|health| health.current > 0);
        let sequence = self.controls.animal_actor[self.slot];
        //The same424's TEAM receiver: herd word6 (2a0!=0) with ordinal264>1
        //spends that member now; the final425 settles the pending word.
        if herd_member_debits_stock(entry.word_2a0, sequence.ordinal_264) {
            self.controls.debit_herd_member(self.slot);
        }
        inventory_actions::record_team_firing_sequence(
            self.services,
            self.turn,
            self.resources,
            Some(&terrain.collision),
            self.slot,
            [sequence.uses_258 as i32, sequence.limit_25c],
            self.configuration.weapons[index].counts_attack(),
        )?;
        self.turn
            .record_weapon_retirement(self.configuration.weapons[index].fire_retreat_ms, eligible);
        //423b70's class2 arm, after its424 and before the factory: no retained
        //herd (2a0) or the first herd ordinal (29c==1) queues Laugh1d, priority3.
        if entry.word_2a0 == 0 || self.controls.animal_actor[self.slot].next_29c == 1 {
            self.journal
                .retain_detached(
                    self.slot,
                    MovementRequest {
                        tag: 20,
                        words: [0x1d, 3, 1],
                    },
                )
                .string_err()?;
        }
        launch_into(
            self.configuration,
            self.resources,
            self.services.actors(),
            self.projectiles,
            self.sequence,
            Some(mask),
            index,
            packet,
            self.journal,
        )?;
        self.launches.push((index, packet));
        let journal = std::cell::RefCell::new(&mut *self.journal);
        let controls = &mut *self.controls;
        let turn = &mut *self.turn;
        let graves = &mut *self.graves;
        let resources = self.resources;
        let configuration = self.configuration;
        homing::finish_constructors(
            self.configuration,
            resources,
            self.services,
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
            &mut |_, _, _, _, _, _| {
                Err("An animal constructor cannot emit a Petrol root.".to_owned())
            },
            &journal,
        )
    }
    ///419480 completion: existing action/ammo/turn retirement owner.
    pub(super) fn finish_herd(&mut self) -> Result<(), String> {
        let old = self.controls.animal_actor[self.slot].selected_168;
        if old == 0 && !self.controls.ammo_pending[self.slot] {
            return Ok(());
        }
        self.journal.flush(self.services).string_err()?;
        let entry = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        //419480 snapshots identity+old168 before clearing the retained action.
        self.services
            .set_match_herd_total(self.slot, 0)
            .string_err()?;
        self.controls.animal_actor[self.slot].uses_258 = 0;
        self.controls.animal_actor[self.slot].limit_25c = 0;
        self.controls.animal_actor[self.slot].selected_168 = 0;
        self.controls.finish_ammunition(self.slot);
        self.set_phase(w2_sim::hotseat_match::ShotPhase::Aiming, 0);
        self.journal
            .retain_detached(
                self.slot,
                MovementRequest {
                    tag: 0x425,
                    words: [entry.word_134, entry.word_138, old],
                },
            )
            .string_err()
    }
}
