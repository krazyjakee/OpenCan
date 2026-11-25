<p align="center">
  <img src="docs/art/opencan-banner.svg" alt="OpenCan: a modern, unofficial worms rebuild" width="720">
</p>

# OpenCan

A modern port of Worms 2 (1997), written in Rust, named for opening a can of
worms. One desktop client covers the frontend, setup, hotseat and computer
matches, missions, editors, action replay and networked play.

> [!IMPORTANT]
> **No copyrighted art or assets are in this repository.** OpenCan is an
> engine only. You need your own original copy of Worms 2: the client reads
> the game data from your installation and does not work without it.

## Features

- **All-in-one desktop client:** covers the original game, frontend, terrain
  generator and sound bank editor in a single native executable.
- **Faithful deterministic simulation:** integer and fixed-point gameplay rules
  matching the original English GOG executable, producing byte-identical
  replays across x86-64 and ARM64.
- **Single-player and hotseat:** local hotseat for up to six teams, computer
  opponents (Easy, Good, Hard, or skills 1–100), all 45 missions, and in-match
  action replays.
- **Networked multiplayer:** versioned lockstep play over ENet with an optional
  Noray relay and nohub lobby browser (direct LAN/UDP and private invite codes
  supported; no port forwarding needed with the relay).
- **Modern and classic UX:** live battlefield menus (with optional classic
  original menus), Classic (default) and Modern keyboard/mouse presets, native
  controller support, screen-reader accessibility, and built-in team, option,
  weapon, terrain and sound bank editors.
- **In-game updates:** checks GitHub Releases, verifies SHA-256 checksums, and
  updates portable archives, Windows MSI installs and Linux `.deb`/`.rpm`
  installs without touching your settings or original game data.

## What you need

- Your own original Worms 2 data. The minimal set is `Data/Gfx/Gfx.dir`,
  `Data/land.dat` and `Weapons/Worms.wep` under their original directory
  names. The English GOG edition is the reference; other editions are
  untested.
- Linux x86_64 with Vulkan or OpenGL, glibc 2.35 or newer, ALSA and udev;
  Windows x86_64; or macOS 11 or newer on Apple Silicon or Intel.

No original executable, launcher, DLL or Wine prefix is needed to play. The
client never starts the original programs. If `frontend.exe` is present, it
imports the original menu artwork from it once; otherwise it shows plain
menus.

## Download and install

Download the latest release from
[GitHub Releases](https://github.com/krazyjakee/OpenCan/releases/latest)
(every archive and installer has an adjacent `.sha256` checksum):

- **Windows (x86_64):**
  - **Installer (`.msi`):** signed per-user installer that adds a Start Menu
    shortcut and supports in-game updates.
  - **Portable (`.zip`):** extract `w2-client.exe`, `README.md` and
    `THIRD_PARTY_NOTICES.md` into an application folder.
- **macOS (11+, Apple Silicon and Intel):**
  - **Disk image (`.dmg`):** signed and notarized disk image containing
    `OpenCan.app`; drag it into `/Applications`.
  - **Portable (`.zip`):** extract the bundle or client files into an
    application folder.
- **Linux (x86_64):**
  - **Native packages (`.deb`, `.rpm`):** install with your system package
    manager (`apt`, `dnf`, `zypper`, `dpkg`, or `rpm`); supports in-game
    updates via `pkexec`.
  - **Portable (`.tar.gz`):** extract `w2-client`, `README.md` and
    `THIRD_PARTY_NOTICES.md` into an application folder.

Keep your original Worms 2 data in its own folder and start OpenCan. On first
run, the Welcome screen asks for your game data: choose **Locate game…** and
select your Worms 2 folder. You can also pass the data folder directly:

```sh
./w2-client --asset-root "/path/to/Worms 2"
```

```text
w2-client.exe --asset-root "C:\Games\Worms 2"
```

Then choose **Play → Local hotseat setup → Start match**, or one of the quick
matches on the Home screen.

Settings, teams, schemes, terrains and progress are stored outside the install
and original data folders (existing `worms2` folders from earlier releases are
kept automatically):

- **Windows:** `%APPDATA%\opencan`
- **macOS:** `~/Library/Application Support/opencan`
- **Linux:** `$XDG_CONFIG_HOME/opencan` (or `~/.config/opencan`)

OpenCan checks for updates on startup and can update portable, MSI and
`.deb`/`.rpm` installs in place ([updates](docs/PLAYER_GUIDE.md#updates)). To
upgrade a portable copy manually, replace the three application files
(`w2-client` or `w2-client.exe`, `README.md` and `THIRD_PARTY_NOTICES.md`);
your settings and content stay where they are
([storage](docs/PLAYER_GUIDE.md#storage)).

## Known limitations

- Only Linux on X11 is fully verified. Windows has been tested under Wine but
  not yet on real Windows hardware; Wayland, physical controllers, Steam Deck
  and screen readers other than Orca are not yet verified.
- Networking uses this project's own protocol over ENet, with an optional
  Noray relay, instead of DirectPlay, so it cannot connect to the original
  game. IPX is shown but disabled. Networking is tested automatically on
  Linux and Windows only.
- All 45 missions load, start and retry; 42 have verified winning paths.
- Saved action replays (`*.w2replay`) live in your settings folder under `replays/` and can be loaded back into matching sessions.
- The original movies are not played, and music plays from
  `music/TrackNN.ogg` (or `music/TrackNN.flac` when present) instead of CD audio.

## Build from source

The toolchain is pinned to Rust 1.98.0 by `rust-toolchain.toml`. On Linux,
install the ALSA and udev development packages (`libasound2-dev` and
`libudev-dev` on Debian and Ubuntu). On Windows, install Rust with rustup's
default MSVC toolchain and the Visual Studio Build Tools it offers; nothing
else is needed ([Windows details](docs/DEVELOPER_GUIDE.md#toolchain-and-build)).
Then run the client:

```sh
cargo run -p w2-client -- --asset-root /path/to/original-data
```

For a quick end-to-end check of setup, editors, a match, rematch and saved
content (using synthetic data, without a window or audio device):

```sh
cargo test --locked -p w2-client desktop_workflow
```

Run all checks with:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 -m unittest discover -s tools/reference/tests
python3 tools/reference/doc_links.py
```

## Documentation

- [Documentation index](docs/README.md)
- [Player guide](docs/PLAYER_GUIDE.md): controls, editors, missions and
  networking.
- [Recovery guide](docs/RECOVERY_GUIDE.md): what to do when something fails.
- [Support matrix](docs/SUPPORT_MATRIX.md): what is supported, and known
  differences from the original.
- [Developer guide](docs/DEVELOPER_GUIDE.md) and
  [contribution guidelines](CONTRIBUTING.md).
- [Security policy](SECURITY.md): private vulnerability reporting and scope.

## Original game data and licences

OpenCan is not affiliated with or endorsed by Team17. Worms 2 and its data
belong to their rights holders.

This repository and its releases contain no original binaries, artwork,
audio, levels or decoded assets, and the release tools reject them. Everything
you see and hear in a match comes from the copy of Worms 2 you point the client
at. The only artwork here is the OpenCan [logo](docs/art/opencan-banner.svg)
and [icon](docs/art/opencan-icon.svg), which are original to this project.

The OpenCan source code and artwork are released under the
[MIT License](LICENSE).

Every client package includes
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). It identifies the
unmodified MPL-2.0 audio libraries, their exact versions and source downloads,
and includes the full licence text. Keep it beside the client when upgrading.
