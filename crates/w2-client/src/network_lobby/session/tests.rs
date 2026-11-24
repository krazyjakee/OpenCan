//! Lockstep driver journeys at two boundaries: a turn that times out while
//! its player still has input queued (#83), and the measured idle traffic and
//! input-to-action latency of a LAN match over real ENet sockets, with the
//! ticks the host spent waiting for the joiner (#80, #81, #85).
//!
//! `cargo test -p w2-client network_lobby::session::tests -- --nocapture`
//! prints the measured figures.
use super::*;
use crate::hotseat_match::{MatchResourceSelection, SupportedMatchOptions};
use crate::network_lobby::NetworkSetup;
use crate::network_transport::enet::{EnetTransport, Limits, Traffic};
use crate::network_transport::{LoopbackNetwork, PeerEvent};
use crate::shell::{Destination, Shell};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use w2_assets::NativeDirectory;
use w2_net::lobby::{Slot, SlotOwner};
use w2_replay::Action;

/// The input delay the desktop client offers (`desktop::multiplayer::
/// INPUT_DELAY`); the latency harness measures the earlier delay beside it,
/// where a joiner's input still takes the earliest unagreed tick.
const SHIPPED_INPUT_DELAY: u8 = 0;
/// The input delay version 9 shipped with.
const EARLIER_INPUT_DELAY: u8 = 3;
/// Joiner input-to-action ticks at the shipped delay before #85, when its
/// input rode the first tick past a lead of a round trip plus three ticks.
const JOINER_LATENCY_BEFORE: u64 = 6;

/// One synthetic game installation on disk (no original data).
struct Install(crate::test_support::TestDirectory);

impl Install {
    fn new() -> Self {
        let files = crate::hotseat_match::synthetic_playable_hotseat_files();
        Self(crate::test_support::TestDirectory::with_files(
            "w2-lockstep",
            &files,
        ))
    }
    fn source(&self) -> Arc<NativeDirectory> {
        Arc::new(NativeDirectory::open(&self.0).unwrap())
    }
    fn file(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }
    /// The frozen lobby for two one-worm teams with `turn_seconds` turns;
    /// `first` plays team 1, which moves first.
    fn start(&self, turn_seconds: i32, first: PeerId) -> LobbyStart {
        let mut shell = Shell::default();
        shell.enter(Destination::Play).unwrap();
        shell.hotseat().unwrap();
        let teams =
            crate::team_import::TeamImport::from_bytes(&self.file("Teams/Local.st1")).unwrap();
        shell.import_teams(teams, [0, 1, -1, -1, -1, -1]).unwrap();
        let mut options = crate::hotseat_match::synthetic_preview_options(200)
            .raw_bytes()
            .to_vec();
        // Option word 1 is the turn time in seconds.
        options[11..15].copy_from_slice(&turn_seconds.to_le_bytes());
        shell
            .import_options(w2_formats::option_rules::ImportedOptions::parse(&options).unwrap())
            .unwrap();
        shell
            .import_weapons(&self.file("Weapons/Worms.wep"))
            .unwrap();
        shell.edit_seed("123").unwrap();
        let setup = NetworkSetup::from_host_with_terrain(
            &shell,
            None,
            SupportedMatchOptions {
                worms_per_team: [1, 1, 0, 0, 0, 0],
                first_team: 0,
                gravity_percent: 100,
                fuse_seconds: 3,
            },
            &MatchResourceSelection {
                landscape_path: "Data/land.dat".into(),
                sprite_archive_path: "Data/Gfx/Gfx.dir".into(),
            },
            self.source().as_ref(),
            0,
            None,
        )
        .unwrap();
        let second = if first == HOST_PEER {
            PeerId(2)
        } else {
            HOST_PEER
        };
        LobbyStart {
            session: w2_net::SessionId([7; 16]),
            revision: 1,
            setup,
            peers: vec![HOST_PEER, PeerId(2)],
            slots: vec![
                Slot {
                    owner: SlotOwner::Peer(first),
                },
                Slot {
                    owner: SlotOwner::Peer(second),
                },
            ],
            names: vec![(HOST_PEER, "Host".into()), (PeerId(2), "Guest".into())],
            spectators: Vec::new(),
            victories: w2_net::DEFAULT_VICTORIES,
            continues_series: false,
        }
    }
    fn prepared(&self, start: &LobbyStart) -> PreparedNetworkMatch {
        PreparedNetworkMatch::prepare(start.setup.prepare_start(self.source().as_ref()).unwrap())
            .unwrap()
    }
}

