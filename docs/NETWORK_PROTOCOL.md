# Network session protocol

`w2-net` defines the session protocol for multiplayer matches, currently
version 11. It is this project's own protocol, not the original DirectPlay wire
format, so the client cannot play against the original executable. The crate is
`no_std` and transport-independent: it has no sockets, asset reader, clock or
process launcher. The [network transport](NETWORK_TRANSPORT.md) carries its
messages over ENet.

The hosting player's client runs the same deterministic match as every peer
and orders all authority. Matches advance in lockstep: every client simulates
the same ordered commands and compares state hashes.

Every player sends one frame per tick, empty or not, for a tick at least the
input delay past the host's next tick. The host's own frames pace the match at
50 Hz and carry its input. A joiner sends empty frames ahead of that by a
lead, so the host never waits a round trip per tick and the match keeps real
time at any latency the 32-tick window covers. The lead starts at one measured
round trip plus three ticks. The host then reports how early that joiner's
frames reach it (`Pace`): the joiner grows its lead by two ticks as soon as
the host had to wait, by one when a 16-tick window had no slack, and shrinks
it by one tick per window while its frames arrive more than one tick early.

A joiner's input does not wait out the lead. It goes at once, in a frame of
its own for the first tick the joiner knows to be open, and the host places it
in that player's frame for the earliest tick the host has neither ordered nor
(with input delay) agreed and that holds none of its input yet, replacing the
empty frame sent ahead. Input that arrives after that tick was ordered lands
in the next one. Peers learn placed frames only from the host's batches, so
every peer applies the same frames and each input exactly once. A joiner sends
at most one input frame per tick it sees ordered. A frame's turn owner is
checked when its tick is delivered: if the turn moved on meanwhile, every peer
rejects that input the same way.

## Session identity

A session has a fresh nonzero 128-bit identity, a stable host ID, sorted unique
peer IDs, a revision, a resolved seed, a 50 Hz tick rate, an input delay of 0
to 8 ticks, a Victories Required target of 1 to 9 and a controller for each of
2 to 6 teams. A human controller names
one peer; a computer controller names its skill, 1 to 100. Unassigned peers,
including a hosting observer, are spectators. Peer IDs are never reused for a
new player within a session.

The transport binds each connection to an authenticated `PeerId` and passes
that identity to the session layer. A peer ID claimed inside a packet is never
treated as authentication.

Before a match, peers compare a compatibility record:

