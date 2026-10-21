//! Actual423190 selected-class2 consumer through the shared single kernel.
//! Family construction stays in the existing checked synchronous factory.
use super::super::super::rope_host;
use super::*;
use crate::StringErr;
use w2_sim::{
    launch_record::{LaunchRecordInput, launch_record_words},
    placed_explosives::{Class2DropWords, CurrentClass2DropHost, deploy_current_class2},
};

struct World<'a, 'b, 'session, 'families> {
    context: &'a mut NormalRopeContext<'b, 'session, 'families>,
    slot: usize,
}
impl CurrentClass2DropHost for World<'_, '_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<Class2DropWords, String> {
        let words = rope_host::attached_words(self.context, self.slot)?;
        Ok(Class2DropWords {
            selected_168: words.selected_168,
            input_260: words.input_260,
            descriptor_64: words.discriminators[0],
            descriptor_68: words.discriminators[1],
            word_298: self.context.controls.animal_actor[self.slot].quantity_298 as u32,
            aim_lock_23c: words.aim_lock_23c,
            charge_21c: words.charge_21c,
            uses_258: words.uses_258,
            word_264: words.word_264,
            word_268: words.word_268,
        })
    }
    fn charge_parameters(&self) -> Result<(u32, i32), String> {
        let index = self.context.controls.selected_weapons[self.slot];
        let weapon = self.context.configuration.weapons[index];
        let descriptor = self.context.configuration.weapon_discriminators[weapon.id.index()];
        Ok((descriptor[2], weapon.fixed_power_percent))
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), String> {
        self.context.services.actor(self.slot).string_err()?;
        self.context.controls.rope[self.slot].word_23c = words.aim_lock_23c as i32;
        self.context.controls.shooting[self.slot].charge = words.charge_21c;
        let current = &mut self.context.controls.animal_actor[self.slot];
        current.ordinal_264 = words.word_264 as i32;
        current.total_268 = words.word_268 as i32;
        current.uses_258 = words.uses_258;
        Ok(())
    }
    fn packet_424090(&self) -> Result<[u32; 11], String> {
        let actor = self.context.services.actor(self.slot).string_err()?.words();
        let selected = self.context.controls.selected_weapons[self.slot];
        let weapon = self.context.configuration.weapons[selected];
        let descriptor = self.context.configuration.weapon_discriminators[weapon.id.index()];
        let angle = if (actor.body.contact.word_1a0 as i32) < 0 {
            0x13334
        } else {
            0xcccc
        };
        let mut direction = w2_sim::hotseat_match::phase_vector((angle / 2) as u16);
        direction.y = direction.y.wrapping_neg();
        let shooting = self.context.controls.shooting[self.slot];
        let entry = actor.body.contact.landing.entry;
        Ok(launch_record_words(LaunchRecordInput {
            position: actor.body.contact.landing.position,
            velocity: direction,
            descriptor_class: descriptor[0],
            descriptor_kind: descriptor[1],
            descriptor_subtype: descriptor[2],
            actor_21c: shooting.charge,
            identity: [entry.word_134, entry.word_138],
            auxiliary: self.context.controls.targets[self.slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            selector_294: i32::from(shooting.high_bounce),
            selector_290: i32::from(shooting.fuse),
        }))
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), String> {
        self.context.families.dispatch_packet(
            self.context.services,
            self.context.configuration,
            self.context.controls,
            self.context.journal,
            self.slot,
            packet,
        )
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), String> {
        let cells = &mut self.context.controls.animal_actor[self.slot];
        cells.retained_2a8 = selected;
        cells.next_29c = 2;
        cells.delay_2a4 = 500;
        self.context
            .services
            .set_match_herd_total(self.slot, count as i32)
            .string_err()
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        rope_host::reset(self.context, self.slot)
    }
}

pub(in crate::hotseat_match::engine) fn normal_deploy_current_class2(
    context: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<bool, String> {
    context.journal.flush(context.services).string_err()?;
    let result = deploy_current_class2(&mut World { context, slot })?;
    context.journal.flush(context.services).string_err()?;
    Ok(result)
}