/// One player's client as the desktop runs it (`NetworkHotseatRuntime::
/// pump`): every 20 ms step polls, then steps with the input queued since,
/// which stays queued until a step consumes it.
struct Client<T: SessionTransport> {
    driver: NetworkSessionDriver<T>,
    pending: Vec<Action>,
}

impl<T: SessionTransport> Client<T> {
    fn step(&mut self) -> Vec<SessionEvent> {
        self.driver.poll().unwrap();
        if self
            .driver
            .step(&self.pending)
            .expect("a lockstep step must never fail, or the match stalls")
        {
            self.pending.clear();
        }
        self.driver.take_events()
    }
    fn session(&self) -> &NetworkMatch {
        self.driver.session().unwrap()
    }
}

/// Offer, ready and start a host and one admitted joiner. `settle` lets
/// real sockets deliver between polls. Returns `[joiner, host]`.
fn started_clients<T: SessionTransport>(
    install: &Install,
    start: &LobbyStart,
    (host, guest): (T, T),
    input_delay: u8,
    settle: impl Fn(),
) -> [Client<T>; 2] {
    let mut host =
        NetworkSessionDriver::host(host, start, install.prepared(start), input_delay).unwrap();
    let mut guest =
        NetworkSessionDriver::join(guest, start, install.prepared(start), None).unwrap();
    for _ in 0..2000 {
        if host.running() && guest.running() {
            break;
        }
        settle();
        guest.poll().unwrap();
        host.poll().unwrap();
    }
    assert!(host.running() && guest.running(), "the match started");
    host.take_events();
    guest.take_events();
    [guest, host].map(|driver| Client {
        driver,
        pending: Vec::new(),
    })
}

/// Let the joiner take the host's last ticks, then compare their states.
fn agree<T: SessionTransport>(clients: &mut [Client<T>; 2]) {
    let tick = |client: &Client<T>| client.session().coordinator().next_tick();
    for _ in 0..1000 {
        clients[0].driver.poll().unwrap();
        if tick(&clients[0]) == tick(&clients[1]) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let [guest, host] = clients;
    let (host, guest) = (host.session(), guest.session());
    assert_eq!(
        host.coordinator().next_tick(),
        guest.coordinator().next_tick()
    );
    assert_eq!(
        host.runtime().canonical_projection().unwrap(),
        guest.runtime().canonical_projection().unwrap()
    );
    assert_eq!(host.session_digest(), guest.session_digest());
}

#[test]
fn a_turn_that_times_out_with_input_queued_passes_to_the_next_team_on_every_peer() {
    let install = Install::new();
    // The joiner plays first: it only advances when it polls the host's
    // ticks, so the tick that ends its turn always lands before its next
    // step, with the input it queued in its last moments still pending.
    let start = install.start(15, PeerId(2));
    let network = LoopbackNetwork::new();
    let transports = (network.host().unwrap(), network.join().unwrap());
    let mut clients = started_clients(&install, &start, transports, SHIPPED_INPUT_DELAY, || {});
    let mut turns: [Vec<u8>; 2] = Default::default();
    let mut changed_at = None;
    for _ in 0..5000 {
        for (client, turns) in clients.iter_mut().zip(&mut turns) {
            client.step();
            let session = client.session();
            if let Some(owner) = session.owner()
                && turns.last() != Some(&owner.team)
            {
                turns.push(owner.team);
            }
            // The active player sends nothing until the timer is about to
            // run out, then is still pressing (Modern pointer aim alone
            // queues input) when it does.
            if session.holds_turn()
                && session.runtime().core().turn.turn_ms <= 100
                && client.pending.is_empty()
            {
                client.pending.push(Action::Cancel);
            }
        }
        let tick = clients[1].session().coordinator().next_tick().0;
        if changed_at.is_none() && turns.iter().all(|turns| turns.len() >= 2) {
            changed_at = Some(tick);
        }
        if changed_at.is_some_and(|at| tick >= at + 50) {
            break;
        }
    }
    let changed_at = changed_at.expect("the timed-out turn passed to the next team");
    assert_eq!(turns[0], turns[1], "every peer saw the same turns");
    let config = clients[1].session().coordinator().config();
    assert!(
        turns[0].len() == 2
            && config.controls(PeerId(2), turns[0][0])
            && config.controls(HOST_PEER, turns[0][1]),
        "the joiner's turn timed out and passed to the host's team: {turns:?}"
    );
    for client in &clients {
        assert!(
            client.session().coordinator().next_tick().0 >= changed_at + 49,
            "the match kept ticking after the timeout"
        );
    }
    agree(&mut clients);
}

/// Sent traffic per second of one endpoint (UDP payload as ENet framed it).
#[derive(Clone, Copy, Debug)]
struct Rate {
    bytes: f64,
    datagrams: f64,
}

impl Rate {
    fn between(before: Traffic, after: Traffic, seconds: f64) -> Self {
        Self {
            bytes: (after.sent_bytes - before.sent_bytes) as f64 / seconds,
            datagrams: (after.sent_datagrams - before.sent_datagrams) as f64 / seconds,
        }
    }
}

impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 20 bytes of IPv4 and 8 of UDP header precede every datagram.
        write!(
            f,
            "{:.0} B/s in {:.1} datagrams/s ({:.0} B/s with IP and UDP headers)",
            self.bytes,
            self.datagrams,
            self.bytes + 28.0 * self.datagrams
        )
    }
}

