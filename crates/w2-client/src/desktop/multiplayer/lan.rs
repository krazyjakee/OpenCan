//! The Lan page's local-network games, with no lobby service, Noray or
//! Internet: an open Lan page asks the local network every
//! [`crate::network_lan::REFRESH_EVERY`], and a game hosted from the Lan page answers. Joining by
//! a typed address stays available, and browsing never reads or writes the
//! player's libraries or Setup.
use super::pages::GameRow;
use super::*;
use crate::StringErr;
use crate::network_lan::{
    LAN_PORT, LanAdvert, LanBeacon, LanBrowser, LanPresence, PRESENCE_PORT, PresenceChange,
};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Instant;

pub(crate) struct LanState {
    browser: Option<LanBrowser>,
    beacon: Option<LanBeacon>,
    /// The host's ENet port, named in its answers.
    port: u16,
    /// Local interface address browsing uses (`0.0.0.0`: every interface).
    pub(super) interface: String,
    /// Where queries go: the broadcast address, or one host's address.
    pub(super) scan: String,
    /// Where a Lan host answers (tests use an ephemeral localhost port).
    pub(super) beacon_address: SocketAddr,
    pub(super) selected: Option<usize>,
    error: Option<String>,
    /// The Lan page's player presence: the socket, where it listens
    /// and announces, why it is unavailable, and the arrival/leaving log.
    presence: Option<LanPresence>,
    pub(super) presence_address: SocketAddr,
    pub(super) presence_targets: Vec<SocketAddr>,
    presence_error: Option<String>,
    pub(super) presence_lines: Vec<String>,
}

impl Default for LanState {
    fn default() -> Self {
        Self {
            browser: None,
            beacon: None,
            port: 0,
            interface: Ipv4Addr::UNSPECIFIED.to_string(),
            scan: Ipv4Addr::BROADCAST.to_string(),
            beacon_address: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), LAN_PORT),
            selected: None,
            error: None,
            presence: None,
            presence_address: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), PRESENCE_PORT),
            presence_targets: vec![LanPresence::broadcast()],
            presence_error: None,
            presence_lines: Vec::new(),
        }
    }
}

impl LanState {
    pub(super) fn stop_hosting(&mut self) {
        self.beacon = None;
    }

    /// The players heard on the Lan page, or why none can be.
    pub(super) fn present(&self) -> Result<Vec<String>, String> {
        match (&self.presence, &self.presence_error) {
            (_, Some(error)) => Err(error.clone()),
            (Some(presence), None) => Ok(presence.present().map(str::to_owned).collect()),
            (None, None) => Ok(Vec::new()),
        }
    }

    /// The scan text as a target: an address, with [`LAN_PORT`] by default.
    fn targets(&self) -> Result<Vec<SocketAddr>, String> {
        let scan = self.scan.trim();
        scan.parse::<SocketAddr>()
            .or_else(|_| {
                scan.parse::<IpAddr>()
                    .map(|address| SocketAddr::new(address, LAN_PORT))
            })
            .map(|target| vec![target])
            .map_err(|_| format!("\"{scan}\" is not an address to search."))
    }
}

impl DesktopShell {
    /// Answer LAN queries for a game hosted from the Lan page. A busy port
    /// only means the game is not listed; joining by address still works.
    pub(super) fn start_lan_beacon(&mut self, port: u16) -> Option<String> {
        self.multiplayer.lan.port = port;
        match LanBeacon::bind(self.multiplayer.lan.beacon_address) {
            Ok(beacon) => {
                self.multiplayer.lan.beacon = Some(beacon);
                None
            }
            Err(error) => Some(format!("Not listed on the local network: {error}")),
        }
    }

