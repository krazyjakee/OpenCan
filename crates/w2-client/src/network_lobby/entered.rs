//! Joiners' own teams. The original lets every player enter teams from
//! their own library, up to the host's Teams Per Player, including five teams
//! on one computer against a single remote player (manual p.32).
//!
//! A joiner offers ST1 team records, which are user data, not original
//! assets. The host enters them after its own selected teams, in member
//! order and within Teams Allowed, and every peer rebuilds the same session
//! Setup from the shared payload. An entered team belongs to the player who
//! offered it: no one else can claim it, it leaves with its player, and a
//! CPU team record stays CPU. Nobody's library is read or written beyond the
//! offered records.
use super::*;
use crate::StringErr;
use crate::team_import::TeamImport;
use w2_formats::team::{TEAM_RECORD_BYTES, TeamRecord};

/// Worms per team the normal match allows for two to six teams.
const MAX_WORMS: [u8; 5] = [8, 6, 4, 3, 3];

/// One offered record: exactly one parsable ST1 team with a name.
pub fn check_team_record(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != TEAM_RECORD_BYTES {
        return Err("A team record has the wrong size.".into());
    }
    let record = TeamRecord::parse(bytes).string_err()?;
    match record.team_name() {
        Ok(name) if !name.is_empty() => Ok(()),
        _ => Err("An offered team has no name.".into()),
    }
}

impl NetworkSetup {
    /// The host's Setup with the offered teams entered after its own
    /// selected teams, at most `allowed` teams in all. Returns the Setup and,
    /// for each team in order, the player who entered it (`None` for the
    /// host's Setup teams). Offers past the limit are left out.
    pub fn with_entered_teams(
        &self,
        offers: &[(PeerId, Vec<Vec<u8>>)],
        allowed: usize,
    ) -> Result<(Self, Vec<Option<PeerId>>), String> {
        let allowed = allowed.clamp(2, MAX_TEAMS_IN_MATCH);
        let mut records = Vec::new();
        let mut owners = Vec::new();
        let mut worms = Vec::new();
        if let Some(bytes) = &self.teams {
            let import = TeamImport::from_bytes(bytes)?;
            for (ordinal, team) in import.selected(self.selectors)?.into_iter().enumerate() {
                records.push(team.record.raw_bytes().to_vec());
                owners.push(None);
                worms.push(self.choices[ordinal]);
            }
        }
        let base = records.len();
        // Entered teams take the host's Worms Per Team (its first team's).
        let per_team = worms.first().copied().unwrap_or(1).max(1);
        for (peer, offered) in offers {
            for record in offered {
                if records.len() >= allowed {
                    break;
                }
                check_team_record(record)?;
                records.push(record.clone());
                owners.push(Some(*peer));
                worms.push(per_team);
            }
        }
        if records.len() == base {
            return Ok((self.clone(), owners));
        }
        let count = records.len();
        // More teams mean fewer worms each, as in local Setup.
        let maximum = MAX_WORMS[count.saturating_sub(2).min(MAX_WORMS.len() - 1)];
        let mut setup = self.clone();
        setup.teams = Some(records.concat());
        setup.selectors = std::array::from_fn(|slot| if slot < count { slot as i32 } else { -1 });
        for (slot, choice) in setup.choices[..MAX_TEAMS_IN_MATCH].iter_mut().enumerate() {
            *choice = worms
                .get(slot)
                .map_or(0, |count| (*count).clamp(1, maximum));
        }
        if usize::from(setup.choices[MAX_TEAMS_IN_MATCH]) >= count {
            setup.choices[MAX_TEAMS_IN_MATCH] = 0;
        }
        setup.encode()?;
        Ok((setup, owners))
    }
}

/// The normal match's team limit (six selector slots).
const MAX_TEAMS_IN_MATCH: usize = 6;

impl<T: SessionTransport> LobbyHost<T> {
    /// Joiners' offered teams in member order, for [`NetworkSetup::with_entered_teams`].
    pub fn offers(&self) -> Vec<(PeerId, Vec<Vec<u8>>)> {
        self.members
            .iter()
            .filter_map(|member| {
                self.offers
                    .iter()
                    .find(|(peer, _)| *peer == member.peer)
                    .cloned()
            })
            .collect()
    }

    /// Install a Setup whose teams `entered` by players belong to them.
    pub fn set_entered_setup(
        &mut self,
        setup: NetworkSetup,
        cpu_skills: &[Option<u8>],
        entered: Vec<Option<PeerId>>,
    ) -> Result<(), LobbyError> {
        if entered.len() != cpu_skills.len() {
            return Err(LobbyError::Unavailable(
                "The entered teams do not match the Setup.".into(),
            ));
        }
        self.entered = entered;
        self.install_setup(setup, cpu_skills)
    }

    /// A joiner's offer: kept within Teams Per Player; the desktop owner
    /// re-enters every offer (see [`LobbyEvent::TeamsOffered`]).
    pub(super) fn accept_offer(&mut self, peer: PeerId, mut records: Vec<Vec<u8>>) {
        if self.started
            || records
                .iter()
                .any(|record| check_team_record(record).is_err())
        {
            return;
        }
        records.truncate(usize::from(self.policy.teams_per_player));
        self.offers.retain(|(offerer, _)| *offerer != peer);
        if !records.is_empty() {
            self.offers.push((peer, records));
        }
        self.events.push(LobbyEvent::TeamsOffered(peer));
    }

    /// Per slot, the player who entered that team (`None`: the host's Setup).
    pub fn entered(&self) -> &[Option<PeerId>] {
        &self.entered
    }

    /// Whether `slot` is a team its player entered (not claimable).
    pub(super) fn entered_by(&self, slot: usize) -> Option<PeerId> {
        self.entered.get(slot).copied().flatten()
    }
}

impl<T: SessionTransport> LobbyGuest<T> {
    /// Enter these teams from the player's own library (an empty list
    /// withdraws them). The host keeps at most Teams Per Player.
    pub fn offer_teams(&mut self, records: Vec<Vec<u8>>) -> Result<(), LobbyError> {
        for record in &records {
            check_team_record(record).map_err(LobbyError::Unavailable)?;
        }
        self.request(LobbyMessage::OfferTeams { records })
    }
}
