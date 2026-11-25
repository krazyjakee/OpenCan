# Security Policy

## Supported Versions

Security fixes are released on the latest `0.2.x` version. Older releases are not maintained.

| Version | Supported |
| --- | --- |
| `0.2.x` (latest release) | Yes |
| `< 0.2.0` | No |

## Reporting a Vulnerability

**Do not open a public GitHub issue for security vulnerabilities.**

Please report vulnerabilities privately using [GitHub Security Advisories](https://github.com/krazyjakee/OpenCan/security/advisories/new) so the issue can be investigated and fixed before public disclosure. If private advisories are unavailable, contact the repository maintainer (`@krazyjakee`) via GitHub without posting exploit details publicly.

Include as much of the following as you can:

- OpenCan version and platform (OS, architecture, install type such as portable archive, MSI, DMG, `.deb`, or `.rpm`).
- Affected component and clear reproduction steps or a minimal proof of concept.
- Assessment of impact (for example remote crash, denial of service, privilege escalation, or arbitrary file write).

> [!IMPORTANT]
> Never attach original Worms 2 binaries, artwork, audio, or other copyrighted game files to a report. Use minimal synthetic inputs when demonstrating format-parser issues.

We aim to acknowledge reports within a few days and coordinate disclosure once a fix is released.

## Scope

### In scope

- **Multiplayer networking (`w2-net`, ENet, Noray, nohub):** remote crashes, panics, memory exhaustion, or rate/size-limit bypasses when processing untrusted UDP/TCP packets, lobby listings, or session messages; exposure or mishandling of reconnect tokens or private Noray IDs.
- **In-game updater (`w2-update`):** TLS or release-origin validation bugs, SHA-256 checksum verification bypasses, path traversal or decompression bombs in the tar/zip readers, unsafe temporary-file or binary-replacement handling, and command-line or privilege-boundary issues when invoking `msiexec` (Windows MSI) or `pkexec` and the system package manager (Linux `.deb`/`.rpm`).
- **Bounded format parsers and storage (`w2-formats`, `w2-assets`, `w2-content`, `w2-replay`):** panics, unbounded memory or CPU use, symlink traversal, or unintended writes when loading malformed archives, terrains, schemes, sound banks, replays, or user settings.
- **Clean-room and safety boundaries:** bypasses of `#![forbid(unsafe_code)]`, `tools/reference/client_policy.py`, or `docs/RELEASE_ALLOWLIST.md` ([release allowlist](docs/RELEASE_ALLOWLIST.md)).

### Out of scope

- **Unencrypted gameplay traffic:** ENet/Noray match sessions are intentionally unencrypted and carry only lockstep inputs, digests, and lobby metadata — never account credentials or original game files. See [network transport encryption policy](docs/NETWORK_TRANSPORT.md#encryption-policy).
- **Original Worms 2 executables and third-party launchers:** OpenCan never executes original game binaries.
- **Issues requiring local code execution already obtained by the attacker.**
