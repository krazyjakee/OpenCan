use super::super::bindings::{MobilityCoefficient, NormalMobilityEntry};
use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    mobility_tools::{MobilityView, MobilityWorld},
    motion_step::MotionVelocity,
};

impl MobilityWorld for NormalMobilityContext<'_, '_> {
    type Error = String;

    fn view(&self, slot: usize) -> Result<MobilityView, String> {
        self.check_slot(slot)?;
        let words = self.services.actor(slot).string_err()?.words();
        let auxiliary = installed::auxiliary(self, slot)?;
        Ok(MobilityView {
            position: words.body.contact.landing.position,
            mask_7c: words.body.word_7c,
            word_13c: words.control.word_13c,
            word_140: auxiliary.word_140,
            word_168: auxiliary.word_168,
            word_198: auxiliary.word_198,
            facing_1a0: words.body.contact.word_1a0 as i32,
            angle_104: auxiliary.angle_104,
            mode_8c: words.body.contact.landing.entry.word_8c,
        })
    }

    fn waterline(&self) -> i32 {
        self.services.environment().waterline
    }
    fn collision_mask(&mut self, slot: usize, value: u32) -> Result<(), String> {
        installed::mask(self, slot, value)
    }
    fn try_position(&mut self, slot: usize, target: GroundPosition) -> Result<bool, String> {
        installed::position(self, slot, target)
    }
    fn attach_c8(&mut self, slot: usize, target: GroundPosition) -> Result<bool, String> {
        super::super::normal_attach_c8(self, slot, target)
    }
    fn value_d0(&self, slot: usize) -> Result<i32, String> {
        super::super::normal_value_d0(self, slot)
    }
    fn update_d4(&mut self, slot: usize, target: i32) -> Result<bool, String> {
        super::super::normal_update_d4(self, slot, target)
    }
    fn provider_phase(&mut self, slot: usize, phase: i32) -> Result<(), String> {
        self.services
            .set_match_phase(slot, phase as u32)
            .string_err()
    }
    fn coefficient_a8(&mut self, slot: usize, value: i32) -> Result<(), String> {
        installed::coefficient(self, slot, MobilityCoefficient::VirtualA8, value)
    }
    fn enter(&mut self, slot: usize, mode: u32) -> Result<(), String> {
        self.check_slot(slot)?;
        //The common4194f0 primitive applies the pure mode_coefficients common
        //plan and this exact entry-body plan at their actual boundaries.
        let resources: &[u32] = match mode {
            0x6f => &[0x13e],
            0x72 => &[0x17],
            0x79 => &[0x15],
            0x7a => &[0x76, 0x77],
            _ => &[],
        };
        let poses = resources
            .iter()
            .map(|resource| self.resources.pose(*resource, 0))
            .collect::<Result<Vec<_>, _>>()?;
        self.flush()?;
        if mode == 0x6f {
            self.action_mut().teleport.clock_180 = 0;
        }
        installed::enter(
            self,
            slot,
            &NormalMobilityEntry {
                mode,
                clear: !poses.is_empty(),
                poses: &poses,
                roster_before_provider: (mode == 0x6f).then_some(1),
                coefficient_a8_after_provider: (mode == 0x79).then_some(0x75c2),
            },
        )?;
        match mode {
            0x6f => {
                self.action_mut().phase = MobilityPhase::Teleporting;
                MobilityWorld::actor_update(self, slot)?;
            }
            0x79 => {
                self.action_mut().phase = MobilityPhase::Bungee;
            }
            0x7a => self.action_mut().phase = MobilityPhase::Parachute,
            _ => {}
        }
        self.flush()
    }
    fn bank_voice(&mut self, slot: usize, cue: u32) -> Result<(), String> {
        self.services
            .emit_match_queued_cue(slot, cue, 3, true)
            .string_err()?;
        self.flush()
    }
    fn finish_tool_use(&mut self, slot: usize) -> Result<(), String> {
        self.check_slot(slot)?;
        {
            let action = self.action_mut();
            action.uses_258 = action.uses_258.wrapping_add(1);
        }
        //424090's complete kind4/subkind6/10/12 branches produce exactly0/0
        //without a random draw. Keep the actual11word launch receipt source.
        self.record_packet(slot)?;
        self.record_retirement(slot, self.settings.retreat_ms)?;
        self.controls.ammo_pending[slot] = true;
        //425060 common finalization calls virtual64(1), even for6/12.
        installed::enabled_64(self, slot, 1)?;
        installed::reset(self, slot)?;
        self.action_mut().uses_258 = 0;
        self.controls.finish_ammunition(slot);
        self.flush()
    }
    fn clear_teleport_slope(&mut self, slot: usize) -> Result<(), String> {
        installed::clear_slope(self, slot)
    }
    fn actor_update(&mut self, slot: usize) -> Result<(), String> {
        //418a80 is a presentation observation. The renderer already borrows
        //this actual actor; do not reset input, draw RNG or create a pose copy.
        self.services.actor(slot).string_err()?;
        Ok(())
    }
    fn rest_1d4(&self, slot: usize) -> Result<i32, String> {
        self.check_slot(slot)?;
        Ok(self.action().bungee.rest_1d4)
    }
    fn set_rest_1d4(&mut self, slot: usize, value: i32) -> Result<(), String> {
        self.check_slot(slot)?;
        self.action_mut().bungee.rest_1d4 = value;
        Ok(())
    }
    fn spring_1d8(&self, slot: usize) -> Result<i32, String> {
        self.check_slot(slot)?;
        Ok(self.action().bungee.spring_1d8)
    }
    fn set_spring_1d8(&mut self, slot: usize, value: i32) -> Result<(), String> {
        self.check_slot(slot)?;
        self.action_mut().bungee.spring_1d8 = value;
        Ok(())
    }
    fn clock_180(&self, slot: usize) -> Result<i32, String> {
        self.check_slot(slot)?;
        Ok(self.action().teleport.clock_180)
    }
    fn set_clock_180(&mut self, slot: usize, value: i32) -> Result<(), String> {
        self.check_slot(slot)?;
        self.action_mut().teleport.clock_180 = value;
        Ok(())
    }
    fn input_gate_9d3a(&self, slot: usize) -> Result<u8, String> {
        Ok(self
            .services
            .control_context(slot)
            .string_err()?
            .input_gate_9d3a)
    }
    fn override_ec(&mut self, slot: usize) -> Result<u32, String> {
        installed::override_ec(self, slot)
    }
    fn fall_damage_byte(&self) -> u8 {
        self.configuration.fall_damage_percent
    }
    fn fall_context_154(&mut self, slot: usize, value: u32) -> Result<(), String> {
        self.services
            .set_match_fall_context(slot, value)
            .string_err()
    }
    fn detach_impulse_114(&mut self, slot: usize, impulse: MotionVelocity) -> Result<(), String> {
        self.services
            .add_match_impulse(slot, impulse)
            .string_err()?;
        Ok(())
    }
}

