//! Players' own teams on the multiplayer pages.
//!
//! The host re-enters every joiner's offered teams after its own Setup teams
//! whenever an offer, a departure or Apply changes them, within Teams
//! Allowed. A joiner chooses teams from its own imported library on 205's
//! portable "Your Teams" tab. Original 205 controls 1208/1209 instead list
//! weapon names/fields. Libraries are only read: an offer sends copies of the
//! chosen records; committed local ownership marks them in game.
use super::pages::list_box;
use super::*;
use crate::StringErr;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};

/// 205's lower tab: the game's teams, the player's own, or the host's
/// options, weapons and landscape (`joiner_view`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum JoinerTab {
    #[default]
    Teams,
    Yours,
    Options,
    Weapons,
    Landscape,
    Network,
}

impl DesktopShell {
    /// Enter the joiners' offered teams into the host's base Setup.
    pub(super) fn enter_offered_teams(&mut self) -> Result<(), String> {
        let Some((base, skills)) = self.multiplayer.base.clone() else {
            return Ok(());
        };
        let Phase::Lobby(Lobby::Host(host)) = &self.multiplayer.phase else {
            return Ok(());
        };
        let (setup, entered) =
            base.with_entered_teams(&host.offers(), usize::from(self.multiplayer.teams_allowed))?;
        if host.setup() == Some(&setup) && host.entered() == entered.as_slice() {
            return Ok(());
        }
        let skills = if entered.iter().any(Option::is_some) {
            let source = self
                .source
                .clone()
                .ok_or("Choose the game data folder before hosting.")?;
            PreparedNetworkMatch::prepare(setup.prepare_start(source.as_ref())?)
                .string_err()?
                .identity()
                .cpu_skills
                .clone()
        } else {
            skills
        };
        let Phase::Lobby(Lobby::Host(host)) = &mut self.multiplayer.phase else {
            unreachable!("checked above");
        };
        host.set_entered_setup(setup, &skills, entered).string_err()
    }

    /// The joiner's library: team names in pool order.
    pub(super) fn library_team_names(&self) -> Vec<String> {
        let Some(teams) = self.shell.imported_teams() else {
            return Vec::new();
        };
        let pool = teams.pool();
        (0..pool.len())
            .map(|index| {
                pool.record(index)
                    .ok()
                    .and_then(|record| record.team_name().ok())
                    .map(|name| name.iter().map(|byte| char::from(*byte)).collect())
                    .unwrap_or_else(|| format!("Team {}", index + 1))
            })
            .collect()
    }

    /// Offer the chosen library teams (copies of their records).
    pub(super) fn offer_own_teams(&mut self, chosen: Vec<usize>) -> Result<(), String> {
        let records: Vec<Vec<u8>> = match self.shell.imported_teams() {
            Some(teams) => {
                let pool = teams.pool();
                chosen
                    .iter()
                    .map(|index| {
                        pool.record(*index)
                            .map(|record| record.raw_bytes().to_vec())
                            .string_err()
                    })
                    .collect::<Result<_, _>>()?
            }
            None => Vec::new(),
        };
        // Exclude records this player already owned before offering. Keep
        // already confirmed offers out of that baseline when editing an offer.
        let mut baseline = self.owned_guest_records().unwrap_or_default();
        if let Some(teams) = self.shell.imported_teams() {
            for index in &self.multiplayer.confirmed_offered {
                if let Ok(record) = teams.pool().record(*index)
                    && let Some(at) = baseline
                        .iter()
                        .position(|bytes| bytes == record.raw_bytes())
                {
                    baseline.remove(at);
                }
            }
        }
        let Phase::Lobby(Lobby::Guest(guest)) = &mut self.multiplayer.phase else {
            return Err("Join a game first.".into());
        };
        guest.offer_teams(records).string_err()?;
        self.multiplayer
            .confirmed_offered
            .retain(|index| chosen.contains(index));
        self.multiplayer.offer_baseline = baseline;
        self.multiplayer.offered = chosen;
        Ok(())
    }

