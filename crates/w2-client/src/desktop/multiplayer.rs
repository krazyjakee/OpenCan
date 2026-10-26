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

/// Default ENet port, shared with the transport.
pub(crate) const DEFAULT_PORT: u16 = network_transport::enet::DEFAULT_PORT;
/// Lockstep input delay in ticks for interactive play. None: a joiner's
/// frames already lead by its round trip, so a delay only postponed every
/// input, the host's included, by its ticks (#81).
pub(crate) const INPUT_DELAY: u8 = 0;

/// Bounded wait for a Noray introduction when joining.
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

fn connection_clock(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub(crate) const CONNECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// Opens connections: the native ENet/Noray transport by default; tests
/// install the in-memory loopback.
pub(crate) trait NetworkTransports {
    /// Host directly on `port`, or on a finished Noray `relay`
    /// registration. Returns the transport and, when known, the public join
    /// address to share.
    fn host(
        &self,
        port: u16,
        relay: Option<NorayRegistration>,
    ) -> Result<(Box<dyn SessionTransport>, Option<String>), TransportError>;
    /// Join `enet://IP:PORT` or `noray://SERVER[:PORT]/ID[?relay]`.
    fn connect(&self, address: &str) -> Result<Box<dyn SessionTransport>, TransportError>;
}

pub(crate) struct EnetTransports;

impl NetworkTransports for EnetTransports {
    fn host(
        &self,
        port: u16,
        relay: Option<NorayRegistration>,
    ) -> Result<(Box<dyn SessionTransport>, Option<String>), TransportError> {
        match relay {
            Some(registration) => {
                let host =
                    network_transport::noray::host_registered(registration, w2_net::MAX_PEERS)?;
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
    fn connect(&self, address: &str) -> Result<Box<dyn SessionTransport>, TransportError> {
        Ok(Box::new(network_transport::enet::connect(
            address,
            CONNECT_DEADLINE,
        )?))
    }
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
    /// The lockstep offer/ready/start barrier is in progress.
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
        /// Late spectators for the running match.
        spectators: super::network_match::SpectatorQueue,
        /// The finished match's shared replay, once complete.
        replay: super::network_match::ReplaySlot,
    },
}

/// A background lobby-service or relay request.
enum Discovery {
    Listing(Receiver<Result<Vec<LobbyListing>, String>>),
    /// A listed game or (`true`) room's join address.
    Resolving(Receiver<Result<String, String>>, bool),
    /// Registering with the Noray relay, then hosting what it is for.
    Registering(Receiver<Result<NorayRegistration, String>>, AfterRelay),
}

/// What a relay registration was made for: hosting waits on the relay's
/// answers, so it registers on a worker thread and finishes here.
enum AfterRelay {
    Game(Box<PendingGame>),
    Room(PendingRoom),
}

/// A game checked and set up, waiting only for its transport.
struct PendingGame {
    /// Unlisted: only its join code finds it.
    private: bool,
    port: u16,
    internet: bool,
    setup: NetworkSetup,
    skills: Vec<Option<u8>>,
    password: Option<String>,
    /// The game name chosen in the Host game dialog.
    name: Option<String>,
}

/// A room checked, waiting only for its transport.
struct PendingRoom {
    port: u16,
    name: String,
    password: Option<String>,
}

pub(crate) struct MultiplayerState {
    pub(crate) transports: Box<dyn NetworkTransports>,
    name: String,
    address: String,
    port: String,
    /// The Internet page's lobby service and relay, and the Servers
    /// dialog editing them.
    servers: servers::Servers,
    servers_store: Option<servers::ServersStore>,
    servers_draft: Option<servers::ServersDraft>,
    /// Join by Code's text.
    join_code: String,
    /// The hosted game's lobby id, its join code, once the service lists it.
    hosted_code: Option<String>,
    code_updates: Option<Receiver<String>>,
    /// The hosted game is unlisted: only its join code finds it.
    hosted_private: bool,
    chat: String,
    message: String,
    /// The last completed network match, offered as a shared replay.
    last_replay: Option<(String, crate::network_replay::SharedReplay)>,
    /// A received shared replay to verify, and a test override of the
    /// replay directory.
    replay_path: String,
    replay_dir: Option<std::path::PathBuf>,
    phase: Phase,
    /// Original245/246 after a completed network match; no transport authority.
    between_round: Option<room::BetweenRoundState>,
    /// The Victories Required series this peer scored from its own rounds.
    series: crate::network_lobby::NetworkSeries,
    shared: Option<SharedTransport>,
    /// The room this player is in, its Create Room name, and the
    /// join address of the game it hosts (announced to the room).
    room: Option<rooms::RoomState>,
    room_name: String,
    hosted_address: Option<String>,
    /// Joiner's local-data check for one Setup digest.
    verified: Option<([u8; 32], Result<(), String>)>,
    /// The check running off the UI thread (it may rebuild terrain).
    checking: Option<([u8; 32], SetupCheck)>,
    listings: Vec<LobbyListing>,
    discovery: Option<Discovery>,
    /// How the last request for the lobby service's games ended.
    lobby_reach: Option<Result<(), String>>,
    /// Host advert worker: dropping the sender closes the listing.
    advert: Option<Sender<Advert>>,
    /// The listing last sent to the worker.
    advert_sent: Option<Advert>,
    /// Which tab is shown before joining or hosting, and whether the
    /// Internet tabs have asked for games since the screen opened.
    page: MenuPage,
    listed: bool,
    /// Selected row in Games Available.
    selected_listing: Option<usize>,
    /// Selected player in Players & Teams or Having a Look (host Dismiss).
    selected_member: Option<PeerId>,
    /// This computer's address, shown as "Your IP Address".
    local_address: Option<String>,
    /// The drawn lobby page's state, shared with the extension row.
    lobby_state: Option<LobbySummary>,
    /// 203's lower tab: the teams or the game's Settings.
    host_tab: room::HostTab,
    /// Host Settings edited since the last Apply.
    staged: Option<room::RoomSettings>,
    /// Selected row of the Settings list.
    setting_row: usize,
    /// The local Setup the host last shared, to tell edits awaiting Apply.
    shared_mark: Option<room::SetupMark>,
    /// 198's Password box: the password for the next Create a Game.
    create_password: Option<String>,
    /// The joiner's answer to the host's password prompt.
    join_password: String,
    /// Local-network browsing and the Lan host's answers.
    lan: lan::LanState,
    /// The host's own shared Setup and CPU skills, before joiners' teams.
    base: Option<(NetworkSetup, Vec<Option<u8>>)>,
    /// Applied Teams Allowed: at most this many teams in all (2 to 6).
    teams_allowed: u8,
    /// Library indices of the teams this joiner entered.
    offered: Vec<usize>,
    confirmed_offered: Vec<usize>,
    offer_baseline: Vec<Vec<u8>>,
    /// 205's lower tab.
    joiner_tab: own_teams::JoinerTab,
    /// The host's Setup as last received and the one before it.
    joiner_view: joiner_view::JoinerView,
    /// The saved player name and last Internet-or-Lan choice.
    settings_store: Option<settings::MultiplayerStore>,
    connection: settings::Connection,
    /// The player's Nation, 1 to 49 or 0 for none.
    nation: u8,
    /// When this joiner started connecting, until the host admits it.
    joining_since: Option<std::time::Instant>,
    /// Host: the waiting-for-players list last sent to the joiners.
    announced_waiting: Option<Vec<w2_net::PeerId>>,
    /// The Games Available list's sort column.
    game_sort: pages::GameSort,
    /// Original221 name draft, with an optional refused join to retry on OK.
    name_prompt: Option<(String, Option<String>)>,
    restore_name: bool,
    /// Received names consumed by297/4938's thirteen pending-player cells.
    waiting_names: Vec<String>,
}

/// The background check's result for one Setup digest.
type SetupCheck = Receiver<Result<Arc<ui::ColorImage>, String>>;

/// One listing state for the advert worker: metadata plus the door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Advert {
    listing: LobbyAdvert,
    open: bool,
}

/// One peer's credit for a completed network round (#33).
struct RoundCredit {
    target: Option<w2_app::round_series::OriginalVictoryTarget>,
    winner: Option<Vec<u8>>,
    teams: Vec<(w2_app::TeamId, Vec<u8>)>,
}

/// The series line shown on Results and between rounds.
pub(in crate::desktop) fn series_text(series: &MpSeries) -> String {
    match series {
        MpSeries {
            winner: Some(name), ..
        } => format!("{name} wins the series"),
        MpSeries { partial: true, .. } => {
            "Series victories are unavailable here: you missed some of its rounds".to_owned()
        }
        MpSeries { target: 1, .. } => "First to 1 win takes the series".to_owned(),
        MpSeries { target, .. } => format!("First to {target} wins takes the series"),
    }
}

/// The network Victories Required series as one peer scored it (#33).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpSeries {
    pub target: u8,
    /// Rounds completed in this series.
    pub rounds: u16,
    /// The winning team's name once the series is decided.
    pub winner: Option<String>,
    /// This peer missed rounds, so it shows no tally or winner.
    pub partial: bool,
}

/// What the lobby page drew this frame, for the extension row below it.
#[derive(Clone)]
pub(crate) struct LobbySummary {
    host: bool,
    ready: bool,
    blocker: Option<String>,
    setup: Option<NetworkSetup>,
    starting: bool,
}

/// The multiplayer screen's tabs before joining or hosting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuPage {
    /// Games listed by the lobby service, Quick Join and join codes.
    #[default]
    Internet,
    /// The lobby service's rooms: chat and games among their members.
    Rooms,
    /// Games on the local network, or joined by address.
    Lan,
    /// Servers, local-network search and shared replays.
    Options,
}

