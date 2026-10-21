//!38 lends its actual shared body/sweep/journal to the same4363a0 kernel.
//!The initialized f8 cue79 is copied to its secondary descriptor; neither
//!profile has a contact blast. Fuse detonation still uses the normal owner.
use super::super::request_journal::MatchRequestJournal;
use super::{DonkeyContactEvent, NormalDonkeyContact};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    hotseat_match::{BallisticBody, ContactBody, ProjectileContacts},
    worm_movement::MovementMatchServices,
};

#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn ming_contact<C: ProjectileContacts<Error = String>>(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    body: &mut BallisticBody,
    contacts: &mut C,
    journal: &mut MatchRequestJournal,
    slot: usize,
    order: u64,
    packet: [u32; 11],
    hit: ContactBody,
    edge: u32,
) -> Result<bool, String> {
    NormalDonkeyContact {
        body,
        contacts,
        services,
        emit: |services: &mut MovementMatchServices<'_, MATCH_WORMS>, _: &mut C, event| match event
        {
            DonkeyContactEvent::Cue(words) => {
                journal.flush(services).string_err()?;
                journal
                    .retain_entity_effect(
                        super::super::projectile_key(slot),
                        order,
                        [packet[0], packet[1]],
                        [words[0], 0, words[1], words[2], words[3]],
                    )
                    .string_err()
            }
            DonkeyContactEvent::Blast(_) => Err("Ming has no initialized contact blast.".into()),
        },
    }
    .contact_profile(79, None, hit, edge)
}