    /// A consistent committed Setup/roster pair, never an outgoing proposal.
    fn owned_guest_records(&self) -> Option<Vec<Vec<u8>>> {
        let Phase::Lobby(Lobby::Guest(guest)) = &self.multiplayer.phase else {
            return None;
        };
        let (setup, roster, local) = (guest.setup()?, guest.roster()?, guest.local_peer()?);
        if setup.digest().ok()? != roster.setup {
            return None;
        }
        let teams = crate::team_import::TeamImport::from_bytes(setup.teams.as_deref()?).ok()?;
        let selected = teams.selected(setup.selectors).ok()?;
        if selected.len() != roster.slots.len() {
            return None;
        }
        Some(
            selected
                .iter()
                .zip(&roster.slots)
                .filter(|(_, slot)| slot.owner == SlotOwner::Peer(local))
                .map(|(team, _)| team.record.raw_bytes().to_vec())
                .collect(),
        )
    }

    /// 46b9dd removes a received local team from the original list and plays
    /// event 14. Our library is immutable: mark a newly matching committed
    /// record instead. The wire protocol has no library-origin receipt.
    pub(super) fn observe_entered_own_teams(&mut self) {
        let Some(mut owned) = self.owned_guest_records() else {
            return;
        };
        for record in &self.multiplayer.offer_baseline {
            if let Some(at) = owned.iter().position(|bytes| bytes == record) {
                owned.remove(at);
            }
        }
        let mut confirmed = Vec::new();
        if let Some(teams) = self.shell.imported_teams() {
            for index in &self.multiplayer.offered {
                if let Ok(record) = teams.pool().record(*index)
                    && let Some(at) = owned.iter().position(|bytes| bytes == record.raw_bytes())
                {
                    owned.remove(at);
                    confirmed.push(*index);
                }
            }
        }
        let arrivals = confirmed
            .iter()
            .filter(|index| !self.multiplayer.confirmed_offered.contains(index))
            .count();
        self.multiplayer.confirmed_offered = confirmed;
        for _ in 0..arrivals {
            self.request_frontend_waveform(14);
        }
    }

    /// Eyes: release every team this joiner plays and withdraw its
    /// own, so it watches the match as a spectator.
    pub(super) fn watch_instead(&mut self) -> Result<(), String> {
        if !self.multiplayer.offered.is_empty() {
            self.offer_own_teams(Vec::new())?;
        }
        let Phase::Lobby(Lobby::Guest(guest)) = &mut self.multiplayer.phase else {
            return Err("Join a game first.".into());
        };
        let local = guest.local_peer();
        let claimed: Vec<u8> = guest
            .roster()
            .map(|roster| {
                roster
                    .slots
                    .iter()
                    .enumerate()
                    .filter(|(_, slot)| {
                        local.is_some_and(|peer| slot.owner == SlotOwner::Peer(peer))
                    })
                    .map(|(index, _)| index as u8)
                    .collect()
            })
            .unwrap_or_default();
        for slot in claimed {
            guest.release(slot).string_err()?;
        }
        self.multiplayer.message = "You will watch this game from Having a Look.".into();
        Ok(())
    }

    /// Why a joiner holds no team. The host seats each joiner on admission,
    /// so this explains a full game (or a released seat) instead of leaving
    /// an unexplained team list.
    pub(super) fn joiner_seat_note(&self) -> Option<String> {
        let Phase::Lobby(Lobby::Guest(guest)) = &self.multiplayer.phase else {
            return None;
        };
        let (roster, local) = (guest.roster()?, guest.local_peer()?);
        if roster.started
            || roster.slots.is_empty()
            || !self.multiplayer.offered.is_empty()
            || roster
                .slots
                .iter()
                .any(|slot| slot.owner == SlotOwner::Peer(local))
        {
            return None;
        }
        Some(
            if roster.slots.iter().any(|slot| slot.owner == SlotOwner::Open) {
                "You are watching. Choose an open team to play it."
            } else {
                "Every team is taken, so you will watch as a spectator unless you enter a team of your own."
            }
            .to_owned(),
        )
    }

