//! Immediate attached Drill/Girder/Nuclear consumers of the shared4232d0.
//! Every capability borrows the enclosing normal transaction's existing owner.
use super::super::{environment_rules, melee_host::NormalMeleeContext, terrain_tools};
use crate::StringErr;
use w2_sim::{
    environment_rules::EnvironmentRules,
    launch_record::{LaunchRecordInput, launch_record_words},
    mobility_tools::{AttachedToolCell, AttachedToolHost, AttachedToolOutcome, use_attached_tool},
    motion_step::MotionVelocity,
    ninja_rope::AttachedFireWords,
    terrain_tools::{GirderPlacement, TerrainToolId},
    worm_movement::MovementRequest,
};

pub(in crate::hotseat_match::engine) struct AttachedToolEnvironment<'a> {
    pub rules: &'a mut EnvironmentRules,
    pub controller: &'a mut environment_rules::EnvironmentController,
    pub action_pending: &'a mut u32,
    pub marker: &'a mut [u32; 5],
}
impl AttachedToolEnvironment<'_> {
    pub fn reborrow(&mut self) -> AttachedToolEnvironment<'_> {
        AttachedToolEnvironment {
            rules: self.rules,
            controller: self.controller,
            action_pending: self.action_pending,
            marker: self.marker,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::hotseat_match::engine) enum AttachedUseSource {
    Rope,
    Mobility,
}

struct World<'a, 'session> {
    terrain: terrain_tools::NormalTerrainToolContext<'a, 'session>,
    launches: &'a mut Vec<(usize, [u32; 11])>,
    environment: Option<AttachedToolEnvironment<'a>>,
    source: AttachedUseSource,
    slot: usize,
    placement: Option<GirderPlacement>,
}

impl World<'_, '_> {
    fn uses(&self) -> i32 {
        match self.source {
            AttachedUseSource::Rope => {
                self.terrain.controls.animal_actor[self.slot].uses_258 as i32
            }
            AttachedUseSource::Mobility => self.terrain.controls.mobility[self.slot].uses_258,
        }
    }
    fn set_uses(&mut self, value: i32) {
        match self.source {
            AttachedUseSource::Rope => {
                self.terrain.controls.animal_actor[self.slot].uses_258 = value as u32
            }
            AttachedUseSource::Mobility => {
                self.terrain.controls.mobility[self.slot].uses_258 = value
            }
        }
    }
}

impl AttachedToolHost for World<'_, '_> {
    type Error = String;
    type Packet = [u32; 11];

