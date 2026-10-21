use super::super::placed_actor::{
    FactoryWorld, drop_words, finish_drop, publish_drop, repeat_drop, stop_drop,
};
use super::super::{CheckedHotseatSetup, MatchControls, request_journal::MatchRequestJournal};
use super::{PlacedFamily, PlacedSettings};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    placed_explosives::{
        Class2DropHost, Class2DropWords, DeploymentInput, deploy_class2, drop_class2,
    },
    worm_movement::MovementMatchServices,
};

pub(in crate::hotseat_match::engine) struct NormalDropContext<'a, 'session, 'world> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub journal: &'a mut MatchRequestJournal,
    pub world: &'a mut FactoryWorld<'world>,
}

struct Host<'a, 'b, 'session, 'world> {
    context: &'a mut NormalDropContext<'b, 'session, 'world>,
    slot: usize,
    fixed_power_percent: i32,
}
impl Class2DropHost for Host<'_, '_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<Class2DropWords, String> {
        drop_words(self.context, self.slot)
    }
    fn stop_sound(&mut self) -> Result<(), String> {
        stop_drop(self.context, self.slot)
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), String> {
        publish_drop(self.context, self.slot, words)
    }
    fn deployment_input(&self, family: PlacedFamily) -> Result<DeploymentInput, String> {
        let words = self.context.services.actor(self.slot).string_err()?.words();
        let actor = words.body.contact.landing;
        let shooting = self.context.controls.shooting[self.slot];
        Ok(DeploymentInput {
            family,
            position: actor.position,
            facing: words.body.contact.word_1a0 as i32,
            identity: [actor.entry.word_134, actor.entry.word_138],
            auxiliary: self.context.controls.targets[self.slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            fixed_power_percent: self.fixed_power_percent,
            fuse_selector: i32::from(shooting.fuse),
            bounce_selector: i32::from(shooting.high_bounce),
        })
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), String> {
        self.context
            .journal
            .flush(self.context.services)
            .string_err()?;
        self.context.world.dispatch(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
            packet,
        )?;
        self.context
            .journal
            .flush(self.context.services)
            .string_err()
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), String> {
        repeat_drop(self.context, self.slot, selected, count)
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        finish_drop(self.context, self.slot)
    }
}

///Called from the actual422d30/422ef0 actor input owner, not a later task queue.
///Rope/drop admission remains the caller's real actor state; all423190 guards
///and post-dispatch rereads are performed by the child against borrowed words.
pub(in crate::hotseat_match::engine) fn normal_airborne_drop(
    context: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
    settings: PlacedSettings,
) -> Result<bool, String> {
    normal_drop(context, slot, settings, true)
}

///Direct423190 consumer for the shared60 attached adapter AFTER its45bee0.
///Uses the same actual actor, checked family, live factory and outer owner.
pub(in crate::hotseat_match::engine) fn normal_deploy_class2(
    context: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
    settings: PlacedSettings,
) -> Result<bool, String> {
    normal_drop(context, slot, settings, false)
}

fn normal_drop(
    context: &mut NormalDropContext<'_, '_, '_>,
    slot: usize,
    settings: PlacedSettings,
    stop: bool,
) -> Result<bool, String> {
    let selected = *context
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The deployment actor is unavailable.")?;
    let weapon = context
        .configuration
        .weapons
        .get(selected)
        .ok_or("The selected deployment is unavailable.")?;
    if weapon.id.value() != settings.family.physical_id() {
        return Err("The deployment profile does not match the actual selected weapon.".to_owned());
    }
    if settings.family == PlacedFamily::HolyGrenade {
        return Ok(false);
    }
    let fixed = settings.shared_fixed_power_percent.unwrap_or(0);
    let mut host = Host {
        context,
        slot,
        fixed_power_percent: fixed,
    };
    if stop {
        drop_class2(&mut host, settings.family, fixed)
    } else {
        deploy_class2(&mut host, settings.family, fixed)
    }
}
