# Developer guide

This guide covers the architecture, building, checks and release packaging.
Contribution rules are in [CONTRIBUTING.md](../CONTRIBUTING.md), and the
[support matrix](SUPPORT_MATRIX.md) records what is supported.

## Toolchain and build

- **Rust.** [`rust-toolchain.toml`](../rust-toolchain.toml) pins Rust 1.98.0
  with rustfmt and clippy. The workspace uses edition 2024, resolver 3,
  `unsafe_code = "forbid"` and Clippy warnings ([Cargo.toml](../Cargo.toml)).
- **Client platform.** `w2-client` includes windowing, audio and controller
  input. On Linux it links ALSA and udev (`libasound2-dev` and `libudev-dev`
  on Debian and Ubuntu). The client builds only for desktop Linux, Windows and
  macOS.
- **Windows.** Install Rust with `rustup-init.exe` and accept its default
  `x86_64-pc-windows-msvc` host; it offers the Visual Studio Build Tools, whose
  linker and Windows SDK are the only native requirement. No other C compiler
  or system library is needed, and the build, Clippy, test and policy commands
  in this guide work unchanged (use `py -3` or `python` for `python3`). The
  release-tool unit tests model the Linux and macOS release hosts and run on
  Linux only. The `x86_64-pc-windows-gnu`
  toolchain also builds. Clone with Git as usual: `.gitattributes` keeps LF
  line endings, which the policy and release checks compare byte for byte.
  Tests that need Unix symlinks or FIFOs are compiled out.
- **Python.** The policy and release tools need Python 3.12 or later and no
  third-party packages.

| Crate | Responsibility |
| --- | --- |
| `w2-sim` | Deterministic match rules: movement, projectiles, damage, turns and RNG. Dependency-free and `no_std`; no filesystem, rendering, networking or wall clock. |
| `w2-terrain` | Deterministic terrain generation from decoded inputs and an isolated RNG (`no_std`). |
| `w2-replay` | Canonical replay commands, snapshots and first-difference reports (`no_std`). |
| `w2-net` | Transport-independent session, lobby, chat and lockstep protocol (`no_std`); opens no sockets. |
| `w2-formats` | Bounded readers for the original archive, image, terrain, scheme and text formats. |
| `w2-assets` | Bounded byte reads and a case-aware directory index over a user-supplied data folder. |
| `w2-content` | Recovered frontend numeric and generation-random helpers (`no_std`). |
| `w2-app` | Platform-free navigation, retained drafts, editor transactions and cancellable previews. |
| `w2-render` | Host-independent indexed drawing and line rasterisation (`no_std`). |
| `w2-ui` | Game-owned drawing, controls, focus, GPU presentation and native accessibility. |
| `w2-update` | Release updates: finds the newest GitHub release, checks its archive's SHA-256 and swaps the client in place, or hands a checked MSI to `msiexec` for an MSI install, or a checked `.deb`/`.rpm` to the package manager under `pkexec` for a package install (the client's only process launches, all in `w2-update/src/msi.rs`). |
| `w2-platform` | Audio output and decoding, audio settings and controller input. |
| `w2-client` | The desktop client: frontend, setup, match runtime, editors, missions and network transport. |
| `tools/asset-inspect` | `w2-asset-inspect`: read-only inspection of archives, terrain, themes and resource profiles. |

Run the client against your original data:

```sh
cargo run -p w2-client -- --asset-root /path/to/original-data
```

[`scripts/play.sh`](../scripts/play.sh) runs the same command against
original data placed at `game/` in the checkout, with its own target directory
and one build job. The source export and release tools exclude `game/`; never
publish original data.

## Architecture

The client is layered so that gameplay never depends on presentation, the
platform or the network:

- **Simulation.** `w2-sim` advances the match in fixed ticks from explicit
  ordered commands and explicit random state. It has no dependencies and is
  `no_std`; [`client_policy.py`](../tools/reference/client_policy.py)
  rejects any dependency, build script or host import. Authoritative state
  uses integer and 16.16 fixed-point words. The single floating-point helper
  (an angle and sine series) uses only basic IEEE-754 operations with
  truncating conversion, no `libm` and no fused multiply-add, so results are
  identical on x86-64 and ARM64.
