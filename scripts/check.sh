#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

openspec validate --all --strict --no-interactive
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run --quiet -p lorcana-cli -- fmt --check
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
