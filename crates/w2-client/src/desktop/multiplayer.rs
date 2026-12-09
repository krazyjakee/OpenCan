//! Desktop Multiplayer: host or join, the lobby, and the hand-off to
//! the shared match and back.
//!
//! Hosting shares the player's current local Setup. Joining never reads or
//! writes the joiner's libraries or Setup: the match runs in a session-only
//! Shell rebuilt from the host's payload, and the player's own Shell is
//! restored afterwards. The host starts every match, including rematches,
//! from the lobby. Losing the host ends the session with a readable reason.
use super::*;
use crate::StringErr;
use crate::network_discovery::{LobbyAdvert, LobbyListing, NohubClient};
use crate::network_lobby::{
    LobbyEvent, LobbyGuest, LobbyHost, NetworkSessionDriver, NetworkSetup, SessionEvent,
};
use crate::network_session::{NORMAL_NETWORK_RULES_VERSION, PreparedNetworkMatch};
use crate::network_transport::{
    self as network_transport, HOST_PEER, SessionTransport, SharedTransport, TransportError,
};
use network_match::{NetworkDriver, NetworkHotseatRuntime};
use network_transport::noray::NorayRegistration;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use w2_net::lobby::SlotOwner;
use w2_net::{PeerId, SessionId};

pub(crate) const DEFAULT_PORT: u16 = network_transport::enet::DEFAULT_PORT;
/// Lockstep input delay in ticks for interactive play. None: a joiner's
/// frames already lead by its round trip, so a delay only postponed every
/// input, the host's included, by its ticks (#81).
pub(crate) const INPUT_DELAY: u8 = 0;

const CONNECTING: &str = "Connecting to the host…";
const STARTING: &str = "Starting the match…";

/// The waiting-for-players page (dialogs 297/4938) lists at most thirteen
/// names of players who have not yet confirmed the start.
fn waiting_message(names: &[String]) -> String {
    if names.is_empty() {
        return STARTING.to_owned();
    }
    let shown: Vec<&str> = names.iter().take(13).map(String::as_str).collect();
    format!("{STARTING} Waiting for: {}", shown.join(", "))
}

/// frontend.exe 0x467488 (dialog 243): elapsed time as `%d:%02d:%02d`.
fn connecting_message(elapsed: std::time::Duration) -> String {
    format!("{CONNECTING} {}", connection_clock(elapsed))
}

