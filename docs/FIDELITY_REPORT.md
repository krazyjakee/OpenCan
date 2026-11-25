# Fidelity report

This report states how closely the Rust client matches the original game, how
that is checked, and where it deliberately differs.

The port is behavioural. It aims to reproduce the original's gameplay
arithmetic, random-number order, collision and discrete outcomes exactly, and
to read and write the original external data formats compatibly. It does not
reproduce the original executable's memory layout, ABI or internal storage.
Presentation (window, fonts, scaling) may differ where that does not change
gameplay.

## Reference build

All comparisons target one installation of the English GOG release. Its
executables are identified by SHA-256:

| File | SHA-256 |
| --- | --- |
| `worms2.exe` | `5896fabf950b38f857ce0b256508dbc80f462e305101eafe6cf6b3dcfa9bbd6a` |
| `frontend.exe` | `6339de5dcdcab8e5efe532ea427570077386ccffd93de02414899a1a34595d57` |
| `Binaries/Landgen.exe` | `bda1c89f8144e1f8c2d978ea0de4a71dd44d844f375fda12a2aa61b4398f303f` |
| `Data/Wav/BankEditor.exe` | `a8eb8e9904ca38a4cc38aa5f38003101057818313be7bb87f413ab5e1f1adf7e` |

Scheme rules come from the supplied files: four option and four weapon schemes,
plus the frontend's built-in defaults. Other releases and patch levels are not
compared.

One rule departs from the original on purpose. Schemes fill unused words with
`0xE0E0E0E0`, and the original keeps that word's low byte, so an unset Override
fuse would be a fixed 224 s fuse. OpenCan reads it as no override. No supplied
scheme has such a word.

## Rules versions

Replays, network sessions and recorded traces are bound to these versions.
Any incompatible change to gameplay or command admission must bump the
matching version, so mismatched builds refuse each other instead of diverging.

| Version | Value | Meaning |
| --- | --- | --- |
| `NORMAL_NETWORK_RULES_VERSION` | 27 | Gameplay and command-admission rules |
| `SNAPSHOT_VERSION` | 37 | Canonical state projection schema |
| `w2_replay::FORMAT_VERSION` | 1 | Replay command codec |
| `w2_net::PROTOCOL_VERSION` | 11 | Session protocol |

Networked peers also compare the computer-player search identity and the
hashed match resources before a session starts
([rules identity](../crates/w2-client/src/network_session/identity.rs)).

## Compatibility corpus

Fidelity is held in place by the workspace test suite. Its regressions fall
into two kinds:

- **Recovered behaviour.** Tests that pin a table, constant or rule recovered
  from the original program: weapon and scheme fields, movement and collision
  steps, damage, random-number draws and their order, terrain generation and
  the frontend's own defaults.
- **Exact determinism.** Tests that replay matches and network histories and
  require identical canonical state, replay bytes and state hashes.

During development, recovered behaviour was compared tick by tick with private
captures of the reference build. Those captures are original-derived and are
not distributed; every public fixture is synthetic, and no test needs the
original executable.

## Missions

All 45 mission bundles load, start, reach a failure, Results, retry and a full
canonical replay. 42 missions have verified winning paths that replay
identically and grant progress credit once. Missions 20, 37 and 45 have not yet
been won in testing, and full progression through the three difficulty tracks
is unverified.

## Presentation tolerance

Tolerances exist only in presentation comparisons:

- pointer picking round-trips within 128 units of 16.16 fixed point;
- UI geometry allows a few f32 units in the last place;
- native editor controls allow a 7-pixel tolerance.

Simulation, damage and random numbers are compared byte for byte: replay
verification uses `w2_replay::first_difference` on the canonical projection,
and network peers compare exact state hashes.

The retained network integration tests require host and joiner results to
agree and deliberately corrupt a joiner's state to verify divergence detection
and recovery from agreed history. The replay crate separately checks exact
field differences and canonical encoding.

The simulation uses integer and 16.16 fixed-point arithmetic. Its one
floating-point helper (an angle and sine series) uses only basic IEEE-754
operations with truncating conversion, no `libm` call and no fused
multiply-add, so it gives identical results on x86-64 and ARM64. Replays
compared between the two architectures produce identical final digests.

## First-divergence diagnostics

Every exact comparison reports where two runs first differ:

| Comparison | Report |
| --- | --- |
| Canonical replay | `ReplayDivergence`: tick, named field, byte offset, expected and actual bytes |
| Network sessions | The first divergent 16-tick hash window, then a compact desync capture |
| Recovered-behaviour tests | The first divergent row, word or stream in the assertion message |

## Accepted differences

Where the printed manual and the original executable disagree, the client
follows the executable:

| Subject | Manual | Client (as the original executable) |
| --- | --- | --- |
| Starting energy | Mentions 500-health games | 1 to 200 in Setup |
| Turn time | 15 seconds to 2 minutes | 15 to 90 seconds |
| Holy Hand Grenade | Fixed 3-second fuse, impact-only description | Uses the weapon file's primary timer, then a secondary timer once the grenade stops moving |
| Jumping | Return, Return twice, Backspace | Same keys in the classic preset; the backward jump is accepted during the jump wind-up rather than by a double-click time |

Out-of-range values in a scheme file (such as 500 health or a 120-second turn)
are kept losslessly when the file is read, but Setup rejects them rather than
clamping. No compatibility mode adds the manual's ranges.

Other deliberate differences:

- **Controls and pointer.** Controls are remappable; the original layout is the
  default. There is no mouse-following target cursor: the operating-system
  pointer is hidden over the battlefield and shown over panels, menus and
  replay controls, and a click chooses a map target.
- **Cheat words.** The original reads typed cheat words only when the scheme
  enables secret weapons, and accepts `**redblood**` online. The client
  accepts all seven in every local match outside missions, whatever the
  scheme, and none online. Letters typed as controls before a word's opening
  `**` do not spoil it, and a word's letters do not reach the letter-bound
  controls.
- **Storage and music.** User data lives in a settings folder outside the game
  data, and music plays from `music/TrackNN.ogg` (or `music/TrackNN.flac` when
  present) instead of CD audio.
- **Networking.** ENet with an optional Noray relay replaces DirectPlay; the
  client cannot connect to the original executable. IPX is disabled and there
  is no service-wide lobby chat.
- **Unowned animal weapons.** In the original, an animal weapon with no owning
  worm reads an uninitialised stack value, a state that normal play does not
  reach. The client does not emulate that undefined value.
- **Slope poses.** If the sprite archive lacks a registered uphill or
  downhill row, the worm keeps its flat pose on slopes. Original archives
  contain every row.
- **Weapon identities.** All 49 original weapon descriptors stay distinct. The
  client does not infer aliases or hidden entries that the original data does
  not establish.

## Known gaps

- **Computer players:** whole-turn scheduling and the weighted selection of
  the winning plan are not compared against the original.
- **Terrain generation:** only eight generator request profiles were compared
  with the original.
- **Frontend:** there is no automated pixel comparison with the original menus.
- **Missions:** winning paths for missions 20, 37 and 45.
- **Platforms:** cross-architecture replay equality is checked under ARM64
  emulation only; physical ARM64, Windows and macOS replay runs are open.
