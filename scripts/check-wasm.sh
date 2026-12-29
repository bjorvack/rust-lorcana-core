#!/usr/bin/env bash
# Wasm-cleanliness gate: every client-facing crate must compile to
# wasm32-unknown-unknown with no warnings. Homebrew cargo has no wasm32
# std, so this script pins the rustup toolchain (docs/testing.md).
set -euo pipefail

cd "$(dirname "$0")/.."

# Pin the toolchain: ~/.cargo/bin on the macOS-Homebrew hosts this script
# was written for (Homebrew's toolchain has no wasm32 std), PATH resolution
# in the dev container, where the toolchain lives in /usr/local/cargo/bin
# (docs/docker.md). An explicit CARGO/RUSTC always wins.
if [ -z "${CARGO:-}" ]; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        CARGO="$HOME/.cargo/bin/cargo"
    else
        CARGO="$(command -v cargo)"
    fi
fi
if [ -z "${RUSTC:-}" ]; then
    if [ -x "$HOME/.cargo/bin/rustc" ]; then
        RUSTC="$HOME/.cargo/bin/rustc"
    else
        RUSTC="$(command -v rustc)"
    fi
fi
export RUSTC CARGO

for crate in lorcana-core lorcana-cards lorcana-arena lorcana-encoding lorcana-nn lorcana-wasm; do
    echo "== wasm32 check: $crate"
    "$CARGO" check -p "$crate" --target wasm32-unknown-unknown
done
