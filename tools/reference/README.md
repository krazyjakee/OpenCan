# Repository policy and release tools

Standard-library Python 3.12+ scripts. None of them executes original game
files or needs third-party packages. Synthetic tests live in `tests/`:

```sh
python3 -m unittest discover -s tools/reference/tests -v
```

## Workspace policy checks

Run these alongside the Cargo checks:

```sh
python3 tools/reference/client_policy.py
python3 tools/reference/doc_links.py
```

- `client_policy.py` checks every workspace package, its approved direct
  dependencies and its sources. It rejects process-launch APIs and source
  inclusion, enforces per-file source size limits, and keeps the pure crates
  (including `w2-sim`) dependency-light, `no_std` and free of host imports. It is a lexical review gate, not a
  Rust compiler.
- `doc_links.py` checks relative links in `README.md` and `docs/*.md`, and
  checks that the docs index lists every page and the guides keep their
  required sections.

## Source export and release packaging

See the [release allowlist](../../docs/RELEASE_ALLOWLIST.md) for what each
artifact may contain.

- `export_source.py <dir>` exports the allowlisted source tree to a new
  directory outside the repository, excluding `game/` and local research.
- `release_policy.py <stage> --platform linux|windows|macos` checks a client
  staging directory before packaging.
- `release_inspect.py check <dir|archive> --profile source|client-linux|client-windows|client-macos`
  inspects a source export or packaged archive without extracting it.
- `release_pipeline.py` builds and packages one checked commit.
- `package_preview.py` and `package_macos.py` package a checked Linux build
  or an unsigned macOS app.
- `package_installers.py <provenance.json> --formats deb,rpm|msi|dmg` builds
  native installers from a checked pipeline archive.
- `verify_installation.py <dir> --platform linux|windows|macos` checks a
  platform's release files, installs each package and starts the client.
  `.github/workflows/release.yml` runs both for every platform.
- `linux_sysroot.py` prepares the pinned, signature-verified Ubuntu sysroot
  (`linux_sysroot.lock.json`) used for the Linux release link.