- **Pure helpers.** `w2-terrain`, `w2-replay`, `w2-net`, `w2-content` and
  `w2-render` are also `no_std` and take explicit inputs. Replays and network
  sessions compare canonical state projections and SHA-256 digests, so any
  divergence is reported at its first tick and field.
- **Data.** `w2-formats` parses the original formats with explicit size limits;
  `w2-assets` reads them from the user's data folder. Nothing writes to that
  folder.
- **Application state.** `w2-app` models navigation (Home, Setup, editors,
  Match, Results, Multiplayer), the retained match draft, editor commit and
  cancel, the frozen session handed to the match, and cancellable preview jobs
  whose stale results are ignored. It has no filesystem, thread, clock, random
  or platform dependency.
- **Presentation.** `w2-ui` is the game's own UI toolkit: winit owns the window
  and input, wgpu draws ordered textured geometry (with indexed palette
  expansion on the GPU), and AccessKit exposes the native accessibility tree.
  `w2-platform` owns audio output and controllers.
- **Client.** `w2-client` composes these into one window. Its fixed-step host
  feeds accepted input to the match core at the tick rate; the HUD, camera,
  audio and network layer read authoritative state but never advance it. A
  match therefore plays identically at any frame rate.

### The menu

The frontend has two presentations over the same state. The modern menu
(`w2-client/src/desktop/menu/`) draws a full-window parchment-and-crimson UI
over a live battlefield. The original screens (`desktop/frontend_ui/` and the
editors) draw the 636×431 canvas. With the modern menu on, every frontend page
is modern, including the first-run Welcome, Results with its Full report, and
the match's Escape menu; the original screens draw only the match itself and
action-replay playback. Settings → Display → **Classic menus** switches to the
original screens.

- `menu.rs` holds the screen stack and dispatch. Play, Online, Missions and
  the Workshop's editors draw views the shell already owns (Setup,
  Multiplayer, the Play view's missions, Library features), so both
  presentations share one source of truth.
- `theme.rs`, `widgets.rs`, `focus.rs` and `chrome.rs` are the kit: the
  palette, paint primitives, widgets, one spatial focus model for mouse,
  keyboard and controller, the top and prompt bars, and modals.
- Every image is derived at startup from the player's files; see
  [MENU_ART_RECIPES.md](MENU_ART_RECIPES.md). The menu prefers the Lilita One
  and Nunito fonts when installed and otherwise uses a heavy system face.
- Every saved choice loads through `DesktopShell::configure_user_storage`.
  The Play setup (roster, worms, wins, schemes, generated landscape) is
  remembered by `frontend_ui/setup/memory.rs`, which saves on change from
  either Setup and restores once Setup's own defaults are in place.
- Unit tests run with the modern menu disabled (`MenuUi::enabled`), so the
  original screens' acceptance journeys are unchanged.
- On first run the title leads to `onboarding.rs`, the one-time Classic or
  Modern controls choice; `menu-v1.conf` records it as made. Installs whose
  controls already differ from the built-in default skip it.
- `OPENCAN_MENU_SCREEN=hub|play|online|missions|teams|workshop|settings|onboarding`
  opens that screen at launch. Use it to render a screen headlessly, for
  example under Xvfb.

## Validation

Start with the headless desktop workflow:

```sh
cargo test --locked -p w2-client desktop_workflow
```

It drives the actual root widgets and worker through data selection, team and
scheme imports, editors, a normal match, Results, rematch and recovery of saved
content after restarting. It uses synthetic files and needs no window, GPU or
audio device. The first run still compiles the desktop dependencies.

