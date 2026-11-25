# Source and release allowlists

Original Worms 2 binaries, artwork, audio, movies, decoded assets, recordings
and analysis output must never enter public source or a release. Two explicit
allowlists enforce this, and the tools in `tools/reference/` check every
artifact against them without executing it.

## Source export

[`export_source.py`](../tools/reference/export_source.py) copies an allowlisted
source tree into a new directory outside the repository: the root manifests,
README, contribution guide, licence and third-party notices, `scripts/play.sh`,
and the `crates/`, `tools/` and `docs/` trees, limited to source, configuration,
shader and documentation suffixes plus the project's own SVG artwork. It rejects symbolic links and excludes
`game/`, ignored local output, caches, binaries, media and artwork.

## Client stage

A client release contains exactly three regular files:

- the client, `w2-client` on Linux and macOS or `w2-client.exe` on Windows,
  built from this workspace;
- the root `README.md`, byte for byte;
- `THIRD_PARTY_NOTICES.md`.

Check a staging directory before packaging:

```sh
python3 tools/reference/release_policy.py /path/to/stage --platform linux
```

The check fails on extra files or directories (including any original movie
name), symbolic links, path traversal, missing or wrong-platform file names, a
changed README and oversized inputs. It checks the ELF, PE or thin Mach-O
header for the selected platform and rejects the original executables by
digest, even if renamed. The client and the whole stage are limited to
128 MiB; the README and notices to 256 KiB each.

## Archive inspection

[`release_inspect.py`](../tools/reference/release_inspect.py) checks
directories, tars and zips without extracting or executing them. The `source`
profile accepts the source allowlist; `client-linux`, `client-windows`,
`client-macos` and `client-macos-app` accept only the client package. Supply
digests of your original installation to reject exact copies even when
renamed:

```sh
python3 tools/reference/release_inspect.py digests "/path/to/Worms 2" original-digests.json
python3 tools/reference/release_inspect.py check release.tar.gz --profile client-linux \
  --original-digests original-digests.json --summary
```

The inspector rejects links, devices, encrypted members, traversal, duplicates,
private directories, unexpected media or binary types, original digests and
oversized members. Source files must be NUL-free UTF-8. It cannot recognise
original content re-encoded as valid text, so source review remains necessary.

## Release pipeline

[`release_pipeline.py`](../tools/reference/release_pipeline.py) builds one
committed revision in the current checkout. All compiler inputs (sources,
shaders, manifests, `Cargo.lock`, README and notices) must be tracked,
committed and unchanged for the whole build. The pipeline:

1. inspects the allowlisted source and checks dependency licences;
2. builds the desktop client with `--locked --offline` and remapped source
   paths;
3. checks the stage, writes a fixed-metadata archive and inspects it again;
4. writes provenance: source identity, compiler-input hashes, toolchain,
   flags, lockfile, licences and artifact hashes.

```sh
python3 tools/reference/release_pipeline.py <commit> <workdir> --platform linux \
  --original-digests original-digests.json
```