impl Default for MultiplayerState {
    fn default() -> Self {
        Self {
            transports: Box::new(EnetTransports),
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
            lobby_state: None,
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
        }
    }
}

impl MultiplayerState {
    /// The saved player name and nation, for the menu's profile chip.
    pub(in crate::desktop) fn identity(&self) -> (&str, u8) {
        (&self.name, self.nation)
    }

    /// A network match (or its Results) currently owns the match view.
    pub(crate) fn in_match(&self) -> bool {
        matches!(self.phase, Phase::Match { .. })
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

impl DesktopShell {
    /// 0x40da3a/0x45344e read `Logon` and `Connection` once; a missing record
    /// keeps an empty name and the Lan preselection.
    pub(in crate::desktop) fn configure_multiplayer(
        &mut self,
        store: Result<Option<MultiplayerStore>, String>,
    ) {
        self.configure_multiplayer_settings(store);
    }

    fn configure_multiplayer_settings(&mut self, store: Result<Option<MultiplayerStore>, String>) {
        // A new player has no nation (Unknown) until they choose one.
        self.multiplayer.nation = 0;
        self.multiplayer.settings_store = None;
        let loaded = store.and_then(|store| {
            let Some(store) = store else {
                return Ok(None);
            };
            self.user_storage_allowed(store.directory())?;
            self.configure_servers(store.directory().to_path_buf());
            let saved = store.load();
            self.multiplayer.settings_store = Some(store);
            saved
        });
        match loaded {
            Ok(Some(saved)) => {
                self.multiplayer.name = saved.name;
                self.multiplayer.connection = saved.connection;
                if saved.connection == settings::Connection::Lan {
                    self.multiplayer.page = MenuPage::Lan;
                }
                self.multiplayer.nation = settings::effective_nation(u32::from(saved.nation));
                if self.multiplayer.nation != saved.nation {
                    self.save_multiplayer_settings();
                }
            }
            Ok(None) => self.save_multiplayer_settings(),
            Err(error) => {
                self.multiplayer.message = format!("Multiplayer settings not loaded: {error}.");
            }
        }
    }

    /// The menu's player card: rename or change nation, saved at once.
    pub(in crate::desktop) fn set_player_identity(&mut self, name: &str, nation: u8) {
        let name = settings::player_name(name);
        let nation = crate::network_lobby::valid_nation(nation);
        if name == self.multiplayer.name && nation == self.multiplayer.nation {
            return;
        }
        self.multiplayer.name = name;
        self.multiplayer.nation = nation;
        self.save_multiplayer_settings();
    }

    /// 0x40db23/0x453a70 store the edited name and the chosen connection.
    fn save_multiplayer_settings(&mut self) {
        let Some(store) = &self.multiplayer.settings_store else {
            return;
        };
        let saved = settings::MultiplayerSettings {
            name: self.multiplayer.name.clone(),
            connection: self.multiplayer.connection,
            nation: self.multiplayer.nation,
        };
        if let Err(error) = store.save(&saved) {
            self.multiplayer.message = format!("Multiplayer settings not saved: {error}");
        }
    }

    fn host_setup(&mut self) -> Result<(NetworkSetup, Vec<Option<u8>>), String> {
        self.prepare_setup_for_hosting()?;
        let source = self
            .source
            .clone()
            .ok_or("Choose the game data folder before hosting.")?;
        let draft = self.shell.app().draft().clone();
        let proposal = self.prepare_roster_seed(&draft, false)?;
        let seed = proposal.as_ref().map_or(0, |proposal| proposal.seed);
        let setup = NetworkSetup::from_host_with_terrain(
            &self.shell,
            self.setup_import.as_ref().map(|import| import.raw_bytes()),
            self.hotseat_options,
            &crate::hotseat_match::MatchResourceSelection {
                landscape_path: self.scene_landscape_path.clone(),
                sprite_archive_path: self.scene_sprite_archive_path.clone(),
            },
            source.as_ref(),
            seed,
            self.applied_terrain(),
        )
        .map_err(|error| format!("Set up teams and schemes in local Setup first: {error}"))?;
        let start = setup.prepare_start(source.as_ref())?;
        let skills = PreparedNetworkMatch::prepare(start)
            .string_err()?
            .identity()
            .cpu_skills
            .clone();
        if let Some(proposal) = proposal {
            self.commit_roster_seed(proposal)?;
        }
        Ok((setup, skills))
    }

    /// Create a game: on the Internet page through the relay and listed by
    /// the lobby service, unless `private`, which lists it only by its join
    /// code and opens the door at once; on the Lan page directly on the port.
    /// Through the relay the game opens once the relay has answered.
    fn host_game(&mut self, private: bool) -> Result<(), String> {
        self.host_game_named(private, None)
    }

    /// Create a game called `name` (`None`: the default name).
    fn host_game_named(&mut self, private: bool, name: Option<String>) -> Result<(), String> {
        let port: u16 = self
            .multiplayer
            .port
            .trim()
            .parse()
            .map_err(|_| "Enter a port number between 1 and 65535.")?;
        if self
            .multiplayer
            .create_password
            .as_ref()
            .is_some_and(|password| password.trim().is_empty())
        {
            return Err("Type a password for your game, or clear Password.".into());
        }
        let (setup, skills) = self.host_setup()?;
        let internet = self.multiplayer.page != MenuPage::Lan;
        let game = PendingGame {
            private,
            port,
            internet,
            setup,
            skills,
            password: self.multiplayer.create_password.clone(),
            name,
        };
        let relay = self.multiplayer.servers.relay.clone();
        if internet && !relay.is_empty() {
            self.register_relay(relay, AfterRelay::Game(Box::new(game)));
            return Ok(());
        }
        self.open_game(game, None)
    }

    /// Register with the Noray `relay` on a worker thread; `multiplayer_logic`
    /// hosts `then` when it answers.
    fn register_relay(&mut self, relay: String, then: AfterRelay) {
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = network_transport::noray::register_host(&relay).map_err(|error| {
                let detail = match error {
                    TransportError::ServiceUnavailable { detail, .. } => detail,
                    error => error.to_string(),
                };
                format!(
                    "The relay server {relay} is not answering ({detail}). Try again later, \
                     or choose another relay under Servers."
                )
            });
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Registering(receiver, then));
        self.multiplayer.message = "Contacting the relay server…".into();
    }

    /// Stop waiting for the relay; nothing is hosted.
    pub(super) fn cancel_registering(&mut self) {
        if matches!(self.multiplayer.discovery, Some(Discovery::Registering(..))) {
            self.multiplayer.discovery = None;
            self.multiplayer.message.clear();
        }
    }

    /// Open a checked game on its transport.
    fn open_game(
        &mut self,
        game: PendingGame,
        relay: Option<NorayRegistration>,
    ) -> Result<(), String> {
        let PendingGame {
            private,
            port,
            internet,
            setup,
            skills,
            password,
            name,
        } = game;
        let (transport, public) = self.multiplayer.transports.host(port, relay).string_err()?;
        let shared = SharedTransport::new(transport);
        let mut host = LobbyHost::new(
            shared.clone(),
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        host.set_nation(self.multiplayer.nation);
        host.set_setup(setup.clone(), &skills).string_err()?;
        let (filter, censor) = self.chat_filter();
        host.chat_box_mut().set_filter(filter, censor);
        self.multiplayer.base = Some((setup, skills));
        if let Some(password) = &password {
            host.set_password(Some(password)).string_err()?;
        }
        if let Some(name) = name {
            host.set_game_name(room::chosen_game_name(&name, &self.multiplayer.name));
        }
        // A game created inside a room is listed in that room only, unless
        // it is private.
        if internet && (private || self.multiplayer.room.is_none()) {
            let (advert, code) = spawn_advert(
                self.multiplayer.servers.lobby.clone(),
                public
                    .clone()
                    .unwrap_or_else(|| format!("enet://0.0.0.0:{port}")),
                private,
            );
            self.multiplayer.advert = Some(advert);
            self.multiplayer.code_updates = Some(code);
        }
        self.multiplayer.hosted_private = private;
        self.multiplayer.hosted_code = None;
        self.multiplayer.hosted_address = Some(
            public
                .clone()
                .unwrap_or_else(|| format!("enet://{}:{port}", pages::local_address())),
        );
        self.multiplayer.shared = Some(shared);
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.phase = Phase::Lobby(Lobby::Host(host));
        self.multiplayer.shared_mark = Some(self.setup_mark());
        self.multiplayer.staged = None;
        self.multiplayer.host_tab = room::HostTab::Teams;
        self.refresh_advert();
        // The original closes the door while the host configures the game.
        self.multiplayer.message = match &public {
            Some(address) => format!(
                "Hosting with the door closed. Click Open Door to let others join with {address}"
            ),
            None => format!(
                "Hosting on port {port} with the door closed. Click Open Door to let others \
                 join with enet://{}:{port}",
                pages::local_address()
            ),
        };
        // A game hosted from the Lan page answers local-network searches.
        if !internet && let Some(note) = self.start_lan_beacon(port) {
            self.multiplayer.message = format!("{} {note}", self.multiplayer.message);
        }
        if private {
            self.set_door_open(true)?;
            self.multiplayer.message =
                "Private game created. Its join code appears here in a moment.".into();
        }
        Ok(())
    }

    /// The Video page's censor option and the installation's word list.
    fn chat_filter(&self) -> (Option<w2_net::chat::LanguageFilter>, bool) {
        let filter = self
            .source
            .as_ref()
            .and_then(|source| crate::network_chat::load_filter(source.as_ref()));
        (filter, self.censor_chat())
    }

    fn join_game(&mut self, address: &str) -> Result<(), String> {
        let transport = self
            .multiplayer
            .transports
            .connect(address.trim())
            .string_err()?;
        let shared = SharedTransport::new(transport);
        let mut guest = LobbyGuest::new(
            shared.clone(),
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        guest.set_nation(self.multiplayer.nation);
        let (filter, censor) = self.chat_filter();
        guest.chat_box_mut().set_filter(filter, censor);
        self.multiplayer.shared = Some(shared);
        self.multiplayer.verified = None;
        self.multiplayer.join_password.clear();
        self.multiplayer.offered.clear();
        self.multiplayer.confirmed_offered.clear();
        self.multiplayer.offer_baseline.clear();
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.phase = Phase::Lobby(Lobby::Guest(guest));
        self.multiplayer.joining_since = Some(std::time::Instant::now());
        self.multiplayer.message = connecting_message(std::time::Duration::ZERO);
        Ok(())
    }

    fn find_games(&mut self) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| client.list())
                .string_err();
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Listing(receiver));
        self.multiplayer.message.clear();
    }