These are the checks CI runs (see `.github/workflows/ci.yml`). On Linux they
need the system libraries listed above. CI also runs Clippy for the MinGW
target `x86_64-pc-windows-gnu`; the tests are not run for Windows. The `ci`
profile is the dev
profile without debuginfo or the optimised `w2-sim`, `w2-ui` and `w2-client`
builds that the dev launch needs, so the workspace tests build about four times
faster with the same assertions.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --profile ci -- -D warnings
cargo test --locked --workspace --profile ci
python3 -m unittest discover -s tools/reference/tests
python3 tools/reference/client_policy.py
python3 tools/reference/doc_links.py
```

Use `cargo test -p w2-sim` for a quick simulation check. On a shared
machine, `CARGO_BUILD_JOBS` and `RUST_TEST_THREADS` limit parallelism.

The client keeps a small set of integration and failure-boundary tests beside
the desktop workflow: projectile damage and rollback, network agreement and
resynchronisation, worker cancellation and stale results, and corrupt or
interrupted saved content. Lower-level crates retain their focused format,
simulation and protocol checks. Prefer extending an existing journey or a
compact input table over adding tests for individual UI controls, forwarding
methods or fixture details.

- `client_policy.py` pins every crate's direct dependencies, bounds per-file
  source size, forbids process-launch APIs and source inclusion, and keeps
  `w2-sim`, `w2-net`, `w2-terrain`, `w2-content` and `w2-replay` `no_std`
  without host imports.
- `doc_links.py` checks relative links and heading anchors in the root README
  and every top-level docs page, the guides' required sections, and that the
  [documentation index](README.md) lists every page. Add new pages to the
  index.

Public test fixtures must be synthetic. Tests that need original data use a
local installation and never copy it into the repository.

## Reference tooling

`tools/reference/` holds standard-library Python scripts for repository policy
and releases; none executes original game files. Their tests live in
`tools/reference/tests/`.

| Script | Use |
| --- | --- |
| `client_policy.py` | Dependency and capability boundaries |
| `doc_links.py` | Documentation links and required sections |
| `export_source.py` | Export the allowlisted source tree |
| `release_policy.py` | Check a client staging directory |
| `release_inspect.py` | Inspect a source export or packaged archive without extracting it |
| `release_pipeline.py` | Build, stage, package and inspect one committed revision |
| `package_preview.py`, `package_macos.py` | Package a checked Linux build or an unsigned macOS app |
| `package_installers.py` | Build deb, rpm, msi or dmg installers from a checked archive |
| `verify_installation.py` | Check a platform's release files, install each package and start the client |
| `linux_sysroot.py` | Prepare the pinned, signature-verified Ubuntu sysroot for Linux release links |

[`w2-asset-inspect`](../tools/asset-inspect) checks original data files
read-only, for example:

```sh
cargo run -p w2-asset-inspect -- --asset-root /path/to/data Data/Gfx/Gfx.dir --summary --check-images
```

## Release packaging

Every release archive contains exactly the client, the root `README.md` and
`THIRD_PARTY_NOTICES.md`; the [release allowlist](RELEASE_ALLOWLIST.md) defines
and enforces this. The in-game updater depends on the published names: it
follows `releases/latest` to the newest `v<version>` tag, then downloads
`opencan-<version>-<platform>.tar.gz` (Linux) or `.zip` (Windows, macOS) with
its `.sha256` from that release, or `opencan-<version>-windows-x86_64.msi` for
an MSI install, or `opencan-<version>-linux-x86_64.deb`/`.rpm` for an install
the `opencan` package owns at `/usr/bin/w2-client`. Keep those names if the
packaging changes.
Build one with the pipeline:

```sh
python3 tools/reference/release_pipeline.py <commit> <workdir> --platform linux --verify-checkout
python3 tools/reference/release_pipeline.py <commit> <workdir> --platform windows --repeat
```

| Platform | Archive | Notes |
| --- | --- | --- |
| Linux x86_64 | Deterministic `.tar.gz` | Needs glibc 2.35 or newer plus `libasound.so.2`, `libudev.so.1` and the usual graphics and window drivers. |
| Windows x86_64 | Deterministic `.zip` | Cross-built for `x86_64-pc-windows-gnu`; reproducible for a fixed build root. No MinGW runtime DLL or DirectPlay dependency. |
| macOS | Unsigned `OpenCan.app` in a `.zip` | Needs a macOS host, or on Linux an Apple SDK in `SDKROOT` and a Darwin linker (`release.yml` drives `ld64.lld` through clang); pass `--platform macos --target aarch64-apple-darwin` (or `x86_64-apple-darwin`). |

To keep the Linux glibc requirement at 2.35, prepare the verified Ubuntu
22.04 sysroot and link against it:

```sh
python3 tools/reference/linux_sysroot.py <sysroot-dir>
python3 tools/reference/release_pipeline.py <commit> <workdir> --platform linux --linux-sysroot <sysroot-dir>
```

The pipeline then refuses an executable that imports glibc symbols newer than
2.35. No sysroot library is bundled.

**Release CI.** [`release.yml`](../.github/workflows/release.yml) runs the
pipeline for Linux x86_64 (against the sysroot), Windows x86_64
(cross-built), macOS Intel and macOS Apple Silicon, all with `--repeat`. It
does not rerun the test suite, so tag a `main` commit whose CI passed.
In the version bump, rename `## Unreleased` in [`CHANGELOG.md`](../CHANGELOG.md)
to `## <version> — <date>` and copy the file into the What's new notes in
`crates/w2-client/src/desktop/menu/changelog.rs`; a test fails until they match. It builds deb and rpm, a DMG for each Mac and an MSI, then runs
`verify_installation.py` for each platform. The Linux packages are also
installed and started in Ubuntu 22.04 and Fedora containers. Pushing a tag `v<workspace version>` (optionally with a
pre-release suffix, published as a prerelease) publishes every archive,
installer, `.sha256` and provenance file as a GitHub release. A manual run
builds `<version>-dev.g<commit>` artifacts without publishing. Select **Sign
and verify Windows and macOS packages** to test release signing on a manual run.
Cross-builds run on the project's self-hosted Linux runners (label `wormies`).
The scripts in
[`tools/ci`](../tools/ci) skip packages that are already installed and keep
each job's Cargo target, the Linux sysroot and the macOS SDK beside the
checkout, so later runs reuse compiled dependencies and downloads.

