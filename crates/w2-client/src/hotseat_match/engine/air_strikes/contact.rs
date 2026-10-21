//! Ordinary strike mode3 contact, using the existing sweep and base response.
use super::OrdinaryStrikePayload;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::{
    BallisticBody, ContactBody, ProjectileContactEffect, ProjectileContacts,
};
use w2_sim::worm_movement::MovementMatchServices;

pub(in crate::hotseat_match::engine) enum StrikeContactEvent {
    Cue([u32; 4]),
    ///Immediate45cfa0(type1,x,y,impulse,power,final0), after shared414600.
    Blast {
        position: GroundPosition,
        impulse_percent: i32,
        power: i32,
    },
}

pub(in crate::hotseat_match::engine) struct NormalStrikeContact<'a, 'session, C, F> {
    pub body: &'a mut BallisticBody,
    pub contacts: &'a mut C,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub emit: F,
}

impl<'session, C, F> NormalStrikeContact<'_, 'session, C, F>
where
    C: ProjectileContacts<Error = String>,
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        &mut C,
        StrikeContactEvent,
    ) -> Result<(), String>,
{
    ///Shared4363a0 mode3 continuation, needed by physical40's five bouncing
    ///contacts.36/44 use59NormalDonkeyContact;39 uses57after_base_contact.
    pub fn contact(
        &mut self,
        settings: OrdinaryStrikePayload,
        hit: ContactBody,
        edge: u32,
    ) -> Result<bool, String> {
        if self.body.profile.impact_detonation_mask & 1_u32.wrapping_shl(u32::from(hit.category))
            != 0
        {
            self.body.impact_velocity = self.body.velocity;
            self.body.enabled = false;
            self.body.detonation_requested = true;
            return Ok(false);
        }
        if let Some(contact) = &mut self.body.contact {
            match self.services.with_random(|random| {
                Ok::<_, String>(contact.contact(self.body.velocity, edge, random))
            })? {
                ProjectileContactEffect::Continue(velocity) => self.body.velocity = velocity,
                ProjectileContactEffect::Detonate => {
                    self.body.enabled = false;
                    self.body.detonation_requested = true;
                    return Ok(false);
                }
            }
        }
        if settings.contact_cue != 0 {
            let velocity = self.body.velocity;
            let gain = velocity
                .x
                .wrapping_abs()
                .wrapping_add(velocity.y.wrapping_abs())
                / 5;
            (self.emit)(
                self.services,
                self.contacts,
                StrikeContactEvent::Cue([settings.contact_cue, 0x10000, gain as u32, 0]),
            )?;
        }
        self.body.base_contact(hit, edge, self.contacts);
        if settings.contact_power != 0
            && settings
                .contact
                .is_some_and(|p| p.edge_mask & 1_u32.wrapping_shl(edge) != 0)
        {
            let power = self.services.with_random(|random| {
                Ok::<_, String>(
                    random.percentage_variation(settings.contact_power, settings.contact_variation),
                )
            })?;
            (self.emit)(
                self.services,
                self.contacts,
                StrikeContactEvent::Blast {
                    position: self.body.position,
                    impulse_percent: settings.contact_impulse,
                    power,
                },
            )?;
        }
        Ok(true)
    }
}