/// The test bucket admits a loop that runs faster than real time.
fn limits() -> Limits {
    Limits {
        messages_per_second: 100_000,
        message_burst: 100_000,
        ..Limits::default()
    }
}

/// An ENet host on 127.0.0.1 and one admitted joiner.
fn enet_pair() -> (EnetTransport, EnetTransport) {
    let mut host =
        EnetTransport::host(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), limits()).unwrap();
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, host.local_addr().port()));
    let mut guest = EnetTransport::connect(address, limits()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut admitted = [false; 2];
    let mut events = Vec::new();
    while admitted != [true; 2] {
        assert!(Instant::now() < deadline, "the joiner was admitted");
        for (index, endpoint) in [&mut host, &mut guest].into_iter().enumerate() {
            events.clear();
            endpoint.poll(&mut events).unwrap();
            admitted[index] |= events
                .iter()
                .any(|event| matches!(event, PeerEvent::Connected { .. }));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    (host, guest)
}

/// What each endpoint of an admitted, otherwise silent lobby connection sends
/// over `seconds` of wall time while both are polled like a desktop frame.
/// The lobby itself only sends on changes; this is ENet's keepalive.
fn idle_lobby(seconds: f64) -> [Rate; 2] {
    let (mut host, mut guest) = enet_pair();
    let before = [host.traffic(), guest.traffic()];
    let began = Instant::now();
    let mut events = Vec::new();
    while began.elapsed().as_secs_f64() < seconds {
        host.poll(&mut events).unwrap();
        guest.poll(&mut events).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        events.is_empty(),
        "an idle lobby connection delivers nothing"
    );
    let elapsed = began.elapsed().as_secs_f64();
    [
        Rate::between(before[0], host.traffic(), elapsed),
        Rate::between(before[1], guest.traffic(), elapsed),
    ]
}

struct MatchFigures {
    /// What the host and the joiner send per simulated second, idle.
    idle: Option<[Rate; 2]>,
    /// Ticks from the first player's input to the tick that applies it.
    latency: u64,
    /// That player's measured round trip to the host, if it is the joiner.
    rtt: Option<Duration>,
    /// The joiner's lead when its input was queued, if it is the joiner.
    lead: Option<u64>,
    /// Host steps that ended waiting for the joiner during the idle ticks.
    stalls: u64,
}

/// One 20 ms step of both players, held to real time as the desktop is, so
/// ENet measures real round trips and retransmits only what a LAN would.
fn round(clients: &mut [Client<EnetTransport>; 2]) -> [Vec<SessionEvent>; 2] {
    let began = Instant::now();
    let events = [clients[0].step(), clients[1].step()];
    if let Some(rest) = crate::fixed_step::STEP_INTERVAL.checked_sub(began.elapsed()) {
        std::thread::sleep(rest);
    }
    events
}

/// One LAN match over ENet on 127.0.0.1 in which `first` holds the turn:
/// idle traffic over `idle_ticks` (if any), then the ticks its one input
/// takes to reach the match.
fn lan_match(install: &Install, input_delay: u8, first: PeerId, idle_ticks: u64) -> MatchFigures {
    let start = install.start(60, first);
    let settle = || std::thread::sleep(Duration::from_millis(1));
    let mut clients = started_clients(install, &start, enet_pair(), input_delay, settle);
    let player = usize::from(first == HOST_PEER);
    // Play until the first turn is under way and the joiner's round-trip
    // estimate (it starts at ENet's 500 ms default) and lead have settled.
    for rounds in 0..2000 {
        round(&mut clients);
        if rounds >= 80 && clients[player].session().holds_turn() {
            break;
        }
    }
    assert!(
        clients[player].session().holds_turn(),
        "the first turn began"
    );
    let ticks =
        |clients: &[Client<EnetTransport>; 2]| clients[1].session().coordinator().next_tick().0;
    let traffic = |clients: &mut [Client<EnetTransport>; 2]| {
        [1, 0].map(|index| clients[index].driver.transport().traffic())
    };
    let before = traffic(&mut clients);
    let stalls = clients[1].driver.host_stalls();
    let began = ticks(&clients);
    while ticks(&clients) < began + idle_ticks {
        round(&mut clients);
    }
    let seconds = (ticks(&clients) - began) as f64 / 50.0;
    let after = traffic(&mut clients);
    let stalls = clients[1].driver.host_stalls() - stalls;
    let idle = (idle_ticks > 0)
        .then(|| [0, 1].map(|index| Rate::between(before[index], after[index], seconds)));
    let rtt = (first != HOST_PEER)
        .then(|| clients[0].driver.transport().round_trip_time(HOST_PEER))
        .flatten();
    let lead = (first != HOST_PEER).then(|| {
        let mut adjust = clients[0].driver.lead_adjust;
        lead_ticks(rtt, &mut adjust, input_delay)
    });
    let queued = clients[player].session().coordinator().next_tick().0;
    clients[player].pending.push(Action::Cancel);
    let mut applied = None;
    for _ in 0..200 {
        let [guest, host] = round(&mut clients);
        let events = if player == 0 { guest } else { host };
        for event in events {
            if let SessionEvent::Tick(report) = event
                && report.decisions.iter().any(|(peer, ..)| *peer == first)
            {
                applied.get_or_insert(report.tick.0);
            }
        }
        if applied.is_some() {
            break;
        }
    }
    let applied = applied.expect("the input reached the match");
    agree(&mut clients);
    MatchFigures {
        idle,
        latency: applied + 1 - queued,
        rtt,
        lead,
        stalls,
    }
}

#[test]
fn lan_idle_traffic_and_input_latency_are_small_and_measured() {
    let lobby = idle_lobby(2.0);
    println!("Network figures: ENet over UDP on 127.0.0.1, two players.");
    println!(
        "Idle lobby: host sends {}; joiner sends {}.",
        lobby[0], lobby[1]
    );
    for rate in lobby {
        // ENet pings every 500 ms and acknowledges the other side's pings.
        assert!(rate.datagrams <= 8.0 && rate.bytes <= 200.0, "{rate}");
    }
    let install = Install::new();
    for delay in [EARLIER_INPUT_DELAY, SHIPPED_INPUT_DELAY] {
        let joiner = lan_match(&install, delay, PeerId(2), 200);
        let host = lan_match(&install, delay, HOST_PEER, 0);
        let idle = joiner.idle.expect("measured");
        println!(
            "Idle match, input delay {delay}: host sends {}; joiner sends {}.",
            idle[0], idle[1]
        );
        println!(
            "Input to action, input delay {delay}: host {} ticks ({} ms); joiner {} ticks ({} ms) at a measured RTT of {} ms with a lead of {} ticks; the host waited {} steps for the joiner while idle.",
            host.latency,
            host.latency * 20,
            joiner.latency,
            joiner.latency * 20,
            joiner.rtt.map_or(0, |rtt| rtt.as_millis()),
            joiner.lead.unwrap_or(0),
            joiner.stalls,
        );
        if delay == SHIPPED_INPUT_DELAY {
            println!(
                "Before #85 the joiner took {JOINER_LATENCY_BEFORE} ticks ({} ms) at input delay {delay}.",
                JOINER_LATENCY_BEFORE * 20
            );
        }
        for rate in idle {
            // Version 9 sent about 15 KB/s from the host and 6 KB/s from
            // each joiner. A tick or frame with its acknowledgement is now
            // about 75 bytes in two datagrams, plus a hash report every 16
            // ticks; pacing reports go only to a joiner off its target.
            assert!(rate.bytes <= 8000.0 && rate.datagrams <= 150.0, "{rate}");
        }
        // The host's own input rides its next open tick. A joiner's takes
        // the earliest tick the host has not ordered when it arrives, about
        // a round trip later whatever its lead, which only keeps the host
        // from waiting for its frames.
        assert_eq!(host.latency, u64::from(delay) + 1);
        assert!(
            joiner.latency <= u64::from(delay) + 3,
            "joiner input took {} ticks with a lead of {:?}",
            joiner.latency,
            joiner.lead
        );
        assert_eq!(joiner.stalls, 0, "the host never waited on a LAN");
    }
}
