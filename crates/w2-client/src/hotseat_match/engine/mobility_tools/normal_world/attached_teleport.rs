use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::{
    mobility_tools::{
        AttachedTeleportCell, AttachedTeleportHost, AttachedTeleportOutcome, use_attached_teleport,
    },
    ninja_rope::AttachedFireWords,
};

struct World<'a, 'b, 'session> {
    context: &'a mut NormalMobilityContext<'b, 'session>,
    slot: usize,
    ///The selected32 descriptor, which may differ from the running Bungee or
    ///Parachute settings in the enclosing context. No second retained owner.
    selected: MobilitySettings,
}

impl AttachedTeleportHost for World<'_, '_, '_> {
    type Error = String;
    type Packet = [u32; 11];

    fn words(&self) -> Result<AttachedFireWords, String> {
        let mut words = installed::words(self.context, self.slot)?;
        //Same family action counter used by normal before/use. All other raw
        //selection/input/descriptor fields come from the current common owner.
        words.uses_258 = self.context.action().uses_258 as u32;
        Ok(words)
    }
    fn store(&mut self, cell: AttachedTeleportCell, value: u32) -> Result<(), String> {
        match cell {
            AttachedTeleportCell::Charge21c => {
                self.context.controls.shooting[self.slot].charge = value as i32
            }
            AttachedTeleportCell::Uses258 => self.context.action_mut().uses_258 = value as i32,
            _ => installed::store(self.context, self.slot, cell, value)?,
        }
        Ok(())
    }
    fn cue(&mut self, cue: u32, kind: u32) -> Result<(), String> {
        self.context
            .services
            .emit_match_effect_kind(self.slot, cue, kind)
            .string_err()?;
        self.context.flush()
    }
    fn mode(&mut self) -> Result<u32, String> {
        Ok(self
            .context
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
        let target = self.context.controls.targets[self.slot]
            .ok_or("Choose a world destination before using the attached Teleport.")?;
        if super::super::super::target_cursor::checked_teleport_target(
            self.context.resources,
            target.point(),
        ) != Some(target)
        {
            return Err("The attached Teleport target is outside the prepared world.".to_owned());
        }
        self.context.packet_for(self.slot, self.selected)
    }
    fn dispatch_423b70(&mut self, packet: [u32; 11]) -> Result<(), String> {
        self.context
            .dispatch_teleport_packet(self.slot, self.selected, packet)
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        installed::reset(self.context, self.slot)?;
        self.context.action_mut().uses_258 = 0;
        self.context.controls.finish_ammunition(self.slot);
        self.context.flush()
    }
}

///DIRECT4232d0 for selected32, AFTER60's one45bee0 stop. The installed tool callback
///passes the selected descriptor, not the old running30/31 descriptor. This
///does not call grounded begin_teleport, append135/138 or force a detach.
pub(in crate::hotseat_match::engine) fn normal_attached_teleport(
    context: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    selected: MobilitySettings,
) -> Result<AttachedTeleportOutcome, String> {
    context.check_slot(slot)?;
    if selected.id != MobilityId::Teleport {
        return Err(
            "The attached Teleport producer requires the selected32 descriptor.".to_owned(),
        );
    }
    let weapon = context.controls.selected_weapons[slot];
    if context.configuration.weapons[weapon].id.value() != selected.id.raw() {
        return Err(
            "The attached Teleport descriptor does not match the selected physical weapon."
                .to_owned(),
        );
    }
    let result = use_attached_teleport(&mut World {
        context,
        slot,
        selected,
    })?;
    context.flush()?;
    Ok(result)
}