    fn join_listing(&mut self, lobby: String, room: bool) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| client.join(&lobby))
                .string_err();
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Resolving(receiver, room));
        self.multiplayer.message = "Contacting the game…".into();
    }

    /// Join the listed game that `servers::quick_pick` chooses.
    fn quick_join(&mut self) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| {
                    let listings = client.list()?;
                    match servers::quick_pick(&listings) {
                        Some(listing) => client.join(&listing.id).map(Some),
                        None => Ok(None),
                    }
                })
                .string_err()
                .and_then(|address| {
                    address.ok_or_else(|| {
                        "No open games right now. Create one, or try again in a moment.".to_owned()
                    })
                });
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Resolving(receiver, false));
        self.multiplayer.message = "Looking for an open game…".into();
    }

    /// A join code is the game's lobby id, listed or not.
    fn join_by_code(&mut self) {
        let code = self.multiplayer.join_code.trim().to_owned();
        if code.is_empty() {
            self.multiplayer.message = "Type the join code the host gave you.".into();
            return;
        }
        if !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        {
            self.multiplayer.message = format!("\"{code}\" is not a join code.");
            return;
        }
        self.join_listing(code, false);
    }

    fn leave_multiplayer(&mut self) {
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.joiner_view.reset();
        self.multiplayer.name_prompt = None;
        self.multiplayer.joining_since = None;
        self.multiplayer.waiting_names.clear();
        let phase = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu);
        match phase {
            Phase::Menu => {}
            Phase::Lobby(mut lobby) => lobby.leave(),
            Phase::Starting {
                mut lobby,
                mut driver,
                ..
            } => {
                driver.leave();
                lobby.leave();
            }
            Phase::Match {
                mut lobby, saved, ..
            } => {
                self.stop_hotseat();
                self.shell = *saved;
                lobby.leave();
            }
        }
        self.multiplayer.shared = None;
        self.multiplayer.checking = None;
        self.multiplayer.hosted_address = None;
        self.multiplayer.advert = None;
        self.multiplayer.advert_sent = None;
        self.multiplayer.hosted_code = None;
        self.multiplayer.code_updates = None;
        self.multiplayer.hosted_private = false;
        self.multiplayer.lan.stop_hosting();
        self.multiplayer.verified = None;
        self.multiplayer.staged = None;
        self.multiplayer.shared_mark = None;
        self.multiplayer.join_password.clear();
        self.multiplayer.base = None;
        self.multiplayer.offered.clear();
        self.multiplayer.confirmed_offered.clear();
        self.multiplayer.offer_baseline.clear();
    }

    /// Round victories for the modern between-rounds page: each selected
    /// team's name and wins, kept current with the shared Setup as the
    /// original 245/246 page keeps them.
    pub(in crate::desktop) fn mp_round_wins(
        &mut self,
        setup: Option<&NetworkSetup>,
    ) -> Vec<(String, Option<u8>)> {
        let Some(state) = self.multiplayer.between_round.as_mut() else {
            return Vec::new();
        };
        if let Some(setup) = setup {
            state.observe(setup, &self.multiplayer.series);
        }
        state
            .teams
            .iter()
            .map(|team| (team.name.clone(), team.wins))
            .collect()
    }

    /// The shared Setup of the lobby this peer is in.
    fn phase_setup(&self) -> Option<&NetworkSetup> {
        match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Host(host),
                ..
            } => host.setup(),
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Guest(guest),
                ..
            } => guest.setup(),
            Phase::Menu => None,
        }
    }

    fn series_view(
        series: &crate::network_lobby::NetworkSeries,
        setup: Option<&NetworkSetup>,
    ) -> Option<MpSeries> {
        let target = series.target()?.get();
        let winner = series.winner().map(|record| {
            setup
                .and_then(room::selected_teams)
                .and_then(|teams| teams.into_iter().find(|team| team.record == record))
                .map_or_else(|| "A team that left".to_owned(), |team| team.name)
        });
        Some(MpSeries {
            target,
            rounds: series.rounds(),
            winner,
            partial: series.partial(),
        })
    }

    /// The Victories Required series as this peer scored it (#33): the
    /// target, the winning team's name once decided, and whether this peer
    /// missed rounds and so shows no tally.
    pub(in crate::desktop) fn mp_series(&self) -> Option<MpSeries> {
        Self::series_view(&self.multiplayer.series, self.phase_setup())
    }

    /// This peer's own credit for the round its Results show: the round's
    /// frozen series target, the winning team's record (`None` for a draw)
    /// and every team's record by `TeamId`. `None` when this peer cannot
    /// credit the round from its own terminal result.
    fn round_credit(&self, setup: &NetworkSetup) -> Option<RoundCredit> {
        //435b04/43b46c enter original245/246 alongside Results after a
        //successful game return. Credit only the actual completed normal
        //round, before restoring this peer's unrelated local Setup shell.
        if self.shell.view() != View::Results {
            return None;
        }
        let series = self.shell.app().round_series()?;
        let round = series.rounds().last()?;
        //The frozen import and selection must agree with the authenticated
        //offer before TeamId can be projected into selected-record order.
        let same_import = self.shell.imported_teams().map(|teams| teams.raw_bytes())
            == setup.teams.as_deref()
            && self.shell.team_selectors() == setup.selectors;
        let selected = room::selected_teams(setup).filter(|_| same_import)?;
        let frozen = &round.session().draft().teams;
        if frozen.len() != selected.len() {
            return None;
        }
        let teams: Vec<(w2_app::TeamId, Vec<u8>)> = frozen
            .iter()
            .zip(selected)
            .map(|(selection, team)| (selection.team, team.record))
            .collect();
        let winner = match round.outcome() {
            w2_app::round_series::RoundOutcome::Winner(winner) => Some(
                teams
                    .iter()
                    .find(|(team, _)| *team == winner)
                    .map(|(_, record)| record.clone())?,
            ),
            w2_app::round_series::RoundOutcome::Draw => None,
            w2_app::round_series::RoundOutcome::Unavailable => return None,
        };
        Some(RoundCredit {
            target: series.scoring().normal_target(),
            winner,
            teams,
        })
    }

    /// Network Results: the series including the round shown, and each
    /// team's wins in it, before the round is credited on Back.
    pub(in crate::desktop) fn mp_results_series(
        &self,
    ) -> Option<(MpSeries, Vec<w2_app::round_series::SeriesTeamProgress>)> {
        let setup = self.phase_setup()?;
        let credit = self.round_credit(setup)?;
        let mut series = self.multiplayer.series.clone();
        series.credit(credit.target, credit.winner.as_deref());
        let progress = credit
            .teams
            .iter()
            .filter_map(|(team, record)| {
                series
                    .wins(record)
                    .map(|wins| w2_app::round_series::SeriesTeamProgress {
                        team: *team,
                        wins: i32::from(wins),
                    })
            })
            .collect();
        Some((Self::series_view(&series, Some(setup))?, progress))
    }

    /// The lobby line after a round: the series' state, or the rematch.
    fn series_message(&self, host: bool) -> String {
        let next = if host {
            "Start again for the next round."
        } else {
            "Waiting for the host."
        };
        match self.mp_series() {
            Some(MpSeries {
                winner: Some(name), ..
            }) => format!("{name} wins the series! The next round starts a new series."),
            Some(MpSeries { partial: true, .. }) => format!(
                "Back in the lobby. This series' victories are unavailable here because \
                 you missed some of its rounds. {next}"
            ),
            Some(MpSeries { target, .. }) => format!(
                "Back in the lobby. First to {target} {} takes the series. {next}",
                if target == 1 { "win" } else { "wins" }
            ),
            None if host => "Back in the lobby. Start again for a rematch.".to_owned(),
            None => "Back in the lobby. Waiting for the host.".to_owned(),
        }
    }

    /// Results Back in a network game: return everyone's view to the lobby.
    /// The host reopens it with a fresh seed for the rematch.
    pub(super) fn return_to_lobby(&mut self) {
        if !matches!(self.multiplayer.phase, Phase::Match { .. }) {
            return;
        }
        let Phase::Match {
            lobby,
            saved,
            replay,
            ..
        } = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return;
        };
        let setup = match &lobby {
            Lobby::Host(host) => host.setup(),
            Lobby::Guest(guest) => guest.setup(),
        };
        // Each peer credits only the round it simulated itself (#33).
        match setup.and_then(|setup| self.round_credit(setup)) {
            Some(credit) => self
                .multiplayer
                .series
                .credit(credit.target, credit.winner.as_deref()),
            None => self.multiplayer.series.missed_round(),
        }
        if self.multiplayer.between_round.is_none() {
            self.multiplayer.chat.clear();
        }
        let owner = self
            .multiplayer
            .between_round
            .get_or_insert_with(Default::default);
        if let Some(setup) = setup {
            owner.observe(setup, &self.multiplayer.series);
        }
        // A completed match stays available to save as a shared replay.
        if let Some(finished) = replay.lock().ok().and_then(|mut slot| slot.take()) {
            self.multiplayer.last_replay = Some(finished);
        }
        self.stop_hotseat();
        self.shell = *saved;
        let mut lobby = lobby;
        if let Lobby::Host(host) = &mut lobby {
            // The reopened roster tells every peer whether the next round
            // continues this series.
            host.set_continues_series(self.multiplayer.series.continues());
            let refreshed = self.host_setup();
            let result = match refreshed {
                Ok((setup, skills)) => {
                    let installed = host.set_setup(setup.clone(), &skills).string_err();
                    self.multiplayer.base = Some((setup, skills));
                    installed
                }
                Err(error) => Err(error),
            };
            let reopened = host.reopen().string_err();
            self.multiplayer.message = match (result, reopened) {
                (Ok(()), Ok(())) => String::new(),
                (Err(error), _) | (_, Err(error)) => error,
            };
            self.multiplayer.shared_mark = Some(self.setup_mark());
        } else {
            self.multiplayer.message = String::new();
        }
        let host = matches!(lobby, Lobby::Host(_));
        self.multiplayer.phase = Phase::Lobby(lobby);
        if self.multiplayer.message.is_empty() {
            self.multiplayer.message = self.series_message(host);
        }
        // Players' own teams return for the rematch.
        if let Err(error) = self.enter_offered_teams() {
            self.multiplayer.message = error;
        }
    }

    fn start_network_match(&mut self) -> Result<(), String> {
        let source = self
            .source
            .clone()
            .ok_or("Choose the game data folder first.")?;
        let shared = self
            .multiplayer
            .shared
            .clone()
            .ok_or("Not connected to a game.")?;
        if matches!(self.multiplayer.phase, Phase::Lobby(Lobby::Host(_))) && self.room_pending() {
            return Err("Apply or cancel the changed settings before Go!.".into());
        }
        let Phase::Lobby(lobby) = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return Err("Open the lobby first.".into());
        };
        let mut lobby = lobby;
        let start = match &mut lobby {
            Lobby::Host(host) => host.start(session_id()).string_err(),
            Lobby::Guest(guest) => guest
                .start()
                .ok_or_else(|| "The host has not started the match.".to_owned()),
        };
        let series_round = start
            .as_ref()
            .ok()
            .map(|start| (start.victories, start.continues_series));
        // A joiner without a team watches; one joining a running match
        // rebuilds from the host's history.
        let watch = match (&lobby, &start) {
            (Lobby::Guest(guest), Ok(start)) => guest
                .local_peer()
                .filter(|local| start.spectators.contains(local))
                .map(|_| guest.joined_late()),
            _ => None,
        };
        let prepared = start.and_then(|start| {
            let prepared = start
                .setup
                .prepare_start(source.as_ref())
                .and_then(|prepared| PreparedNetworkMatch::prepare(prepared).string_err())?;
            Ok((start, prepared))
        });
        let driver = prepared.and_then(|(start, prepared)| {
            let driver = if matches!(lobby, Lobby::Host(_)) {
                NetworkSessionDriver::host(shared.session(), &start, prepared, INPUT_DELAY)
            } else {
                // A desynchronized or reconnected joiner rebuilds the same
                // start from the shared Setup and its own local game data.
                let setup = start.setup.clone();
                let source = source.clone();
                let reprepare: crate::network_lobby::Reprepare = Box::new(move || {
                    PreparedNetworkMatch::prepare(setup.prepare_start(source.as_ref())?)
                        .string_err()
                });
                match watch {
                    Some(true) => {
                        NetworkSessionDriver::observe_running(shared.session(), &start, reprepare)
                    }
                    Some(false) => NetworkSessionDriver::observe(
                        shared.session(),
                        &start,
                        prepared,
                        Some(reprepare),
                    ),
                    None => NetworkSessionDriver::join(
                        shared.session(),
                        &start,
                        prepared,
                        Some(reprepare),
                    ),
                }
            }
            .string_err()?;
            Ok((driver, start.setup))
        });
        match driver {
            Ok((mut driver, setup)) => {
                if let Some((victories, continues)) = series_round {
                    self.multiplayer.series.begin_round(victories, continues);
                }
                let (filter, censor) = self.chat_filter();
                driver.chat_mut().set_filter(filter, censor);
                // The desktop lobby admits late joiners as spectators.
                driver.set_lobby_admits(true);
                self.multiplayer.phase = Phase::Starting {
                    lobby,
                    driver: Box::new(driver),
                    setup: Box::new(setup),
                };
                self.multiplayer.message = STARTING.into();
                self.multiplayer.announced_waiting = None;
                Ok(())
            }
            Err(error) => {
                self.multiplayer.phase = Phase::Lobby(lobby);
                Err(error)
            }
        }
    }

    fn install_network_match(&mut self) -> Result<(), String> {
        let Phase::Starting {
            lobby,
            driver,
            setup,
        } = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return Ok(());
        };
        // The confirmed offer's Victories Required freezes this round's
        // series rules on every peer.
        let victories = w2_app::round_series::OriginalVictoryTarget::new(driver.victories())
            .unwrap_or_default();
        let installed = (|| {
            let shell = setup.prepare_shell()?;
            let acceptance = driver
                .session()
                .ok_or("The match did not start.")?
                .runtime()
                .core()
                .acceptance;
            let runtime = NetworkHotseatRuntime::new(
                *driver,
                std::sync::Arc::clone(
                    self.source
                        .as_ref()
                        .ok_or("Choose the original game-data folder before starting.")?,
                ),
            )?
            .with_replay((*setup).clone());
            let ended = runtime.end_signal();
            let spectators = runtime.spectator_queue();
            let replay = runtime.replay_slot();
            self.activate_network_match(shell, Box::new(runtime), acceptance, victories)
                .map(|saved| (saved, ended, spectators, replay))
        })();
        match installed {
            Ok((saved, ended, spectators, replay)) => {
                self.multiplayer.phase = Phase::Match {
                    lobby,
                    saved: Box::new(saved),
                    ended,
                    spectators,
                    replay,
                };
                self.multiplayer.message.clear();
                Ok(())
            }
            Err(error) => {
                self.multiplayer.phase = Phase::Lobby(lobby);
                Err(error)
            }
        }
    }

    /// Every frame: keep the lobby, the start barrier and discovery current.
    pub(super) fn multiplayer_logic(&mut self) {
        self.lan_logic();
        self.room_logic();
        if let Some(code) = self
            .multiplayer
            .code_updates
            .as_ref()
            .and_then(|updates| updates.try_recv().ok())
        {
            self.multiplayer.message =
                format!("Your join code is {code}. Friends enter it under Join with a code.");
            self.multiplayer.hosted_code = Some(code);
            self.multiplayer.code_updates = None;
        }
        if let Some(discovery) = &self.multiplayer.discovery {
            match discovery {
                Discovery::Listing(receiver) => match receiver.try_recv() {
                    Ok(Ok(listings)) => {
                        // The list shows the result; the bubble keeps its help.
                        self.multiplayer.message.clear();
                        self.multiplayer.listings = listings;
                        self.multiplayer.discovery = None;
                        self.multiplayer.lobby_reach = Some(Ok(()));
                    }
                    Ok(Err(error)) => {
                        self.multiplayer.lobby_reach = Some(Err(error.clone()));
                        self.multiplayer.message = error;
                        self.multiplayer.discovery = None;
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                },
                Discovery::Resolving(receiver, room) => {
                    let room = *room;
                    match receiver.try_recv() {
                        Ok(result) => {
                            self.multiplayer.discovery = None;
                            let joined = result.and_then(|address| {
                                if room {
                                    self.join_room(&address)
                                } else {
                                    self.join_game(&address)
                                }
                            });
                            if let Err(error) = joined {
                                self.multiplayer.message = error;
                            }
                        }
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                    }
                }
                Discovery::Registering(receiver, _) => match receiver.try_recv() {
                    Ok(result) => {
                        let Some(Discovery::Registering(_, then)) =
                            self.multiplayer.discovery.take()
                        else {
                            unreachable!()
                        };
                        let opened = result.and_then(|relay| match then {
                            AfterRelay::Game(game) => self.open_game(*game, Some(relay)),
                            AfterRelay::Room(room) => self.open_room(room, Some(relay)),
                        });
                        if let Err(error) = opened {
                            self.multiplayer.message = error;
                        }
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                },
            }
        }
        // An interrupted session (host lost, player unavailable) shows no
        // Results: its players return to multiplayer setup with their own
        // draft restored and the reason shown.
        let interrupted = match &self.multiplayer.phase {
            Phase::Match { ended, .. } => ended.lock().ok().and_then(|ended| *ended),
            _ => None,
        }
        .filter(|reason| crate::network_lobby::describe_end(*reason).1);
        if let Some(reason) = interrupted {
            self.leave_multiplayer();
            self.multiplayer.message = crate::network_lobby::describe_end(reason).0.into();
            return;
        }
        // 0x467488: the join progress counts until the host admits this player.
        if let Some(since) = self.multiplayer.joining_since {
            match &self.multiplayer.phase {
                Phase::Lobby(Lobby::Guest(guest))
                    if guest.roster().is_none()
                        && self.multiplayer.message.starts_with(CONNECTING) =>
                {
                    self.multiplayer.message = connecting_message(since.elapsed());
                }
                _ => self.multiplayer.joining_since = None,
            }
        }
        let events = match &mut self.multiplayer.phase {
            Phase::Menu => return,
            Phase::Lobby(lobby) | Phase::Starting { lobby, .. } | Phase::Match { lobby, .. } => {
                lobby.poll()
            }
        };
        let events = match events {
            Ok(events) => events,
            Err(error) => {
                self.multiplayer.message = error;
                Vec::new()
            }
        };
        let mut start = false;
        let mut lost = None;
        let mut refused_name = false;
        for event in events {
            match event {
                LobbyEvent::Starting => start = true,
                LobbyEvent::Refused(reason) => {
                    self.multiplayer.message = format!("Could not join: {reason}.");
                    refused_name |= reason == w2_net::lobby::Refusal::Name;
                }
                LobbyEvent::Disconnected(reason) => lost = Some(reason),
                LobbyEvent::SetupReceived => {
                    self.multiplayer.message = "Received the host's Setup.".into();
                }
                LobbyEvent::PasswordNeeded => {
                    self.multiplayer.message = "This game needs a password.".into();
                }
                LobbyEvent::RosterChanged => self.refresh_advert(),
                LobbyEvent::Joined(peer) => {
                    self.refresh_advert();
                    // A member joining after Go! spectates.
                    match &mut self.multiplayer.phase {
                        Phase::Match {
                            lobby: Lobby::Host(_),
                            spectators,
                            ..
                        } => {
                            if let Ok(mut queue) = spectators.lock() {
                                queue.push(peer);
                            }
                        }
                        Phase::Starting {
                            lobby: Lobby::Host(_),
                            driver,
                            ..
                        } => {
                            if let Err(error) = driver.admit_spectator(peer) {
                                self.multiplayer.message = error.to_string();
                            }
                        }
                        _ => {}
                    }
                }
                LobbyEvent::Left(_) | LobbyEvent::TeamsOffered(_) => {
                    self.refresh_advert();
                    if let Err(error) = self.enter_offered_teams() {
                        self.multiplayer.message = error;
                    }
                }
                LobbyEvent::Chat { .. } | LobbyEvent::RoomGamesChanged => {}
            }
        }
        self.observe_entered_own_teams();
        if refused_name {
            let address = self.multiplayer.address.clone();
            self.leave_multiplayer();
            self.multiplayer.name_prompt = Some((self.multiplayer.name.clone(), Some(address)));
            self.multiplayer.message = "Choose a different player name before retrying.".to_owned();
            return;
        }
        if let Some(reason) = lost {
            // In a match, the session driver reports host loss itself.
            if !self.multiplayer.in_match() {
                self.leave_multiplayer();
            }
            self.multiplayer.message = reason;
            return;
        }
        if start
            && matches!(self.multiplayer.phase, Phase::Lobby(Lobby::Guest(_)))
            && let Err(error) = self.start_network_match()
        {
            self.multiplayer.message = error;
        }
        if let Phase::Starting { lobby, driver, .. } = &mut self.multiplayer.phase {
            if let Err(error) = driver.poll() {
                self.multiplayer.message = error.to_string();
            }
            // 0x438697/0x440956: every machine lists the players who have
            // not yet confirmed; the host sends the list whenever it changes.
            let waiting = match lobby {
                Lobby::Host(host) => {
                    let waiting = driver.unconfirmed();
                    if self.multiplayer.announced_waiting.as_ref() != Some(&waiting) {
                        if let Err(error) = host.announce_waiting(waiting.clone()) {
                            self.multiplayer.message = error.to_string();
                        }
                        self.multiplayer.announced_waiting = Some(waiting.clone());
                    }
                    waiting
                }
                Lobby::Guest(guest) => guest.waiting().to_vec(),
            };
            let names: Vec<String> = waiting
                .iter()
                .filter_map(|peer| {
                    let members = match lobby {
                        Lobby::Host(host) => host.members(),
                        Lobby::Guest(guest) => {
                            guest.roster().map_or(&[][..], |roster| &roster.members)
                        }
                    };
                    members
                        .iter()
                        .find(|member| member.peer == *peer)
                        .map(|member| member.name.clone())
                })
                .collect();
            if self.multiplayer.message.starts_with(STARTING) {
                self.multiplayer.message = waiting_message(&names);
            }
            self.multiplayer.waiting_names = names;
            let ended = driver
                .take_events()
                .into_iter()
                .find_map(|event| match event {
                    SessionEvent::Ended(reason) => Some(reason),
                    _ => None,
                });
            if let Some(reason) = ended {
                self.multiplayer.message = crate::network_lobby::describe_end(reason).0.into();
                self.leave_multiplayer();
                return;
            }
            if driver.running()
                && let Err(error) = self.install_network_match()
            {
                self.multiplayer.message = error;
            }
        }
    }
}

mod exchange;
mod joiner_view;
mod lan;
mod own_teams;
mod pages;
mod room;
mod rooms;
mod servers;
mod settings;
mod shared_replay;

pub(in crate::desktop) use pages::modern;
pub(in crate::desktop) use settings::MultiplayerStore;