    /// Every frame: answer queries while hosting, browse on the Lan page.
    pub(super) fn lan_logic(&mut self) {
        let now = Instant::now();
        let host = match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Host(host),
                ..
            } => Some(LanAdvert {
                name: format!("{}'s game", self.multiplayer.name.trim()),
                port: self.multiplayer.lan.port,
                rules: NORMAL_NETWORK_RULES_VERSION,
                players: host.members().len() as u8,
                capacity: w2_net::MAX_PEERS as u8,
                open: host.policy().open && !host.started(),
                protected: host.policy().protected,
            }),
            _ => None,
        };
        if let (Some(advert), Some(beacon)) = (host, &mut self.multiplayer.lan.beacon) {
            beacon.poll(w2_net::PROTOCOL_VERSION, &advert);
        }
        let browsing =
            matches!(self.multiplayer.phase, Phase::Menu) && self.multiplayer.page == MenuPage::Lan;
        if browsing {
            self.lan_presence(now);
        }
        let lan = &mut self.multiplayer.lan;
        if !browsing {
            lan.browser = None;
            lan.selected = None;
            lan.presence = None;
            lan.presence_error = None;
            lan.presence_lines.clear();
            return;
        }
        if lan.browser.is_none() {
            let opened = lan
                .interface
                .trim()
                .parse::<IpAddr>()
                .map_err(|_| format!("\"{}\" is not a local interface address.", lan.interface))
                .and_then(|interface| {
                    LanBrowser::bind(interface, w2_net::PROTOCOL_VERSION).string_err()
                });
            match opened {
                Ok(browser) => {
                    lan.browser = Some(browser);
                    lan.error = None;
                }
                Err(error) => {
                    lan.error = Some(error);
                    return;
                }
            }
        }
        let targets = lan.targets();
        let Some(browser) = lan.browser.as_mut() else {
            return;
        };
        let refreshed = browser.due(now).then(|| {
            targets
                .and_then(|targets| browser.refresh(&targets, now).string_err())
                .err()
        });
        browser.poll(now);
        let count = browser.listings().len();
        if let Some(error) = refreshed {
            lan.error = error;
        }
        if lan.selected.is_some_and(|index| index >= count) {
            lan.selected = None;
        }
    }

    /// 0x44e73e: log each presence change and request its fixed 12/13 cue.
    /// Taking `now` also lets automation expire presence without a wall-clock wait.
    pub(super) fn lan_presence(&mut self, now: Instant) {
        let lan = &mut self.multiplayer.lan;
        if lan.presence.is_none() && lan.presence_error.is_none() {
            match LanPresence::bind(lan.presence_address) {
                Ok(presence) => lan.presence = Some(presence),
                Err(error) => {
                    lan.presence_error = Some(format!(
                        "Players on the local network are not listed: {error}"
                    ));
                }
            }
        }
        let mut cue = None;
        if let Some(presence) = lan.presence.as_mut() {
            if presence.due(now) {
                let _ = presence.announce(&self.multiplayer.name, &lan.presence_targets, now);
            }
            for change in presence.poll(now) {
                let (event, line) = match change {
                    PresenceChange::Joined(player) => (12, format!("[{player}] has joined")),
                    PresenceChange::Left(player) => (13, format!("[{player}] has left")),
                };
                cue = Some(event);
                lan.presence_lines.push(line);
            }
            let excess = lan.presence_lines.len().saturating_sub(64);
            lan.presence_lines.drain(..excess);
        }
        // Like PlaySoundA's asynchronous replacement, only the latest cue survives
        // when several announcements arrive in the same bounded poll.
        if let Some(event) = cue {
            self.request_frontend_waveform(event);
        }
    }

    /// Search again now (the Refresh button).
    pub(super) fn lan_refresh(&mut self) {
        // Reopened on the next frame with the current interface and target.
        self.multiplayer.lan.browser = None;
        self.multiplayer.lan.selected = None;
    }

    /// Games Available on the Lan page.
    pub(super) fn lan_rows(&self) -> Vec<GameRow> {
        let lan = &self.multiplayer.lan;
        let listings = lan
            .browser
            .as_ref()
            .map(LanBrowser::listings)
            .unwrap_or_default();
        if listings.is_empty() {
            let text = lan.error.clone().unwrap_or_else(|| {
                "Looking for games on the local network. You can also join by the host's address \
                 below."
                    .to_owned()
            });
            return vec![GameRow::notice(&text)];
        }
        listings
            .iter()
            .enumerate()
            .map(|(index, listing)| {
                let compatible =
                    listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION);
                let advert = &listing.advert;
                let state = if !advert.open {
                    " — closed"
                } else if !compatible {
                    " — other version"
                } else if advert.protected {
                    " — XXX password"
                } else {
                    ""
                };
                GameRow {
                    label: format!(
                        "{} ({}/{}){state}",
                        advert.name, advert.players, advert.capacity
                    ),
                    name: advert.name.clone(),
                    players: Some(advert.players),
                    light: GameRow::light(advert.open && compatible, advert.protected),
                    selected: lan.selected == Some(index),
                    enabled: compatible,
                }
            })
            .collect()
    }

    /// The selected joinable LAN game's address.
    pub(super) fn lan_selected_address(&self) -> Option<String> {
        let lan = &self.multiplayer.lan;
        let listing = lan.browser.as_ref()?.listings().get(lan.selected?)?;
        listing
            .compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION)
            .then(|| listing.join_address())
    }

    /// The Lan page's extension: interface, search address and Refresh.
    pub(super) fn lan_extension(&mut self, ui: &mut ui::Ui) {
        let mut refresh = false;
        ui.horizontal(|ui| {
            let label = ui.label("LAN interface");
            ui.add(
                ui::TextEdit::singleline(&mut self.multiplayer.lan.interface)
                    .char_limit(64)
                    .desired_width(120.0),
            )
            .labelled_by(label.id);
            let label = ui.label("Search address");
            ui.add(
                ui::TextEdit::singleline(&mut self.multiplayer.lan.scan)
                    .char_limit(64)
                    .desired_width(140.0),
            )
            .labelled_by(label.id);
            refresh = ui.button("Refresh").clicked();
        });
        if refresh {
            self.lan_refresh();
        }
    }
}