impl NormalMobilityContext<'_, '_> {
    pub(super) fn record_packet(&mut self, slot: usize) -> Result<(), String> {
        let packet = self.packet(slot)?;
        self.record_exact_packet(slot, self.settings.id, packet)
    }

    pub(super) fn record_exact_packet(
        &mut self,
        slot: usize,
        id: MobilityId,
        packet: [u32; 11],
    ) -> Result<(), String> {
        let weapon = self.controls.selected_weapons[slot];
        if self.configuration.weapons[weapon].id.value() != id.raw() {
            return Err(
                "The mobility launch receipt has a different selected descriptor.".to_owned(),
            );
        }
        self.journal.flush(self.services).string_err()?;
        self.journal
            .retain_detached(
                slot,
                w2_sim::worm_movement::MovementRequest {
                    tag: 0x424,
                    words: [packet[0], packet[1], id.raw()],
                },
            )
            .string_err()?;
        self.launches.push((weapon, packet));
        Ok(())
    }

    pub(super) fn packet(&self, slot: usize) -> Result<[u32; 11], String> {
        self.packet_for(slot, self.settings)
    }

    pub(super) fn packet_for(
        &self,
        slot: usize,
        settings: MobilitySettings,
    ) -> Result<[u32; 11], String> {
        use w2_sim::{
            launch_record::{LaunchRecordInput, launch_record_words},
            motion_step::MotionVelocity,
        };
        let actor = self.services.actor(slot).string_err()?;
        let entry = actor.words().body.contact.landing.entry;
        let shooting = self.controls.shooting[slot];
        let [kind, subkind] = settings.id.factory_kind();
        Ok(launch_record_words(LaunchRecordInput {
            position: actor.words().body.contact.landing.position,
            velocity: MotionVelocity { x: 0, y: 0 },
            descriptor_class: kind,
            descriptor_kind: subkind,
            descriptor_subtype: settings.parameter_6c,
            actor_21c: shooting.charge,
            identity: [entry.word_134, entry.word_138],
            auxiliary: self.controls.targets[slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            selector_294: i32::from(shooting.high_bounce),
            selector_290: i32::from(shooting.fuse),
        }))
    }

    ///The one actual4/10 factory, shared by before completion and the direct
    ///attached producer. Packet production has already happened at its source
    ///boundary; never build another packet, enter69 or finish stock early.
    pub(super) fn dispatch_teleport_packet(
        &mut self,
        slot: usize,
        settings: MobilitySettings,
        packet: [u32; 11],
    ) -> Result<(), String> {
        self.record_exact_packet(slot, MobilityId::Teleport, packet)?;
        self.record_retirement(slot, settings.retreat_ms)?;
        //423b70 class4/subtype10 (423f3f), after its411fb0 packet: queued
        //Teleport23 at priority3 with unity words, before the mode entry.
        self.services
            .emit_match_effect_kind(slot, 0x23, 3)
            .string_err()?;
        self.flush()?;
        self.controls.ammo_pending[slot] = true;
        MobilityWorld::enter(self, slot, 0x6f)?;
        installed::enabled_64(self, slot, 1)
    }
}