pub(in crate::desktop) fn connection_clock(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub(crate) const CONNECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

fn host_transport(
    port: u16,
    relay: Option<NorayRegistration>,
) -> Result<(Box<dyn SessionTransport>, Option<String>), TransportError> {
    match relay {
        Some(registration) => {
            let host = network_transport::noray::host_registered(registration, w2_net::MAX_PEERS)?;
            let address = host.join_address();
            Ok((Box::new(host), Some(address)))
        }
        None => Ok((
            Box::new(network_transport::enet::host(
                std::net::SocketAddr::from(([0, 0, 0, 0], port)),
                w2_net::MAX_PEERS,
            )?),
            None,
        )),
    }
}

fn connect_transport(address: &str) -> Result<Box<dyn SessionTransport>, TransportError> {
    Ok(Box::new(network_transport::enet::connect(
        address,
        CONNECT_DEADLINE,
    )?))
}

enum Lobby {
    Host(LobbyHost<SharedTransport>),
    Guest(LobbyGuest<SharedTransport>),
}

impl Lobby {
    fn poll(&mut self) -> Result<Vec<LobbyEvent>, String> {
        match self {
            Self::Host(host) => {
                host.poll().string_err()?;
                Ok(host.take_events())
            }
            Self::Guest(guest) => {
                guest.poll().string_err()?;
                Ok(guest.take_events())
            }
        }
    }
    fn leave(&mut self) {
        match self {
            Self::Host(host) => host.close(),
            Self::Guest(guest) => guest.leave(),
        }
    }
}

enum Phase {
    Menu,
    Lobby(Lobby),
    Starting {
        lobby: Lobby,
        driver: Box<NetworkDriver>,
        setup: Box<NetworkSetup>,
    },
    /// The match (or its Results) is shown; the player's own Shell is kept.
    Match {
        lobby: Lobby,
        saved: Box<Shell>,
        ended: super::network_match::EndSignal,
        spectators: super::network_match::SpectatorQueue,
        replay: super::network_match::ReplaySlot,
    },
}

enum Discovery {
    Listing(Receiver<Result<Vec<LobbyListing>, String>>),
    /// A listed game or (`true`) room's join address.
    Resolving(Receiver<Result<String, String>>, bool),
    Registering(Receiver<Result<NorayRegistration, String>>, AfterRelay),
}

enum AfterRelay {
    Game(Box<PendingGame>),
    Room(PendingRoom),
}

struct PendingGame {
    private: bool,
    port: u16,
    internet: bool,
    setup: NetworkSetup,
    skills: Vec<Option<u8>>,
    password: Option<String>,
    name: Option<String>,
}

struct PendingRoom {
    port: u16,
    name: String,
    password: Option<String>,
}

pub(crate) struct MultiplayerState {
    name: String,
    address: String,
    port: String,
    servers: servers::Servers,
    servers_store: Option<servers::ServersStore>,
    servers_draft: Option<servers::ServersDraft>,
    join_code: String,
    hosted_code: Option<String>,
    code_updates: Option<Receiver<String>>,
    hosted_private: bool,
    chat: String,
    message: String,
    last_replay: Option<(String, crate::network_replay::SharedReplay)>,
    replay_path: String,
    replay_dir: Option<std::path::PathBuf>,
    phase: Phase,
    /// Original 245/246 after a completed network match; no transport authority.
    between_round: Option<room::BetweenRoundState>,
    series: crate::network_lobby::NetworkSeries,
    shared: Option<SharedTransport>,
    room: Option<rooms::RoomState>,
    room_name: String,
    hosted_address: Option<String>,
    /// Joiner's local-data check for one Setup digest.
    verified: Option<([u8; 32], Result<(), String>)>,
    checking: Option<([u8; 32], SetupCheck)>,
    listings: Vec<LobbyListing>,
    discovery: Option<Discovery>,
    lobby_reach: Option<Result<(), String>>,
    /// Host advert worker: dropping the sender closes the listing.
    advert: Option<Sender<Advert>>,
    advert_sent: Option<Advert>,
    page: MenuPage,
    listed: bool,
    selected_listing: Option<usize>,
    selected_member: Option<PeerId>,
    local_address: Option<String>,
    /// 203's lower tab: the teams or the game's Settings.
    host_tab: room::HostTab,
    /// Host Settings edited since the last Apply.
    staged: Option<room::RoomSettings>,
    setting_row: usize,
    /// The local Setup the host last shared, to tell edits awaiting Apply.
    shared_mark: Option<room::SetupMark>,
    /// 198's Password box: the password for the next Create a Game.
    create_password: Option<String>,
    join_password: String,
    lan: lan::LanState,
    /// The host's own shared Setup and CPU skills, before joiners' teams.
    base: Option<(NetworkSetup, Vec<Option<u8>>)>,
    /// Applied Teams Allowed: at most this many teams in all (2 to 6).
    teams_allowed: u8,
    offered: Vec<usize>,
    confirmed_offered: Vec<usize>,
    offer_baseline: Vec<Vec<u8>>,
    /// 205's lower tab.
    joiner_tab: own_teams::JoinerTab,
    joiner_view: joiner_view::JoinerView,
    settings_store: Option<settings::MultiplayerStore>,
    connection: settings::Connection,
    /// The player's Nation, 1 to 49 or 0 for none.
    nation: u8,
    joining_since: Option<std::time::Instant>,
    announced_waiting: Option<Vec<w2_net::PeerId>>,
    game_sort: pages::GameSort,
    /// Original 221 name draft, with an optional refused join to retry on OK.
    name_prompt: Option<(String, Option<String>)>,
    restore_name: bool,
    /// Received names consumed by 297/4938's thirteen pending-player cells.
    waiting_names: Vec<String>,
    /// Last address joined as a guest; preserved into `reconnect_target` on
    /// transient disconnects so the player can reconnect in one click.
    last_join: Option<String>,
    /// Address offered by the one-click Reconnect button after a transient drop.
    reconnect_target: Option<String>,
}

type SetupCheck = Receiver<Result<Arc<ui::ColorImage>, String>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Advert {
    listing: LobbyAdvert,
    open: bool,
}

#[derive(Clone)]
pub(crate) struct LobbySummary {
    host: bool,
    ready: bool,
    blocker: Option<String>,
    setup: Option<NetworkSetup>,
    starting: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuPage {
    #[default]
    Internet,
    Rooms,
    Lan,
    Options,
}

impl Default for MultiplayerState {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: format!("enet://127.0.0.1:{DEFAULT_PORT}"),
            port: DEFAULT_PORT.to_string(),
            servers: servers::Servers::default(),
            servers_store: None,
            servers_draft: None,
            join_code: String::new(),
            hosted_code: None,
            code_updates: None,
            hosted_private: false,
            chat: String::new(),
            message: String::new(),
            last_replay: None,
            replay_path: String::new(),
            replay_dir: None,
            phase: Phase::Menu,
            between_round: None,
            series: Default::default(),
            shared: None,
            verified: None,
            checking: None,
            room: None,
            room_name: String::new(),
            hosted_address: None,
            listings: Vec::new(),
            discovery: None,
            lobby_reach: None,
            advert: None,
            advert_sent: None,
            page: MenuPage::Internet,
            listed: false,
            selected_listing: None,
            selected_member: None,
            local_address: None,
            host_tab: room::HostTab::default(),
            staged: None,
            setting_row: 0,
            shared_mark: None,
            create_password: None,
            join_password: String::new(),
            lan: lan::LanState::default(),
            base: None,
            teams_allowed: 6,
            offered: Vec::new(),
            confirmed_offered: Vec::new(),
            offer_baseline: Vec::new(),
            joiner_tab: own_teams::JoinerTab::default(),
            joiner_view: joiner_view::JoinerView::default(),
            settings_store: None,
            connection: settings::Connection::default(),
            nation: 0,
            joining_since: None,
            announced_waiting: None,
            game_sort: pages::GameSort::default(),
            name_prompt: None,
            restore_name: false,
            waiting_names: Vec::new(),
            last_join: None,
            reconnect_target: None,
        }
    }
}

