# Support matrix

This page is the single statement of what the client supports. Anything not
listed as supported here is unsupported, even if it builds. Items that need a
person to judge them (listening, physical devices, play feel) are listed as not
yet tested.

## Platforms

| Platform | Status |
| --- | --- |
| Linux x86_64, X11 | **Supported.** The packaged client runs a full offline journey (Setup, match, Results, rematch) from an empty install with Vulkan (hardware and Mesa software drivers) and OpenGL. Needs glibc 2.35 or newer. Orca screen reader verified. |
| Linux x86_64, Wayland | Starts and closes under a headless compositor with Vulkan and OpenGL; full play is untested. |
| Windows x86_64 | Reproducible cross build. The release workflow signs the executable and MSI with Authenticode and checks installation and startup on Windows. It runs under Wine/Proton with Vulkan, DirectX 12 and OpenGL. Under Wine, activating Settings can crash inside the Windows accessibility (UI Automation) layer, including in AccessKit's own example. |
| macOS 11+, Apple Silicon and Intel | Reproducible cross build. The release workflow signs the app and DMG with Developer ID, notarizes them and checks startup on macOS for each architecture. Full gameplay testing on macOS is pending. |
| Linux ARM64 | Not released. Simulation replays produce byte-identical results to x86-64 under `qemu-aarch64` emulation; physical ARM64 hardware is untested. |
| Steam Deck | Automated checks only: controller navigation at 1280×800, a HUD anchored to the 16:10 edges, on-screen keyboard text entry and suspend handling. Not yet run on a physical Deck. |

Physical GPUs, high-DPI displays and frame rates on real displays are not yet
broadly verified. A match plays identically at 30, 60, 144 and 240 rendered
frames per second.

### Performance

On the Linux X11 test host, with the release build, ordinary match frames fit
a 6.94 ms budget (144 Hz) at p99 at 960×720, and simulation ticks with 8 to 18
worms take 1 to 2 ms at p99. Computer-turn planning is the exception: at
2560×1440 its frame callback reached 43 ms at p99, above every frame target.
These are measurements on one host, not hardware promises.

## Consoles

No console is supported, and none is implied. Console releases need platform
SDK access and certification work that this project has not done. The client
refuses to compile for any target other than desktop Linux, Windows and macOS.

## Gameplay coverage

| Area | Status |
| --- | --- |
| Hotseat matches | Supported: up to six teams of 1 to 8 worms, deaths, Results, rematch and multi-round series. |
| Supplied option and weapon schemes | All four supplied scheme pairs and the frontend defaults work. |
| Computer opponents | Supported: Easy, Good, Hard and skills 1 to 100, in hotseat and computer-only matches. |
| Missions | All 45 load, start, retry and replay; 42 have verified winning paths. Missions 20, 37 and 45 have not yet been completed in testing, and full progression through all three difficulty tracks is untested. |
| Editors | Teams, options, weapons, terrain and sound banks. |
| Accessibility | Keyboard-only play at 100% and 200% UI size; Orca on Linux. Windows and macOS screen readers are untested. |
| Networking | Automated localhost ENet and lobby tests on Linux and Windows. Noray and nohub are checked by hand only. Not play-tested on real networks; macOS untested. |
| Action replay | Supported in matches; action replays can be saved to and loaded from `replays/*.w2replay` in user storage. |
| Audio and music | Real audio output on Linux, including startup with no audio device. Not yet checked by ear. |
| Original data | The English GOG installation. Other editions and code pages are untested. |

## Known differences

- **Data and storage.** The client reads original data from a folder you
  choose and keeps everything else in its own settings folder
  ([storage](PLAYER_GUIDE.md#storage)). Music plays `music/TrackNN.ogg` (or
  `music/TrackNN.flac` when present) instead of CD audio. The supplied movies
  are not played.
- **Controls.** Controls are remappable across keyboard, mouse and controller;
  the original layout is the default preset. There is no mouse-following target
  cursor: the operating-system pointer is hidden over the battlefield and shown
  over panels and menus, and a click chooses a map target.
- **Networking.** The original DirectPlay transport is replaced by this
  project's own versioned protocol over ENet, with an optional Noray relay
  ([network protocol](NETWORK_PROTOCOL.md),
  [network transport](NETWORK_TRANSPORT.md)). The client cannot play against
  the original Worms 2 executable, and needs neither DirectPlay nor the
  original online service directory. IPX is shown but disabled. Chat follows
  the original commands and language filter, and keeps the original 70-byte
  Windows-1252 message limit. Host loss ends the session; there is no host
  migration.
- **Replays.** Saved action replays use OpenCan's versioned `W2REPLAY` format (`replays/*.w2replay` in user storage) rather than an original Worms 2 file format.
- **Rules.** Where the printed manual and the original executable disagree,
  the client follows the executable. The
  [fidelity report](FIDELITY_REPORT.md#accepted-differences) lists these
  cases.