- protocol version, gameplay rules version, canonical snapshot version and
  replay command codec version
  ([rules versions](FIDELITY_REPORT.md#rules-versions));
- the SHA-256 identity of the computer-player search policy;
- the required match resources, as sorted role IDs, byte counts and SHA-256
  digests (never paths or file contents);
- the digest of the complete initial canonical state.

Mismatched rules, assets and initial state are refused with distinct errors
(`RulesMismatch`, `AssetsMismatch`, `InitialStateMismatch`). Each participant
prepares resources from its own original data; no original file is ever
transferred.

Every peer confirms the fingerprint of the complete current offer, so the
Victories Required target is confirmed with the rest. A
replacement offer must use the same session and host and exactly the next
revision, and clears every ready confirmation. The host starts only when all
listed peers, including spectators, are ready. After the start the
configuration is frozen; a new configuration needs a new lobby journey. Camera
position, zoom and frame rate grant no simulation authority.

## Round series

Victories Required is part of the host's room policy in the lobby roster
(after Teams Per Player, one byte of 1 to 9; the default is 2, as in local
Setup). Changing it is a new roster revision, which clears every readiness.
The offer repeats the frozen target after the camera byte, and a joiner
refuses an offer whose target differs from the frozen roster. Every peer
freezes the target as its own round's series rules, as local play does.

Rematches from the lobby are rounds of one series. Round wins are never
sent: each peer credits the outcome of the match it simulated itself, keyed
by the team's exact team record, and the first team to reach the target wins
the series. Every peer that played the same rounds therefore holds the same
tally and winner. The roster carries one more flag after `started`: whether
the next round continues the host's series in progress (some team has a win
and none has reached the target). The host cannot change the target while
that flag is set. When it is clear, every peer starts a fresh series at the
start. A decided series is shown until the next round starts a new one.

A peer that missed rounds (it joined between rounds, or could not credit a
round from its own Results) shows no tally or winner until the next series.
It never adopts the host's counts. Teams that leave between rounds keep their
wins in the series and count again if the same team returns. A player leaving
during a round ends the session, and with it the series, without a winner.
Leaving the lobby discards the series.

## Framing

Every message starts with `W2NS`, a little-endian `u16` protocol version and a
`u8` message tag:

| Tag | Message | Tag | Message |
| ---: | --- | ---: | --- |
| 0 | Offer | 7 | RecoveryChunk |
| 1 | Ready | 8 | RecoveryConfirm |
| 2 | Start | 9 | ChatRequest |
| 3 | PlayerFrame | 10 | Chat |
| 4 | TickBatch | 11 | Finished |
| 5 | Control | 12 | Pace |
| 6 | HashReport | | |

A player's frame names its session once, then its peer, tick, input delay,
turn owner and actions; its sequence and observed tick follow from those. A
tick batch carries its tick, the input delay and, per player, only the newly
agreed frame's peer, owner and actions. The frames a batch delivers are never
resent: every peer already holds them from an earlier batch (or, without input
delay, from the same one). An idle two-player tick is 53 bytes and an empty
frame 46. A joiner's frame with actions is input for the host to place; an
empty frame for a tick its input already took is absorbed.

`Pace` goes from the host to one joiner: its session identity and a signed
byte, the fewest ticks that joiner's frames ran ahead of the ticks the host
ordered over the last 16-tick window, or -1 when the host waited for them. It
is 32 bytes, sent only when the lead should change, and never enters lockstep
state.

Integers are little-endian and booleans are exactly 0 or 1. Unknown tags,
other versions, truncation and trailing bytes are rejected. Payloads contain no
compression, embedded assets, pointers, native structures or executable data.
The lobby uses its own messages for admission (challenge and password proof),
room policy, players' own teams, Nation and the host's waiting-for-players
list.

## Limits

A whole message is at most 16 KiB, checked before decoding. Count prefixes are
checked before allocation: at most 8 peers, 6 teams, 32 required asset roles,
8 player frames per delivery and 8 actions per frame. One action is at most 17
bytes and uses the replay `Action` codec unchanged. Each tick holds at most
one input frame per player, placed within the 32-tick window. Host and replica ingress
also check the session, revision, connection identity, team owner, tick,
sequencing and current phase; a message that parses grants nothing by itself.

## Control, integrity and endings

Control messages carry pause and resume, peer disconnect or timeout, confirmed
same-identity reconnection, and the end reasons: host left, host connection
lost, simulation failure, match complete, capacity reached and player
unavailable. Host departure or loss stops the match in place; there is no host
election or authority transfer.

Peers report state hashes every 16 ticks. The first disagreeing window stops
the match for the divergent peer and produces a compact desync capture. A
reconnecting peer is rebuilt from a chunked recovery snapshot and confirms the
recovered state before resuming.

## Finished acknowledgement

`Finished` carries the session identity, revision, peer and next tick, and no
commands, results or state. A participant sends it only after its own runtime
has committed the final tick. The host accepts it only from that authenticated
player for the current session, revision and exact final tick, then relays it;
joiners accept only host-relayed notices for known peers. Spectators never
hold up the ending.

The match result freezes gameplay immediately. The end-of-match presentation
then waits up to 1000 presentation visits for finished or disconnected peers,
holds for 250 visits and fades out before Results, following the original
timings. These visits are local 50 Hz presentation steps, not extra simulation
ticks, and they never change the final state, inventory, random numbers or
winner. A host leaving or losing its connection ends the session immediately
instead.
