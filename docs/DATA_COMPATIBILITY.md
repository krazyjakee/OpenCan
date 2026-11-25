# Saved-data, replay and session compatibility

This page lists the version each saved or exchanged format carries, how an
older or newer build treats it, and how a release is updated. Original game
files are never part of any of these paths.

## Update model

A portable release archive holds three files: the client, the root README and
`THIRD_PARTY_NOTICES.md` (a `.tar.gz` on Linux, a `.zip` on Windows and macOS;
native `.deb`/`.rpm`, `.msi` and `.dmg` installers ship the same files).
Updating replaces those application files — either manually or through the
in-game updater (`w2-update`, see [updates](PLAYER_GUIDE.md#updates)). User
data lives outside the install directory:

- Linux: `$XDG_CONFIG_HOME/opencan`, falling back to `~/.config/opencan` (existing `worms2` folders are retained automatically);
- Windows: `%APPDATA%\opencan` (or existing `%APPDATA%\worms2`);
- macOS: `~/Library/Application Support/opencan` (or existing `~/Library/Application Support/worms2`).

The original game data stays in the user's own folder and is referenced by
path only. A store refuses a user directory inside an original data folder.
Nothing downloads assets. Running the client writes only to user
configuration, leaving the install directory and the original data untouched.

## Persisted user data

Every writer creates a new temporary file, syncs it and renames it over the
target, so a failed or interrupted save keeps the previous file.

| Data | Header | Older records | Newer records |
| --- | --- | --- | --- |
| Setup profile | `W2SETUP` v3 | v1–2 migrate in memory; written as v3 only on an explicit save | load rejected; save refused, file kept |
| Team library | `W2TEAMS` v2 | v1 read | load rejected; save refused, file kept |
| Scheme library | `W2SCHMS` v1 | — | load rejected; save refused, file kept |
| Sound-bank library | `W2BANKS` v1 | — | load rejected; save refused, file kept |
| Saved terrain | `W2TERR` v3 + SHA-256 | v1–2 read | load rejected; save refused, file kept |
| Mission progress, competition credit | versioned magic + SHA-256 | — | compare-and-commit: a save never replaces a record it did not load |
| Audio, walk keys, display, comfort | `W2AS` v1 / `version=1` | — | load rejected; save refused, file kept |
| Controller bindings | `version=` 1–4 | earlier versions migrate in memory | v5 and later: load rejected; save refused, file kept |
| Language and menu caches | versioned magic | — | regenerated from original data |
| CD order, music file pattern | `W2CDORD` v1 / none | — | not guarded |

For the five native libraries, `ContentStore::with_version_guard` reads the
stored `magic + u32 version` header twice: before staging the temporary file
and again just before the rename. If the stored version is newer than this
build writes, the save fails with "… was saved by a newer version and has been
kept unchanged. Move it aside to save from this version." The newer file stays
byte for byte, even if another client wrote it while the save was being
staged. A record that is corrupt, foreign or older is still replaced by an
explicit save. A downgrade therefore never discards newer content, and a
damaged library never blocks the user.

The settings writers apply the same rule. Audio settings compare the `W2AS`
version byte; the walk-key, video-detail, display, comfort and controller
records share `newer_text_version`, which reads a `<magic>\nversion=N` header.
A newer record is kept, and Apply reports that it was saved by a newer
version.

## Replays and sessions

- **Replays** (`W2REPLAY` format v1) carry a header of profile, seed,
  configuration digest, resource digest and snapshot version. Decoding against
  a different expected header rejects the whole log before any command runs.
- **Sessions** (`W2NS`, protocol version 11) reject a frame of another version
  before parsing (`Error::Version`). An offer whose rules identity (protocol,
  rules, snapshot schema, command codec and AI digest), assets or initial
  state differ from the local build is refused with `RulesMismatch`,
  `AssetsMismatch` or `InitialStateMismatch` before Ready, so incompatible
  peers never start a match. See [network protocol](NETWORK_PROTOCOL.md).

## Limits

- Parent directories are not synced, so a rename is atomic but not durable
  across power loss.
- Leftover temporary files from a crash are kept, and eight of them block that
  store until removed ([recovery](RECOVERY_GUIDE.md#permission-loss)).
- The CD order and music file pattern have no newer-version guard.
- The in-game updater (`w2-update`) checks GitHub Releases, verifies published
  SHA-256 checksums, and updates portable copies, Windows MSI installs and
  Linux `.deb`/`.rpm` installs (other package-manager or read-only installs and
  self-built binaries are left untouched; see [updates](PLAYER_GUIDE.md#updates)).
  It downloads OpenCan release artifacts only and never fetches original game
  assets.
