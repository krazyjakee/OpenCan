//! The Internet page's lobby service (nohub) and relay (Noray) servers: the
//! project's hosted defaults, or the player's own, kept in a bounded record
//! beside the multiplayer settings. The Servers dialog edits them.
use super::*;
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use std::path::PathBuf;

/// The hosted nohub lobby service and Noray relay.
pub(in crate::desktop) const DEFAULT_LOBBY: &str = "noray.cattrall.games:9980";
pub(in crate::desktop) const DEFAULT_RELAY: &str = "noray.cattrall.games:8890";
const LOBBY_PORT: u16 = 9980;
const RELAY_PORT: u16 = network_transport::noray::DEFAULT_TCP_PORT;
const ADDRESS_CHARS: usize = 96;

const PREFIX: &str = "w2-multiplayer-servers\nversion=1\n";
const MAX_BYTES: usize = 256;
const RECORD: TextRecord = TextRecord {
    file_name: "multiplayer-servers-v1.conf",
    magic: "w2-multiplayer-servers",
    max_bytes: MAX_BYTES,
    label: "Multiplayer servers",
    noun: "settings",
};

/// Canonical `host:port` addresses. An empty relay hosts directly on UDP,
/// which needs a forwarded port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct Servers {
    pub(in crate::desktop) lobby: String,
    pub(in crate::desktop) relay: String,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            lobby: DEFAULT_LOBBY.to_owned(),
            relay: DEFAULT_RELAY.to_owned(),
        }
    }
}

impl Servers {
    /// Validate typed addresses, adding each service's default port.
    pub(in crate::desktop) fn parse(lobby: &str, relay: &str) -> Result<Self, String> {
        let lobby =
            address(lobby, LOBBY_PORT).map_err(|error| format!("Lobby service: {error}"))?;
        if lobby.is_empty() {
            return Err("Lobby service: enter a host name, such as noray.example.com.".into());
        }
        let relay = address(relay, RELAY_PORT).map_err(|error| format!("Relay: {error}"))?;
        Ok(Self { lobby, relay })
    }
}

/// `host` or `host:port`, as `host:port`; empty stays empty.
fn address(text: &str, default_port: u16) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let invalid = || format!("\"{text}\" is not a host name or host:port.");
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };
    if host.is_empty()
        || text.len() > ADDRESS_CHARS
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
    {
        return Err(invalid());
    }
    let port = match port.map(str::parse::<u16>) {
        None => default_port,
        Some(Ok(port)) if port > 0 => port,
        Some(_) => return Err(invalid()),
    };
    Ok(format!("{host}:{port}"))
}

#[derive(Debug, Clone)]
pub(in crate::desktop) struct ServersStore {
    file: TextFile,
}

impl ServersStore {
    pub(in crate::desktop) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub(in crate::desktop) fn load(&self) -> Result<Option<Servers>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(in crate::desktop) fn save(&self, servers: &Servers) -> Result<(), String> {
        self.file.save(&encode(servers))
    }
}

fn encode(servers: &Servers) -> Vec<u8> {
    format!("{PREFIX}lobby={}\nrelay={}\n", servers.lobby, servers.relay).into_bytes()
}

fn decode(bytes: &[u8]) -> Result<Servers, String> {
    let malformed = || "Multiplayer servers have an invalid record layout.".to_owned();
    let text = std::str::from_utf8(bytes).map_err(|_| malformed())?;
    let fields = text.strip_prefix(PREFIX).ok_or_else(malformed)?;
    let (lobby, relay) = match fields.split_terminator('\n').collect::<Vec<_>>()[..] {
        [lobby, relay] => (
            lobby.strip_prefix("lobby=").ok_or_else(malformed)?,
            relay.strip_prefix("relay=").ok_or_else(malformed)?,
        ),
        _ => return Err(malformed()),
    };
    let servers = Servers::parse(lobby, relay)?;
    if encode(&servers) != bytes {
        return Err("Multiplayer servers have a noncanonical record layout.".to_owned());
    }
    Ok(servers)
}

/// The Servers dialog's unsaved text.
#[derive(Clone, Debug)]
pub(in crate::desktop) struct ServersDraft {
    lobby: String,
    relay: String,
    error: Option<String>,
}

impl ServersDraft {
    fn of(servers: &Servers) -> Self {
        Self {
            lobby: servers.lobby.clone(),
            relay: servers.relay.clone(),
            error: None,
        }
    }
}

impl DesktopShell {
    pub(super) fn configure_servers(&mut self, directory: PathBuf) {
        let loaded = ServersStore::new(directory).and_then(|store| {
            let saved = store.load();
            self.multiplayer.servers_store = Some(store);
            saved
        });
        match loaded {
            Ok(saved) => self.multiplayer.servers = saved.unwrap_or_default(),
            Err(error) => {
                self.multiplayer.message =
                    format!("{error} The default multiplayer servers are used.");
            }
        }
    }

    pub(super) fn open_servers_dialog(&mut self) {
        self.multiplayer.servers_draft = Some(ServersDraft::of(&self.multiplayer.servers));
    }

