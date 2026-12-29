#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

openspec validate --all --strict --no-interactive
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run --quiet -p lorcana-cli -- fmt --check
cargo run --quiet -p lorcana-cli -- vocab --check

# Completed sets must pass their pinned offline snapshot crosscheck. The
# completed-set list lives once (lorcana_cards::coverage::devtool) and
# drives this command, CI, and the catalog tests alike.
cargo run --quiet -p lorcana-cli -- crosscheck --completed

cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items

# The wasm parity suite costs a wasm-pack build, so the default local run
# skips it; CI runs the gate unconditionally (docs/testing.md). wasm-pack
# probes `rustc` on PATH and ignores RUSTC, so it needs the rustup toolchain
# first; check-wasm.sh pins the toolchain itself.
if [[ "${CHECK_WASM:-0}" == "1" ]]; then
    bash scripts/check-wasm.sh
    PATH="$HOME/.cargo/bin:$PATH" wasm-pack test --node --release crates/lorcana-wasm
fi
