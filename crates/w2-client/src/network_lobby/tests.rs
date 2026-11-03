//! Automated two-peer lobby and match journeys over the in-memory loopback.
use super::*;
use crate::StringErr;
use crate::desktop::hotseat::HotseatRuntime;
use crate::hotseat_match::{MatchResourceSelection, SupportedMatchOptions};
use crate::network_transport::{LoopbackNetwork, LoopbackTransport};
use crate::shell::{Destination, Shell};
use std::sync::Arc;
use w2_assets::NativeDirectory;
use w2_net::{EndReason, SessionId};
use w2_replay::Action;

mod adverse_network;

const RULES: u32 = crate::network_session::NORMAL_NETWORK_RULES_VERSION;

/// One synthetic game installation on disk (no original data).
struct Install(crate::test_support::TestDirectory);

impl Install {
    fn new(edit: impl FnOnce(&mut Vec<(&'static str, Vec<u8>)>)) -> Self {
        let mut files = crate::hotseat_match::synthetic_playable_hotseat_files();
        edit(&mut files);
        Self(crate::test_support::TestDirectory::with_files(
            "w2-lobby", &files,
        ))
    }
    fn source(&self) -> Arc<NativeDirectory> {
        Arc::new(NativeDirectory::open(&self.0).unwrap())
    }
    fn file(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }
    /// The host's applied Setup, with a deliberately non-zero content history.
    fn host_shell(&self) -> Shell {
        let mut shell = Shell::default();
        shell.enter(Destination::Play).unwrap();
        shell.hotseat().unwrap();
        let teams =
            || crate::team_import::TeamImport::from_bytes(&self.file("Teams/Local.st1")).unwrap();
        // Re-importing advances the host's local content identities, which a
        // joiner never sees: the shared payload must not depend on them.
        shell.import_teams(teams(), [0, 1, -1, -1, -1, -1]).unwrap();
        shell.import_teams(teams(), [0, 1, -1, -1, -1, -1]).unwrap();
        shell
            .import_options(crate::hotseat_match::synthetic_preview_options(200))
            .unwrap();
        shell
            .import_weapons(&self.file("Weapons/Worms.wep"))
            .unwrap();
        shell.edit_seed("123").unwrap();
        shell
    }
}

fn choices() -> SupportedMatchOptions {
    SupportedMatchOptions {
        worms_per_team: [1, 1, 0, 0, 0, 0],
        first_team: 0,
        gravity_percent: 100,
        fuse_seconds: 3,
    }
}

fn resources() -> MatchResourceSelection {
    MatchResourceSelection {
        landscape_path: "Data/land.dat".into(),
        sprite_archive_path: "Data/Gfx/Gfx.dir".into(),
    }
}

fn host_setup(install: &Install) -> NetworkSetup {
    let source = install.source();
    NetworkSetup::from_host_with_terrain(
        &install.host_shell(),
        None,
        choices(),
        &resources(),
        source.as_ref(),
        0,
        None,
    )
    .unwrap()
}

fn pump(
    host: &mut LobbyHost<LoopbackTransport>,
    guests: &mut [&mut LobbyGuest<LoopbackTransport>],
) {
    for _ in 0..4 {
        for guest in guests.iter_mut() {
            guest.poll().unwrap();
        }
        host.poll().unwrap();
    }
}

/// Host lobby with one joined, Setup-holding guest the host seated in the
/// second team on admission.
fn lobby(
    install: &Install,
) -> (
    LoopbackNetwork,
    LobbyHost<LoopbackTransport>,
    LobbyGuest<LoopbackTransport>,
) {
    let network = LoopbackNetwork::new();
    let mut host = LobbyHost::new(network.host().unwrap(), "Host", RULES).unwrap();
    let setup = host_setup(install);
    let start = setup.prepare_start(install.source().as_ref()).unwrap();
    let skills = crate::network_session::PreparedNetworkMatch::prepare(start)
        .unwrap()
        .identity()
        .cpu_skills
        .clone();
    host.set_setup(setup, &skills).unwrap();
    // A new game starts with its door closed while the host configures it.
    host.set_door(true).unwrap();
    let mut guest = LobbyGuest::new(network.join().unwrap(), "Guest", RULES).unwrap();
    pump(&mut host, &mut [&mut guest]);
    assert!(
        guest.setup().is_some(),
        "the joiner holds the verified Setup"
    );
    let seated = SlotOwner::Peer(guest.local_peer().unwrap());
    assert_eq!(host.slots()[1].owner, seated, "admission seats the joiner");
    assert_eq!(guest.roster().unwrap().slots[1].owner, seated);
    (network, host, guest)
}

fn reprepare(install: &Install, start: &LobbyStart) -> Reprepare {
    let setup = start.setup.clone();
    let source = install.source();
    Box::new(move || {
        crate::network_session::PreparedNetworkMatch::prepare(setup.prepare_start(source.as_ref())?)
            .string_err()
    })
}

fn drivers_with_start(
    install: &Install,
) -> (
    LoopbackNetwork,
    NetworkSessionDriver<LoopbackTransport>,
    NetworkSessionDriver<LoopbackTransport>,
    LobbyStart,
) {
    let (network, mut host, mut guest) = lobby(install);
    guest.set_ready(true).unwrap();
    host.set_ready(true).unwrap();
    host.set_door(false).unwrap();
    pump(&mut host, &mut [&mut guest]);
    let start = host.start(SessionId([7; 16])).unwrap();
    pump(&mut host, &mut [&mut guest]);
    let joined = guest.start().unwrap();
    // Each peer prepares from the shared payload and its own local data.
    let host_prepared = crate::network_session::PreparedNetworkMatch::prepare(
        start
            .setup
            .prepare_start(install.source().as_ref())
            .unwrap(),
    )
    .unwrap();
    let guest_prepared = crate::network_session::PreparedNetworkMatch::prepare(
        joined
            .setup
            .prepare_start(install.source().as_ref())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(host_prepared.identity(), guest_prepared.identity());
    let mut host =
        NetworkSessionDriver::host(host.into_transport(), &start, host_prepared, 2).unwrap();
    let rebuild = reprepare(install, &joined);
    let mut guest = NetworkSessionDriver::join(
        guest.into_transport(),
        &joined,
        guest_prepared,
        Some(rebuild),
    )
    .unwrap();
    for _ in 0..4 {
        guest.poll().unwrap();
        host.poll().unwrap();
    }
    assert!(host.running() && guest.running());
    assert!(host.take_events().contains(&SessionEvent::Started));
    assert!(guest.take_events().contains(&SessionEvent::Started));
    (network, host, guest, joined)
}

#[test]
fn joiners_take_the_first_open_team_then_watch_once_every_team_is_taken() {
    let install = Install::new(|_| {});
    let (network, mut host, mut guest) = lobby(&install);
    let first = guest.local_peer().unwrap();
    // Both human teams are taken: the next joiner is admitted to watch.
    let mut late = LobbyGuest::new(network.join().unwrap(), "Late", RULES).unwrap();
    pump(&mut host, &mut [&mut guest, &mut late]);
    let watcher = late.local_peer().unwrap();
    assert!(host.members().iter().any(|member| member.peer == watcher));
    for roster in [guest.roster().unwrap(), late.roster().unwrap()] {
        assert_eq!(roster.slots, host.slots(), "every peer sees the same seats");
        assert!(roster.members.iter().any(|member| member.peer == watcher));
    }
    assert!(
        host.slots()
            .iter()
            .all(|slot| slot.owner != SlotOwner::Peer(watcher) && slot.owner != SlotOwner::Open)
    );
    // A seated player may still change team: choosing an open one moves it.
    host.release(0).unwrap();
    pump(&mut host, &mut [&mut guest, &mut late]);
    guest.claim(0).unwrap();
    pump(&mut host, &mut [&mut guest, &mut late]);
    let owners = |slots: &[Slot]| slots.iter().map(|slot| slot.owner).collect::<Vec<_>>();
    assert_eq!(
        owners(host.slots()),
        [SlotOwner::Peer(first), SlotOwner::Open]
    );
    assert_eq!(
        owners(&late.roster().unwrap().slots[..]),
        owners(host.slots())
    );
    // The watcher is not moved in later; it chooses the reopened team.
    late.claim(1).unwrap();
    pump(&mut host, &mut [&mut guest, &mut late]);
    assert_eq!(host.slots()[1].owner, SlotOwner::Peer(watcher));
}

#[test]
fn a_joiner_whose_local_game_data_differs_is_told_before_readiness_and_nothing_is_sent() {
    let host_install = Install::new(|_| {});
    let other_install = Install::new(|files| {
        let land = &mut files
            .iter_mut()
            .find(|(name, _)| *name == "Data/land.dat")
            .unwrap()
            .1;
        let last = land.len() - 1;
        land[last] ^= 1;
    });
    let (_network, _host, guest) = lobby(&host_install);
    let error = guest
        .setup()
        .unwrap()
        .prepare_start(other_install.source().as_ref())
        .err()
        .unwrap();
    assert!(error.contains("landscape"), "{error}");
    assert!(error.contains("differs from the host's"), "{error}");
    // The payload names original files by path and hash only.
    let payload = guest.setup().unwrap().encode().unwrap();
    let land = host_install.file("Data/land.dat");
    assert!(
        !payload
            .windows(land.len().min(64))
            .any(|window| window == &land[..land.len().min(64)])
    );
}

#[test]
fn hash_reports_detect_a_diverged_joiner_which_is_rebuilt_from_agreed_history_and_resumes() {
    let install = Install::new(|_| {});
    let (_network, mut host, mut guest) = drivers(&install);
    for _ in 0..40 {
        let (host_events, _) = lockstep(&mut host, &mut guest);
        assert!(
            !host_events
                .iter()
                .any(|event| matches!(event, SessionEvent::Desynchronized { .. }))
        );
    }
    agree(&host, &guest);
    guest
        .session_mut()
        .unwrap()
        .runtime_mut_for_test()
        .network_diverge_for_test();
    let mut detected = None;
    let mut recovered = (false, false);
    for _ in 0..400 {
        let (host_events, guest_events) = lockstep(&mut host, &mut guest);
        for event in host_events {
            match event {
                SessionEvent::Desynchronized { peer, tick } => detected = Some((peer, tick)),
                SessionEvent::Recovered(peer) => {
                    assert_eq!(peer, PeerId(2));
                    recovered.0 = true;
                }
                _ => {}
            }
        }
        recovered.1 |= guest_events.contains(&SessionEvent::Recovered(PeerId(2)));
        if recovered == (true, true) {
            break;
        }
    }
    let (peer, _) = detected.expect("the host detects the divergence from hash reports");
    assert_eq!(peer, PeerId(2));
    assert_eq!(recovered, (true, true), "rebuilt, confirmed and resumed");
    // Recovery keeps a bounded diagnostic alongside the agreed history.
    let (_, capture) = host.captures().last().unwrap();
    assert!(capture.len() < 16 * 1024);
    for _ in 0..60 {
        lockstep(&mut host, &mut guest);
    }
    agree(&host, &guest);
    assert!(!host.session().unwrap().coordinator().paused());
}

#[test]
fn host_and_joiner_start_in_sync_and_reach_identical_results_over_loopback() {
    let install = Install::new(|_| {});
    let (_network, mut host, mut guest) = drivers(&install);
    let mut ticks = 0;
    for _ in 0..6000 {
        if host.ended().is_some() && guest.ended().is_some() {
            break;
        }
        // The controller of the active team surrenders; the other sends nothing.
        let owner = host.session().unwrap().owner().map(|owner| owner.team);
        let controller = owner.and_then(|team| {
            host.session()
                .unwrap()
                .coordinator()
                .config()
                .teams
                .get(usize::from(team).saturating_sub(1))
                .copied()
        });
        let surrender = [Action::Surrender];
        let actions = |peer| match controller {
            Some(Controller::Human(owner)) if owner == peer => &surrender[..],
            _ => &[][..],
        };
        guest.step(actions(PeerId(2))).unwrap();
        host.poll().unwrap();
        host.step(actions(HOST_PEER)).unwrap();
        guest.poll().unwrap();
        ticks += host
            .take_events()
            .iter()
            .filter(|event| matches!(event, SessionEvent::Tick(_)))
            .count();
        guest.take_events();
    }
    assert_eq!(host.ended(), Some(EndReason::MatchComplete));
    assert_eq!(guest.ended(), Some(EndReason::MatchComplete));
    assert!(ticks > 0);
    let (host, guest) = (host.session().unwrap(), guest.session().unwrap());
    assert!(host.runtime().result().is_some());
    assert_eq!(host.runtime().result(), guest.runtime().result());
    assert_eq!(
        host.canonical_digest().unwrap(),
        guest.canonical_digest().unwrap()
    );
    assert_eq!(
        host.runtime().accepted_commands(),
        guest.runtime().accepted_commands()
    );
}

fn drivers(
    install: &Install,
) -> (
    LoopbackNetwork,
    NetworkSessionDriver<LoopbackTransport>,
    NetworkSessionDriver<LoopbackTransport>,
) {
    let (network, host, guest, _) = drivers_with_start(install);
    (network, host, guest)
}

fn lockstep(
    host: &mut NetworkSessionDriver<LoopbackTransport>,
    guest: &mut NetworkSessionDriver<LoopbackTransport>,
) -> (Vec<SessionEvent>, Vec<SessionEvent>) {
    guest.step(&[]).unwrap();
    host.poll().unwrap();
    host.step(&[]).unwrap();
    guest.poll().unwrap();
    (host.take_events(), guest.take_events())
}

fn agree(
    host: &NetworkSessionDriver<LoopbackTransport>,
    guest: &NetworkSessionDriver<LoopbackTransport>,
) {
    let (host, guest) = (host.session().unwrap(), guest.session().unwrap());
    assert_eq!(
        host.runtime().canonical_projection().unwrap(),
        guest.runtime().canonical_projection().unwrap()
    );
    assert_eq!(host.session_digest(), guest.session_digest());
}

#[test]
fn a_joiner_frames_ahead_so_the_host_orders_ticks_without_a_round_trip_each() {
    let install = Install::new(|_| {});
    let (_network, mut host, mut guest) = drivers(&install);
    // Loopback reports no round trip, so the joiner leads by the margin alone.
    guest.step(&[]).unwrap();
    host.poll().unwrap();
    let mut ticks = 0;
    for _ in 0..6 {
        host.step(&[]).unwrap();
        ticks += host
            .take_events()
            .iter()
            .filter(|event| matches!(event, SessionEvent::Tick(_)))
            .count();
    }
    assert_eq!(
        ticks, 4,
        "the open tick and three more, from one joiner step"
    );
    guest.poll().unwrap();
    agree(&host, &guest);
}

#[test]
fn victories_required_is_a_confirmed_lobby_setting_repeated_by_the_offer() {
    let install = Install::new(|_| {});
    let (_network, mut host, mut guest) = lobby(&install);
    guest.set_ready(true).unwrap();
    pump(&mut host, &mut [&mut guest]);
    assert!(host.members()[1].ready);
    assert_eq!(host.policy().victories, w2_net::DEFAULT_VICTORIES);
    let revision = host.revision();
    host.set_victories(4).unwrap();
    assert_eq!(host.revision(), revision.wrapping_add(1));
    assert!(
        host.members().iter().all(|member| !member.ready),
        "a changed target clears every readiness"
    );
    pump(&mut host, &mut [&mut guest]);
    assert_eq!(guest.roster().unwrap().policy.victories, 4);
    for invalid in [0, w2_net::MAX_VICTORIES + 1] {
        assert!(host.set_victories(invalid).is_err());
    }
    // A series in progress keeps its target until a team wins it.
    host.set_continues_series(true);
    assert!(host.set_victories(5).is_err());
    assert!(host.set_victories(4).is_ok(), "an unchanged target is fine");
    host.reopen().unwrap();
    pump(&mut host, &mut [&mut guest]);
    assert!(guest.roster().unwrap().continues_series);
    guest.set_ready(true).unwrap();
    host.set_ready(true).unwrap();
    host.set_door(false).unwrap();
    pump(&mut host, &mut [&mut guest]);
    let start = host.start(SessionId([7; 16])).unwrap();
    pump(&mut host, &mut [&mut guest]);
    let joined = guest.start().unwrap();
    assert_eq!((start.victories, start.continues_series), (4, true));
    assert_eq!((joined.victories, joined.continues_series), (4, true));
    let prepared = crate::network_session::PreparedNetworkMatch::prepare(
        start
            .setup
            .prepare_start(install.source().as_ref())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(start.offer(&prepared, 2).unwrap().victories, 4);
}
