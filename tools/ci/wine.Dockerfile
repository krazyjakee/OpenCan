# Windows CI and MSI image for the self-hosted Linux runners: MinGW cross
# builds (gcc for build scripts), Wine 9 to run the tests and msiexec, and
# msitools 0.103 (wixl).
# The runners use the host's Docker daemon, which caches these layers.
# Build with RUST_TOOLCHAIN set to rust-toolchain.toml's channel.
FROM ubuntu:24.04

RUN dpkg --add-architecture i386 \
 && apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      ca-certificates curl git python3 gcc libc6-dev gcc-mingw-w64-x86-64 \
      wine wine64 wixl msitools \
 && rm -rf /var/lib/apt/lists/*

# Wine maps file names through the locale; tests use accented legacy names.
ENV LANG=C.UTF-8 \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH \
    WINEDEBUG=-all \
    WINEPREFIX=/root/.wine \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine

ARG RUST_TOOLCHAIN
RUN test -n "$RUST_TOOLCHAIN" \
 && curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain "$RUST_TOOLCHAIN" --no-modify-path \
      --component clippy --target x86_64-pc-windows-gnu \
 && rustc --version
