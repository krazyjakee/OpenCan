# Contributing

This workspace is a behavioural Rust port of Worms 2. The normal client covers
the frontend, setup, hotseat and computer matches, missions, editors, replay
and networking. The [support matrix](docs/SUPPORT_MATRIX.md) is the status
source and the [developer guide](docs/DEVELOPER_GUIDE.md) describes the
architecture, crates and checks.

## Project Structure

- `crates/` holds the workspace crates (tabled in the
  [developer guide](docs/DEVELOPER_GUIDE.md#toolchain-and-build)).
- `tools/asset-inspect/` is a Cargo utility for inspecting original data files.
- `tools/reference/` holds the Python policy and release scripts.
- `game/` is a local original installation used as read-only test data. It is
  never shipped. Generated output and user edits stay outside it.
- `research/local/` is ignored local scratch space for build caches and
  reference output.

Scope is the original game code only: `worms2.exe`, `frontend.exe`,
`Binaries/Landgen.exe` and `Data/Wav/BankEditor.exe`. GOG launcher, installer,
GOG integrations and bundled codec/shim implementations are out of scope.

## Build and Validation

Use offline builds with cached dependencies when available. On shared systems,
limit Cargo build jobs and test parallelism, and coordinate access to build
output directories. Set `CARGO_TARGET_DIR` to choose a local build cache.

The checks mirror `.github/workflows/ci.yml`: `cargo fmt --check`, clippy with
`-D warnings`, `cargo test --workspace`,
`python3 -m unittest discover -s tools/reference/tests`, and
`tools/reference/{client_policy,doc_links}.py`. Run
`tools/reference/release_policy.py <stage> --platform <os>` before packaging.

Finish the source for a task before validating it, then rerun only checks
that later fixes invalidate. Documentation-only changes need link and diff
checks, not a full build.

## Coding Style

Use rustfmt defaults, `snake_case` functions and modules, `PascalCase` types
and the `w2-*` crate names. Keep `w2-sim` dependency-free, `no_std` and
deterministic: no rendering, filesystem, network or wall-clock access, and
explicit integer/fixed-point arithmetic. Preserve original asset filenames and
casing. Comments explain why, not what.

## Testing

Use `cargo test --locked -p w2-client desktop_workflow` for the main desktop
check. Extend this journey when changing an existing user flow. Add a separate
test only for a distinct failure boundary or an invariant that the journey
cannot exercise; avoid duplicating coverage across UI, adapters and helpers.
Keep fixtures small and assertions about observable results. Low-level format,
simulation and protocol tests should protect distinct parsing or deterministic
behaviour, preferably with compact tables rather than many similar cases.

Use descriptive behaviour names such as `rejects_truncated_archive`. Public
fixtures must be synthetic. Tests that need original data read it from a
user-supplied asset root and are `#[ignore]`d so a public checkout passes.

## Concurrent Work

Coordinate ownership of files and shared manifests before editing them. Keep
changes scoped to the task and preserve other contributors' work.

## Commits

Work only in this checkout on `main`: no branches, worktrees, clones or
private source copies. The checkout is shared, so never use `git add -A`,
`git commit -a`, `git stash`, `git checkout -- .`, `git reset --hard` or a
workspace-wide `cargo fmt`. Format your own files with `rustfmt <paths>` and
commit with `git commit -m "..." -- <your paths>`. Fetch before publishing,
push validated work to `origin/main`, and if a push is rejected use
`git pull --rebase --autostash` without force-pushing.

Use concise imperative commit subjects, such as `Document sprite archive
bounds`. Share screenshots only when they contain no original game artwork.

## Asset Handling

Original binaries, assets, decoded caches and analysis databases never enter
public source or releases; see the [release allowlist](docs/RELEASE_ALLOWLIST.md).