    /// 205's lower tab buttons (1203, TCS_BUTTONS).
    pub(super) fn joiner_tabs(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        // Every frame of 205 keeps the host's Setup snapshots current.
        self.observe_host_setup();
        for (tab, x, text) in [
            (JoinerTab::Teams, 5, "Teams"),
            (JoinerTab::Yours, 67, "Your Teams"),
            (JoinerTab::Options, 129, "Options"),
            (JoinerTab::Weapons, 191, "Weapons"),
            (JoinerTab::Landscape, 253, "Landscape"),
            (JoinerTab::Network, 315, "Network"),
        ] {
            let response = controls::selection_button(
                ui,
                pages::tab_rect(layout, 1203, [5, 132, 406, 74], x - 5, 60, 12),
                ("multiplayer-joiner-tab", text),
                text,
                true,
                self.multiplayer.joiner_tab == tab,
            );
            layout.track(1203, &response);
            let hint = match tab {
                JoinerTab::Teams => 275,
                JoinerTab::Yours => 276,
                JoinerTab::Options => 277,
                JoinerTab::Weapons => 291,
                JoinerTab::Landscape => 292,
                JoinerTab::Network => 293,
            };
            controls::resource_hint(ui, &response, self.menu_panel.original_string(hint));
            if response.clicked() && self.multiplayer.joiner_tab != tab {
                self.multiplayer.joiner_tab = tab;
                // 0x43ad05/0x43ae53: changing the join page's tab plays
                // frontend event 9.
                self.request_frontend_waveform(9);
            }
        }
    }

    /// Portable "Your Teams": the local library and the game's teams. The
    /// host's Options, Weapons and Landscape tabs share this area.
    pub(super) fn own_teams_tab(
        &mut self,
        ui: &mut ui::Ui,
        layout: &Layout,
        enabled: bool,
        game_rows: &[(String, bool, bool)],
    ) {
        if self.joiner_host_view(ui, layout) {
            return;
        }
        let limit = match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Guest(guest)) => guest
                .roster()
                .map_or(1, |roster| usize::from(roster.policy.teams_per_player)),
            _ => 1,
        };
        let names = self.library_team_names();
        let rows: Vec<_> = if names.is_empty() {
            vec![(
                "Import a team library in Setup to bring your own teams.".to_owned(),
                false,
                false,
            )]
        } else {
            names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let chosen = self.multiplayer.offered.contains(&index);
                    (
                        if self.multiplayer.confirmed_offered.contains(&index) {
                            format!("In game: {name}")
                        } else if chosen {
                            format!("Offered: {name}")
                        } else {
                            name.clone()
                        },
                        chosen,
                        enabled && (chosen || self.multiplayer.offered.len() < limit),
                    )
                })
                .collect()
        };
        if let Some(index) = layout.capture(ui, 1208, |ui| {
            list_box(
                ui,
                layout.control(1208, [10, 148, 182, 55]),
                "multiplayer-own-teams",
                &rows,
            )
        }) && !names.is_empty()
        {
            let mut chosen = self.multiplayer.offered.clone();
            if let Some(position) = chosen.iter().position(|entry| *entry == index) {
                chosen.remove(position);
            } else if chosen.len() < limit {
                chosen.push(index);
            }
            if let Err(error) = self.offer_own_teams(chosen) {
                self.multiplayer.message = error;
            }
        }
        layout.capture(ui, 1209, |ui| {
            list_box(
                ui,
                layout.control(1209, [195, 148, 212, 55]),
                "multiplayer-entered-teams",
                game_rows,
            )
        });
    }
}