    fn words(&self) -> Result<AttachedFireWords, String> {
        let controls = &self.terrain.common.controls;
        let selected = controls.selected_weapons[self.slot];
        let weapon = self.terrain.configuration.weapons[selected];
        let cells = controls.animal_actor[self.slot];
        Ok(AttachedFireWords {
            selected_168: cells.selected_168,
            input_260: cells.input_260,
            discriminators: self.terrain.configuration.weapon_discriminators[weapon.id.index()],
            uses_258: self.uses() as u32,
            aim_lock_23c: controls.rope[self.slot].word_23c as u32,
            charge_21c: controls.shooting[self.slot].charge,
            word_264: cells.ordinal_264 as u32,
            word_268: cells.total_268 as u32,
        })
    }
    fn store(&mut self, field: AttachedToolCell, value: u32) -> Result<(), String> {
        let slot = self.slot;
        match field {
            AttachedToolCell::AimLock23c => {
                self.terrain.controls.rope[slot].word_23c = value as i32
            }
            AttachedToolCell::Charge21c => {
                self.terrain.controls.shooting[slot].charge = value as i32
            }
            AttachedToolCell::Uses258 => self.set_uses(value as i32),
            AttachedToolCell::Ordinal264 => {
                self.terrain.controls.animal_actor[slot].ordinal_264 = value as i32
            }
            AttachedToolCell::Total268 => {
                self.terrain.controls.animal_actor[slot].total_268 = value as i32
            }
        }
        Ok(())
    }
    fn cue(&mut self, cue: u32, kind: u32) -> Result<(), String> {
        self.terrain
            .common
            .services
            .emit_match_effect_kind(self.slot, cue, kind)
            .string_err()?;
        self.terrain
            .common
            .journal
            .flush(self.terrain.common.services)
            .string_err()
    }
    fn mode(&mut self) -> Result<u32, String> {
        Ok(self
            .terrain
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
    fn packet_424090(&mut self) -> Result<[u32; 11], String> {
        let words = self.words()?;
        let actor = self.terrain.services.actor(self.slot).string_err()?;
        let entry = actor.words().body.contact.landing.entry;
        let shooting = self.terrain.controls.shooting[self.slot];
        //Recovered424090 class4/7/15/16 returns exactly0/0, without a draw.
        Ok(launch_record_words(LaunchRecordInput {
            position: actor.words().body.contact.landing.position,
            velocity: MotionVelocity { x: 0, y: 0 },
            descriptor_class: words.discriminators[0],
            descriptor_kind: words.discriminators[1],
            descriptor_subtype: words.discriminators[2],
            actor_21c: words.charge_21c,
            identity: [entry.word_134, entry.word_138],
            auxiliary: self.terrain.controls.targets[self.slot]
                .map_or([0; 2], |target| target.packet_words()),
            selector_294: i32::from(shooting.high_bounce),
            selector_290: i32::from(shooting.fuse),
        }))
    }
    fn dispatch_423b70(&mut self, packet: [u32; 11]) -> Result<(), String> {
        let slot = self.slot;
        let index = self.terrain.controls.selected_weapons[slot];
        let weapon = self.terrain.configuration.weapons[index];
        let uses = self.uses();
        self.terrain
            .common
            .journal
            .flush(self.terrain.common.services)
            .string_err()?;
        self.terrain
            .journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [packet[0], packet[1], weapon.id.value()],
                },
            )
            .string_err()?;
        self.launches.push((index, packet));
        if let Some(prepared) = weapon.terrain_tool {
            return self
                .terrain
                .fire_attached_tool(slot, prepared, uses, self.placement);
        }
        if weapon.id.value() != 47 {
            return Err("The attached tool has no checked direct factory.".into());
        }
        let environment = self
            .environment
            .as_mut()
            .ok_or("The actual environment owner was not lent to the attached Nuclear factory.")?;
        let common = &mut self.terrain.common;
        let limit = common.controls.animal_actor[slot].limit_25c;
        let mut finished = false;
        let mut receiver = environment_rules::NormalNuclearContext {
            settings: common.configuration.nuclear,
            configuration: common.configuration,
            resources: common.resources,
            controls: common.controls,
            turn: common.turn,
            rules: environment.rules,
            controller: environment.controller,
            action_pending: environment.action_pending,
            marker: environment.marker,
            journal: common.journal,
            finished: &mut finished,
        };
        receiver.fire_factory(common.services, slot, uses, limit)
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        let slot = self.slot;
        self.terrain
            .common
            .journal
            .flush(self.terrain.common.services)
            .string_err()?;
        let entry = self
            .terrain
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        let old = self.terrain.controls.animal_actor[slot].selected_168;
        self.set_uses(0);
        let cells = &mut self.terrain.controls.animal_actor[slot];
        cells.uses_258 = 0;
        cells.limit_25c = 0;
        cells.selected_168 = 0;
        self.terrain
            .common
            .services
            .set_match_herd_total(slot, 0)
            .string_err()?;
        self.terrain
            .journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x425,
                    words: [entry.word_134, entry.word_138, old],
                },
            )
            .string_err()?;
        self.terrain.controls.finish_ammunition(slot);
        self.terrain
            .common
            .journal
            .flush(self.terrain.common.services)
            .string_err()
    }
}

pub(in crate::hotseat_match::engine) fn normal_attached_foreign_tool<'a, 'session>(
    common: NormalMeleeContext<'a, 'session>,
    launches: &'a mut Vec<(usize, [u32; 11])>,
    source: AttachedUseSource,
    environment: Option<AttachedToolEnvironment<'a>>,
    slot: usize,
) -> Result<bool, String> {
    let selected = common.controls.selected_weapons[slot];
    let weapon = common.configuration.weapons[selected];
    if !matches!(weapon.id.value(), 26 | 27 | 47) {
        return Err("The attached foreign tool requires Drill, Girder or Nuclear.".into());
    }
    let mut world = World {
        terrain: terrain_tools::NormalTerrainToolContext::new(common),
        launches,
        source,
        environment,
        slot,
        placement: None,
    };
    if weapon
        .terrain_tool
        .is_some_and(|profile| profile.behavior.id() == TerrainToolId::Girder)
    {
        world.placement = world.terrain.admit_attached_girder(slot)?;
        if world.placement.is_none() {
            return Ok(false);
        }
    }
    let outcome = use_attached_tool(&mut world)?;
    world
        .terrain
        .common
        .journal
        .flush(world.terrain.common.services)
        .string_err()?;
    Ok(matches!(outcome, AttachedToolOutcome::Dispatched { .. }))
}
