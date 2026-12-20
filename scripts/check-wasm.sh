#!/usr/bin/env bash
# Wasm-cleanliness gate: every client-facing crate must compile to
# wasm32-unknown-unknown with no warnings. Homebrew cargo has no wasm32
# std, so this script pins the rustup toolchain (docs/testing.md).
set -euo pipefail

cd "$(dirname "$0")/.."

export RUSTC="${RUSTC:-$HOME/.cargo/bin/rustc}"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"

for crate in lorcana-core lorcana-cards lorcana-arena lorcana-encoding lorcana-nn lorcana-wasm; do
    echo "== wasm32 check: $crate"
    "$CARGO" check -p "$crate" --target wasm32-unknown-unknown
done
