#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$repo_root"

# Source-export checks use the validation cache for different workspace snapshots.
# Keep the runnable checkout's artifacts separate so those checks cannot replace them.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo_root/target/play}"
export CARGO_BUILD_JOBS=1
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_INCREMENTAL=0

exec cargo run --offline -p w2-client -- \
    --asset-root "$repo_root/game" "$@"
