# Network transport: ENet and Noray

The client's transport sits behind the payload-agnostic
`network_transport::SessionTransport` interface, which also has an in-memory
loopback for tests. The same client hosts a match and plays in it, or joins
another player's; there is no dedicated game server. Messages of the
[session protocol](NETWORK_PROTOCOL.md) travel unchanged as opaque bytes.

## ENet

`network_transport::enet` uses `rusty_enet` 0.4.0, a pure-Rust translation of
the reference ENet C library, so no native library or C toolchain is needed on
any platform. Its clock and random seed belong to the transport only and never
reach the simulation. Peers form a star around the host on three ENet
channels: 0 reliable ordered, 1 unreliable and 2 control.

| Function | Use |
| --- | --- |
| `enet::host(bind, max_peers)` | Host on a UDP address, default port 27215, for up to 8 players |
| `enet::connect("enet://IP:PORT", deadline)` | Direct or LAN join |
| `enet::connect("noray://SERVER[:PORT]/OID[?relay]", deadline)` | Join through Noray |
| `enet::reconnect(address, ticket, deadline)` | Reclaim an interrupted identity |
| `noray::host(server, max_peers)` | Host and register with Noray; `join_address()` is the lobby address |

Joiner constructors return at once. Admission arrives from `poll` as
`PeerEvent::Connected { peer: HOST_PEER, reconnect }`.

### Admission and identity

ENet's connect data carries the protocol version, and a mismatched version is
refused before anything else. The joiner then sends `W2HI` on the control
channel with either a new join or a reconnect ticket. The host answers `W2OK`
with the assigned `PeerId` (2, 3, … in admission order, never reused) and a
fresh 128-bit token from the operating system's secure random source. A refusal
is sent as ENet disconnect data and becomes a readable
`DisconnectReason::Refused`:

- an incompatible game version;
- the session is full;
- the reconnection does not match an interrupted player;
- the host is not accepting players;
- the connection did not identify itself in time;
- a message exceeded the size limit;
- too many messages were sent.

A connection that has not been admitted cannot deliver data, and is dropped if
it stays silent past the 5-second handshake limit.

Reconnection works for non-host players while the host stays up. A joiner whose
connection times out keeps its identity; a new connection presenting that
identity's ticket rebinds it and is reported as `Connected { reconnect: true }`,
and the session's recovery snapshot restores the match. A deliberate leave, a
removal by the host or a limit violation retires the identity, so its ticket
can never return. The ticket's `Debug` output hides the token, and no lobby
listing or log carries it.

### Limits and timeouts

- Every message is at most 16 KiB (`w2_net::MAX_FRAME_BYTES`). Larger sends
  are refused locally; an admitted joiner that exceeds the limit is
  disconnected and its identity retired. ENet itself reassembles at most
  32 MiB per host, which bounds memory before that check.
- The host accepts each joiner's messages at up to 200 per second (bursts of
  400) and 256 KiB/s (bursts of 512 KiB); lockstep needs 50 frames per second.
  Violators are removed with a readable reason, and other players continue.
- An ENet peer times out after 5 to 10 seconds without acknowledgement. A
  joiner that is not admitted within the connect deadline (10 seconds by
  default) gives up with a readable reason. Each poll processes at most 4,096
  events.
- Host loss is final. Joiners see `TimedOut` or `Closed`, and the session ends
  without electing a new host.

### Encryption policy

Traffic is not encrypted. The session carries public lockstep input, digests
and lobby metadata, never an account credential or original asset. The host
orders all authority, and per-join tokens bind identities. An on-path observer
could read inputs or a reconnect token. A future release that needs
confidentiality or stronger authentication must add an authenticated encrypted
channel and bump the protocol version.

## Noray

`network_transport::noray` speaks the published protocol of
[Noray](https://github.com/foxssake/noray): newline-terminated `command data`
lines over TCP (default port 8890), plus a UDP address registrar (default port
8809).

1. Each participant sends `register-host` and receives `set-oid` (the public
   ID the lobby advertises) and `set-pid` (private, never logged or listed).
2. It sends the pid from the exact UDP socket ENet will own until the
   registrar answers `OK`, so Noray learns the external address of the right
   local endpoint. ENet is then created on that same socket.
3. A joiner sends `connect OID`. Noray sends `connect ADDRESS:PORT` to both
   sides; the host punches its NAT mapping toward the joiner, and the joiner
   connects ENet to the host's external address.
4. If punch-through does not admit the joiner within half the deadline, or
   `?relay` forces it, the joiner sends `connect-relay OID`, receives
   `connect-relay PORT` and connects through the Noray relay. Relaying is UDP
   only and forwards datagrams unchanged.

Lines are capped at 512 bytes and IDs at 64 characters. Every connection,
registration and introduction wait is bounded (8 seconds by default). An
unreachable, silent or refusing service fails with
`TransportError::ServiceUnavailable`, whose message begins "the Noray service
is unavailable". Admitted players keep their ENet connection if the Noray TCP
connection later drops.

### Service hosting

Noray is publicly reachable and self-hostable: TCP 8890, UDP 8809 for the
registrar, and UDP 49152 to 51200 for relays. It carries no gameplay authority.
Direct and LAN play need no service, and offline hotseat never opens a socket.
Lobby discovery through nohub advertises the host's `noray://SERVER:PORT/OID`
address, its protocol and rules versions, the game's name, the host's player
name, and how many members play and watch. Listings from hosts that predate
the `host` and `watchers` fields still list, without them. A private game's lobby is hidden
with `lobby/hide`, and its lobby id is the join code that `lobby/join`
resolves. The client defaults to the hosted `noray.cattrall.games` (nohub TCP
9980, Noray TCP 8890). Players can change both on the multiplayer screen's
Options tab, which saves them in `multiplayer-servers-v1.conf` beside the
other multiplayer settings.

## Tests

Automated tests run over real UDP on 127.0.0.1 in the Linux and Windows CI
jobs. In the ENet test, a host and two joiners exchange reliable and
unreliable messages. Three lobby tests run a host and a joiner over loopback.
A joiner whose local game data differs is told before readiness, and nothing
is sent. Host and joiner start in sync and reach identical results. A joiner
that diverges is caught by hash reports, rebuilt from the agreed history, and
resumes. The `w2-net` session protocol has its own tests for wire bounds,
command ordering, desync detection and recovery, spectators, lobby messages
and chat.

Noray and nohub have no automated tests. To check a Noray server by hand,
send `register-host` on its TCP port and expect `set-oid` and `set-pid`.
Then send the pid over UDP to the registrar port (8809) and expect `OK`.
macOS is untested.
