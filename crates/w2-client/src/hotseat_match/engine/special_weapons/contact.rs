use super::SpecialStrikePayload;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    hotseat_match::{BallisticBody, ContactBody, ProjectileContactEffect, ProjectileContacts},
    special_weapons::DonkeyContactBlast,
    worm_movement::MovementMatchServices,
};

///Original virtual48 four-word positional cue or immediate45cfa0 blast. The
///common callback uses the existing source identity and ordered request journal.
pub(in crate::hotseat_match::engine) enum DonkeyContactEvent {
    Cue([u32; 4]),
    Blast(DonkeyContactBlast),
}

///Borrow the actual sweep and staged world. Callback mutations refresh these
///same contacts before returning to the next query; no late blast is admitted.
pub(in crate::hotseat_match::engine) struct NormalDonkeyContact<'a, 'session, C, F> {
    pub body: &'a mut BallisticBody,
    pub contacts: &'a mut C,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub emit: F,
}

impl<'session, C, F> NormalDonkeyContact<'_, 'session, C, F>
where
    C: ProjectileContacts<Error = String>,
    F: FnMut(
        &mut MovementMatchServices<'session, MATCH_WORMS>,
        &mut C,
        DonkeyContactEvent,
    ) -> Result<(), String>,
{
    ///Installed mode3 contact adapter at4363a0. The existing kernel owns
    ///reversal/countdown; shared414600 owns the physical base response. The
    ///family owns cue-before-base and blast-after-base, at this same visit.
    pub fn contact(
        &mut self,
        settings: SpecialStrikePayload,
        hit: ContactBody,
        edge: u32,
    ) -> Result<bool, String> {
        self.contact_profile(settings.contact_cue, settings.contact_blast, hit, edge)
    }

    ///The shared4363a0 continuation also serves38. Its initialized
    ///contact prefix/cue is not a Donkey identity or an extra contact blast.
    pub(super) fn contact_profile(
        &mut self,
        cue: u32,
        blast: Option<w2_sim::special_weapons::DonkeyContactProfile>,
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
            let result = self.services.with_random(|random| {
                Ok::<_, String>(contact.contact(self.body.velocity, edge, random))
            })?;
            match result {
                ProjectileContactEffect::Continue(velocity) => self.body.velocity = velocity,
                ProjectileContactEffect::Detonate => {
                    //Exhausted374 returns before cue, base response and blast.
                    self.body.enabled = false;
                    self.body.detonation_requested = true;
                    return Ok(false);
                }
            }
        }
        if cue != 0 {
            let velocity = self.body.velocity;
            //436537..55b: wrapping absolute values and sum, then signed/5.
            let gain = velocity
                .x
                .wrapping_abs()
                .wrapping_add(velocity.y.wrapping_abs())
                / 5;
            (self.emit)(
                self.services,
                self.contacts,
                DonkeyContactEvent::Cue([cue, 0x10000, gain as u32, 0]),
            )?;
        }
        self.body.base_contact(hit, edge, self.contacts);
        if let Some(profile) = blast {
            let blast = self.services.with_random(|random| {
                Ok::<_, String>(profile.after_base_contact(edge, self.body.position, random))
            })?;
            if let Some(blast) = blast {
                (self.emit)(
                    self.services,
                    self.contacts,
                    DonkeyContactEvent::Blast(blast),
                )?;
            }
        }
        Ok(true)
    }
}