    /// Lobby service and relay, with the defaults a click away.
    pub(super) fn servers_dialog(&mut self, ctx: &ui::Context) {
        let Some(mut draft) = self.multiplayer.servers_draft.take() else {
            return;
        };
        let (mut save, mut cancel, mut reset) = (false, false, false);
        let modal = ui::Modal::new(ui::Id::new("multiplayer-servers")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading("Multiplayer servers");
            ui.label("Internet games are listed by a nohub lobby service and connect through a Noray relay, so nobody needs to forward ports.");
            ui::Grid::new("multiplayer-servers-grid")
                .show(ui, |ui| {
                    let label = ui.label("Lobby service (nohub)");
                    let lobby = ui.add(
                        ui::TextEdit::singleline(&mut draft.lobby)
                            .char_limit(ADDRESS_CHARS)
                            .hint_text(DEFAULT_LOBBY)
                            .desired_width(240.0),
                    );
                    lobby.labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label("Relay (Noray)");
                    ui.add(
                        ui::TextEdit::singleline(&mut draft.relay)
                            .char_limit(ADDRESS_CHARS)
                            .hint_text("empty: host directly")
                            .desired_width(240.0),
                    )
                    .labelled_by(label.id);
                    ui.end_row();
                });
            ui.small(format!(
                "Defaults: lobby {DEFAULT_LOBBY}, relay {DEFAULT_RELAY}. Ports default to {LOBBY_PORT} and {RELAY_PORT}. With no relay, Internet games are hosted directly on the Lan page's port, which must be forwarded."
            ));
            if let Some(error) = &draft.error {
                ui.colored_label(ui::Color32::from_rgb(160, 0, 0), error);
            }
            ui.horizontal(|ui| {
                save = ui.button("Save").clicked();
                cancel = ui.button("Cancel").clicked();
                reset = ui.button("Use defaults").clicked();
            });
        });
        if reset {
            draft = ServersDraft::of(&Servers::default());
        }
        if cancel || modal.should_close() {
            return;
        }
        if !save {
            self.multiplayer.servers_draft = Some(draft);
            return;
        }
        let servers = match Servers::parse(&draft.lobby, &draft.relay) {
            Ok(servers) => servers,
            Err(error) => {
                draft.error = Some(error);
                self.multiplayer.servers_draft = Some(draft);
                return;
            }
        };
        let changed = servers != self.multiplayer.servers;
        self.multiplayer.servers = servers;
        self.multiplayer.message = match &self.multiplayer.servers_store {
            Some(store) => match store.save(&self.multiplayer.servers) {
                Ok(()) => "Multiplayer servers saved.".to_owned(),
                Err(error) => format!("Multiplayer servers not saved: {error}"),
            },
            None => "Multiplayer servers set for this session.".to_owned(),
        };
        // Relist from the new service, but never cancel a join in progress.
        if changed
            && self.multiplayer.page == MenuPage::Internet
            && self.multiplayer.room.is_none()
            && !matches!(self.multiplayer.discovery, Some(Discovery::Resolving(..)))
        {
            self.multiplayer.listings.clear();
            self.multiplayer.selected_listing = None;
            self.find_games();
        }
    }
}

/// Quick Join's choice: the fullest open, unprotected game with a free seat,
/// so players gather in one game rather than waiting in several.
pub(super) fn quick_pick(listings: &[LobbyListing]) -> Option<&LobbyListing> {
    listings
        .iter()
        .filter(|listing| {
            !listing.room
                && !listing.protected
                && listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION)
                && matches!((listing.players, listing.capacity), (Some(players), Some(capacity)) if players < capacity)
        })
        .max_by_key(|listing| listing.players)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_normalise_ports_and_reject_junk() {
        for (lobby, relay, expected) in [
            (
                DEFAULT_LOBBY,
                DEFAULT_RELAY,
                Ok((DEFAULT_LOBBY, DEFAULT_RELAY)),
            ),
            (" lobby.example ", "", Ok(("lobby.example:9980", ""))),
            (
                "10.0.0.2:7000",
                "relay.example",
                Ok(("10.0.0.2:7000", "relay.example:8890")),
            ),
            ("", DEFAULT_RELAY, Err("Lobby service")),
            ("lobby.example:0", "", Err("Lobby service")),
            ("lobby example", "", Err("Lobby service")),
            (DEFAULT_LOBBY, "noray://relay/x", Err("Relay")),
            (DEFAULT_LOBBY, "relay:99999", Err("Relay")),
        ] {
            let parsed = Servers::parse(lobby, relay);
            match expected {
                Ok((lobby, relay)) => {
                    assert_eq!(
                        parsed,
                        Ok(Servers {
                            lobby: lobby.into(),
                            relay: relay.into()
                        })
                    );
                }
                Err(field) => assert!(parsed.unwrap_err().starts_with(field), "{lobby} {relay}"),
            }
        }
    }

    #[test]
    fn servers_record_round_trips_and_refuses_noncanonical() {
        let servers = Servers::parse("lobby.example", "").unwrap();
        assert_eq!(decode(&encode(&servers)), Ok(servers));
        for bad in [
            &b"w2-multiplayer-servers\nversion=1\nlobby=lobby.example\nrelay=\n"[..],
            b"w2-multiplayer-servers\nversion=2\nlobby=a:1\nrelay=\n",
            b"w2-multiplayer-servers\nversion=1\nrelay=\nlobby=a:1\n",
            b"w2-multiplayer-servers\nversion=1\nlobby=a:1\nrelay=\nextra=1\n",
        ] {
            assert!(decode(bad).is_err());
        }
    }

    #[test]
    fn quick_join_fills_the_fullest_open_game() {
        let game = |id: &str, players, protected, locked| LobbyListing {
            id: id.into(),
            locked,
            hidden: false,
            name: id.into(),
            protocol: Some(w2_net::PROTOCOL_VERSION),
            rules: Some(NORMAL_NETWORK_RULES_VERSION),
            players: Some(players),
            capacity: Some(6),
            protected,
            room: false,
        };
        let listings = [
            game("quiet", 1, false, false),
            game("busy", 4, false, false),
            game("full", 6, false, false),
            game("secret", 5, true, false),
            game("closed", 5, false, true),
        ];
        assert_eq!(quick_pick(&listings).map(|l| l.id.as_str()), Some("busy"));
        assert!(quick_pick(&listings[2..]).is_none());
    }
}