- macOS is cross-built with clang and `ld64.lld` against a macOS SDK fetched
  from a pinned, checksummed URL; the SDK never enters an artifact. Apple
  Silicon clients carry the linker's ad-hoc signature. C in dependencies
  (`ring`) needs `CC_<target>` set to the same clang with `--target` and
  `-isysroot`, and `AR_<target>=llvm-ar`, as `release.yml` does. The unsigned
  preview path checks Mach-O headers and signature pages on Linux and uses
  `genisoimage` to build the DMG.
- The unsigned MSI preview is built with msitools' `wixl` (0.103 or newer) in
  [`tools/ci/msi.Dockerfile`](../tools/ci/msi.Dockerfile). Off
  Windows, verification extracts it with `msiextract` and checks its files
  and Start menu shortcut. The signed release uses WiX 3 on Windows and
  verifies installation, startup and uninstall.

CI runners are exempt from the `CARGO_BUILD_JOBS=1` slot rule.

| Platform | Portable | Installer |
| --- | --- | --- |
| Linux x86_64 | `.tar.gz` | `.deb`, `.rpm` |
| Windows x86_64 | `.zip` | `.msi` |
| macOS x86_64, aarch64 | `.zip` (app) | `.dmg` |

**Installing.** Extract the archive into a writable application folder that is
not inside the original data, then run
`./w2-client --asset-root "/path/to/Worms 2"` (or
`w2-client.exe --asset-root "C:\Games\Worms 2"`), or choose the folder in
Settings. On macOS, run the app and choose the folder, or start
`OpenCan.app/Contents/MacOS/w2-client` with `--asset-root`.

**Upgrading.** Replace the application files. Settings and user content stay
in the user folder (`$XDG_CONFIG_HOME/opencan` or `~/.config/opencan` on Linux,
`%APPDATA%\opencan` on Windows, `~/Library/Application Support/opencan` on macOS;
existing `worms2` folders from earlier releases continue to be used automatically)
and are never migrated or removed by packaging. Keep `THIRD_PARTY_NOTICES.md`
beside the client.

**Release signing.** Tagged releases require the Windows and macOS signing
jobs to pass. Windows uses Daccord's Certum SimplySign credentials
(`SIMPLYSIGN_USER` and `SIMPLYSIGN_TOTP_SECRET`) to timestamp and sign both the
portable executable and the MSI. The timestamp URL defaults to Certum's
`http://time.certum.pl` and can be set with the `WINDOWS_TIMESTAMP_URL`
repository variable. macOS uses Daccord's Developer ID certificate
(`DEVELOPER_ID_CERT_P12`, `CERT_P12_PASSWORD`, `APPLE_TEAM_ID`) and App Store
Connect notary credentials (`ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8_BASE64`).
The app uses hardened runtime and carries a stapled ticket in both the ZIP
and DMG. The DMG has its own signature and ticket. The native jobs regenerate
checksums and archive provenance after signing and record the final installer
hashes. The `client` provenance entry records the reproducible build input.