impl MultiplayerState {
    pub(in crate::desktop) fn identity(&self) -> (&str, u8) {
        (&self.name, self.nation)
    }

    pub(crate) fn in_match(&self) -> bool {
        matches!(self.phase, Phase::Match { .. })
    }

    pub(super) fn peer_rtt(&self, peer: PeerId) -> Option<std::time::Duration> {
        self.shared
            .as_ref()
            .and_then(|shared| shared.round_trip_time(peer))
    }
}

fn session_id() -> SessionId {
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut digest = Sha256::new();
    digest.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_le_bytes(),
    );
    digest.update(std::process::id().to_le_bytes());
    digest.update(NEXT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let bytes: [u8; 32] = digest.finalize().into();
    SessionId(bytes[..16].try_into().unwrap_or([1; 16]))
}

/// List the game once its door first opens; afterwards a closed door locks
/// the listing (the original red light) and an open one unlocks it. A
/// `hidden` listing is left out of the list. The receiver gets the listing's
/// id, which is its join code.
fn spawn_advert(
    service: String,
    address: String,
    hidden: bool,
) -> (Sender<Advert>, Receiver<String>) {
    let (sender, updates) = channel::<Advert>();
    let (code_sender, code) = channel();
    std::thread::spawn(move || {
        let first = loop {
            match updates.recv() {
                Ok(update) if update.open => break update,
                Ok(_) => {}
                Err(_) => return,
            }
        };
        let Ok(mut client) = NohubClient::connect(&service) else {
            return;
        };
        let address = if address.contains("0.0.0.0") {
            match client.whereami() {
                Ok(public) => address.replace("0.0.0.0", &public),
                Err(_) => return,
            }
        } else {
            address
        };
        let Ok(listing) = client.create(&address, &first.listing) else {
            return;
        };
        if hidden && client.hide(&listing.id).is_err() {
            let _ = client.delete(&listing.id);
            return;
        }
        let _ = code_sender.send(listing.id.clone());
        let mut locked = false;
        // Keep the session (and so the listing) open until the host stops.
        while let Ok(update) = updates.recv() {
            if client.update(&listing.id, &update.listing).is_err() {
                return;
            }
            if update.open == locked {
                if client.lock(&listing.id, !update.open).is_err() {
                    return;
                }
                locked = !update.open;
            }
        }
        let _ = client.delete(&listing.id);
    });
    (sender, code)
}

mod exchange;
mod joiner_view;
mod lan;
mod lifecycle;
mod match_launch;
mod own_teams;
mod pages;
pub(in crate::desktop) mod ping;
mod room;
mod rooms;
mod series;
mod servers;
mod settings;
mod shared_replay;
mod tick;

pub(in crate::desktop) use pages::modern;
pub(in crate::desktop) use series::{MpSeries, series_text};
pub(in crate::desktop) use settings::MultiplayerStore;
