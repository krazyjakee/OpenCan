#!/bin/sh
# Prepare Rust on a self-hosted runner: rustup in the cached CARGO_HOME (the
# image has none), the toolchain pinned in rust-toolchain.toml plus any extra
# targets, and a warm CARGO_TARGET_DIR beside the checkout, which checkout's
# clean keeps between runs. Docker creates the cache volumes root-owned while
# jobs run as `runner`, so their top directories are taken over first.
# Usage: tools/ci/setup-rust.sh <target-dir-name> [rust-target...]
set -eu
name=$1
shift
for cache in "${CARGO_HOME:-}" "${RUSTUP_HOME:-}"; do
  if [ -n "$cache" ] && [ ! -O "$cache" ]; then sudo chown "$(id -u):$(id -g)" "$cache"; fi
done
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
if [ ! -x "$bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --profile minimal --default-toolchain none --no-modify-path
fi
PATH="$bin:$PATH"
export PATH
echo "$bin" >> "$GITHUB_PATH"
rustup toolchain install
for target in "$@"; do
  if [ -n "$target" ]; then rustup target add "$target"; fi
done
rustup show active-toolchain
echo "CARGO_TARGET_DIR=$(dirname "$GITHUB_WORKSPACE")/$name" >> "$GITHUB_ENV"
