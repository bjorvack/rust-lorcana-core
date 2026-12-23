#!/usr/bin/env bash
# Run a command inside the lorcana-dev container — no host Rust install
# needed (docs/docker.md).
#
#   scripts/docker-run.sh                                   # interactive shell
#   scripts/docker-run.sh ./scripts/check.sh                # full quality gate
#   CHECK_WASM=1 scripts/docker-run.sh ./scripts/check.sh   # gate + wasm suite
#   scripts/docker-run.sh cargo test --workspace --all-features
#   scripts/docker-run.sh cargo run --release -p lorcana-nn --bin train -- ...
#
# The repo is bind-mounted at /work; build output and cargo caches live in
# named Docker volumes, so the host tree stays clean. The first run builds
# the image automatically; refresh it after Dockerfile changes with
# `docker compose build`.
set -euo pipefail
cd "$(dirname "$0")/.."

export HOST_UID="$(id -u)"
export HOST_GID="$(id -g)"

exec docker compose run --rm dev "$@"