| Option | Effect |
| --- | --- |
| `--repeat` | Rebuilds the client in the same target directory and requires an identical executable |
| `--verify-checkout` (alias `--verify-export`) | Also runs the Python and workspace tests |
| `--prebuild-dependencies` | Builds registry dependencies only, before the source is frozen |
| `--linux-sysroot <dir>` | Links against a verified older sysroot (see the [developer guide](DEVELOPER_GUIDE.md#release-packaging)) |
| `--target <triple>` | Selects the target, for example `aarch64-apple-darwin` |
| `--release-version <version>` | Names artifacts `opencan-<version>-…` and records the version in the provenance |

Release builds strip symbols on Linux, Windows and macOS. Windows builds also
disable PE timestamps, embed the generated OpenCan icon and version resource
with its COFF header timestamp zeroed, and strip random COFF symbol names, so a
fixed build root reproduces the same executable. This is not a guarantee across
arbitrary toolchains.

With `--release-version <version>` the artifacts are named
`opencan-<version>-<platform>-<arch>`; the version must be the workspace version,
optionally with a SemVer pre-release suffix. Every archive gets an adjacent
`.sha256` in `sha256sum -c` format.

## Native installers

[`package_installers.py`](../tools/reference/package_installers.py) builds
installers from a pipeline archive and its provenance. It first requires the
archive digest and members to match the provenance and inspects the archive
again. Each installer then holds exactly the archive's files plus generated
metadata:

| Installer | Contents |
| --- | --- |
| `.deb`, `.rpm` | `/usr/bin/w2-client`, `/usr/share/doc/opencan/README.md` and `THIRD_PARTY_NOTICES.md`, `/usr/share/icons/hicolor/scalable/apps/opencan.svg`, and the generated `/usr/share/applications/opencan.desktop`. Dependencies come from the client's `DT_NEEDED` entries and GLIBC floor; an unreviewed library fails packaging. File times are the commit time. |
| `.msi` | A per-user install of `w2-client.exe`, `README.md` and `THIRD_PARTY_NOTICES.md` in `%LOCALAPPDATA%\Programs\OpenCan`, the generated OpenCan icon for Add/Remove Programs and the Start menu shortcut, and one Start menu shortcut. Signed releases use WiX 3. Linux preview builds use msitools' `wixl`. |
| `.dmg` | The checked `OpenCan.app`, an `/Applications` link, `README.md` and `THIRD_PARTY_NOTICES.md`. Signed releases use `hdiutil`. Linux preview builds use an ISO 9660 image that opens as a disk image on macOS. |

[`verify_installation.py`](../tools/reference/verify_installation.py) checks a
platform's release directory: the exact file set, every `.sha256`, each
installer payload against the archive byte for byte, and the client
architecture. It then installs each package (apt on Linux with
`--system-install`, msiexec on Windows, a mounted DMG on macOS) and requires
the installed client to print its usage and refuse an unknown option. No
original data is needed. Uninstalling the MSI must remove the client and keep
files the user added.

## Weak-copyleft audio dependencies

The desktop audio stack includes eight Symphonia 0.5.5 packages under MPL-2.0.
The pipeline classifies them as weak-copyleft, unmodified, with notice; MPL is
not on its permissive list. Every package ships
[`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md), which names these
packages and versions, links each exact crates.io source archive and includes
the full MPL text, satisfying
[MPL section 3.2](https://www.mozilla.org/en-US/MPL/2.0/).

Before compiling, each reviewed MPL package must come from the registry at the
reviewed version, its cached archive must match the `Cargo.lock` checksum, and
every extracted source file must match that archive. The notice text, source
links and licence hash are checked too. GPL-only, AGPL-only, unknown licences,
modified MPL packages and unreviewed weak-copyleft packages fail the release.

## macOS app bundle

The `--layout macos-app` stage profile and the `client-macos-app` archive
profile allow exactly:

```text
OpenCan.app/
  Contents/
    Info.plist
    MacOS/w2-client
    Resources/OpenCan.icns
    Resources/README.md
    Resources/THIRD_PARTY_NOTICES.md
```

Directories and the executable have mode 0755, other files 0644. The plist
declares the Intel or Apple Silicon target, and the thin 64-bit Mach-O CPU must
match it. `OpenCan.icns` must match the deterministic icon generated by
`tools/reference/icon_gen.py`; no game resources, third-party icons, embedded
libraries or movies are accepted.
ZIP entries have a fixed order, timestamps and modes. The signed layout
(`macos-app-signed`, archive profile `client-macos-app-signed`) also requires
the resource seal at `Contents/_CodeSignature/CodeResources` and the stapled
ticket at `Contents/CodeResources`. The native verifier checks the Developer
ID signature, stapled ticket and Gatekeeper assessment of the app and DMG.

[`client_policy.py`](../tools/reference/client_policy.py) also
keeps the simulation crate free of dependencies, build scripts and host
imports.
